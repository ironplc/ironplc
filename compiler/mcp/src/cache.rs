//! Process-level container cache for compiled `.iplc` bytecode.
//!
//! The cache is the only cross-call state in the MCP server. It stores
//! compiled containers keyed by an opaque `container_id` so that
//! `compile → run` can hand off bytecode without routing it through the
//! LLM context.
//!
//! See REQ-ARC-mcp-070 through REQ-ARC-mcp-073 in `specs/design/mcp-server.md`.

use std::collections::{HashMap, VecDeque};
use std::fmt;

use serde::Serialize;

/// Default maximum number of cached containers.
pub const DEFAULT_MAX_ENTRIES: usize = 64;

/// Default maximum total bytes across all cached containers (64 MiB).
pub const DEFAULT_MAX_BYTES: usize = 64 * 1024 * 1024;

/// A compiled container stored in the cache.
pub struct CachedContainer {
    /// Serialized `.iplc` bytes.
    pub iplc_bytes: Vec<u8>,
    /// Task metadata extracted from the compiled program.
    pub tasks: Vec<TaskMeta>,
    /// Program metadata extracted from the compiled program.
    pub programs: Vec<ProgramMeta>,
    /// Fully-qualified name resolution for the container's variables.
    /// Empty when the analyzer didn't emit enough info (e.g. no programs
    /// declared); the `run` tool surfaces that as a diagnostic.
    pub symbols: VariableSymbolMap,
    /// Cached byte size (equal to `iplc_bytes.len()`).
    byte_size: usize,
}

impl CachedContainer {
    /// Creates a new cached container from serialized bytes and metadata.
    pub fn new(
        iplc_bytes: Vec<u8>,
        tasks: Vec<TaskMeta>,
        programs: Vec<ProgramMeta>,
        symbols: VariableSymbolMap,
    ) -> Self {
        let byte_size = iplc_bytes.len();
        Self {
            iplc_bytes,
            tasks,
            programs,
            symbols,
            byte_size,
        }
    }

    /// Returns the byte size of the cached container.
    pub fn byte_size(&self) -> usize {
        self.byte_size
    }
}

/// A variable of the container that a fully-qualified name resolves to.
#[derive(Clone, Debug)]
pub struct ResolvedVar {
    /// Variable section encoding (from `debug_section::var_section`),
    /// used to enforce REQ-TOL-mcp-042 stimulus eligibility in a follow-up.
    pub var_section: u8,
    /// Hardware address, if direct-mapped (e.g. "%IX0.0").
    pub address: Option<String>,
    /// Declaring program, if this is a program-local variable. `None`
    /// for bare globals.
    pub program: Option<String>,
    /// The canonical fully-qualified name (e.g. `"Main.Counter"`).
    pub canonical_name: String,
}

impl ResolvedVar {
    /// The variable's name as its program or the configuration declares it:
    /// the last component of the canonical name.
    pub fn declared_name(&self) -> &str {
        bare_component(&self.canonical_name)
    }
}

/// Symbol table used by the `run` tool to map fully-qualified names to
/// the container's variables. Built by `compile` and stored alongside the
/// container bytes per REQ-ARC-mcp-070.
#[derive(Clone, Debug, Default)]
pub struct VariableSymbolMap {
    /// Canonical qualified name → resolved variable.
    by_qualified: HashMap<String, ResolvedVar>,
    /// Bare variable name → every resolution sharing that suffix.
    /// Used for the REQ-ARC-mcp-020 bare-name fallback lookup.
    by_bare: HashMap<String, Vec<ResolvedVar>>,
}

impl VariableSymbolMap {
    /// Returns an empty symbol map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a resolved variable, registering it under both its
    /// canonical qualified name and its bare (last-component) name.
    pub fn insert(&mut self, resolved: ResolvedVar) {
        let bare = bare_component(&resolved.canonical_name).to_string();
        self.by_qualified
            .insert(resolved.canonical_name.clone(), resolved.clone());
        self.by_bare.entry(bare).or_default().push(resolved);
    }

    /// Exact lookup by canonical qualified name (e.g. `"Main.Counter"`).
    pub fn by_qualified(&self, name: &str) -> Option<&ResolvedVar> {
        self.by_qualified.get(name)
    }

    /// All resolutions sharing the given bare (last-component) name.
    pub fn by_bare(&self, bare: &str) -> &[ResolvedVar] {
        self.by_bare.get(bare).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Iterates over every resolved variable in the map.
    pub fn iter(&self) -> impl Iterator<Item = &ResolvedVar> {
        self.by_qualified.values()
    }

    /// Returns the number of resolved variables.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.by_qualified.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.by_qualified.is_empty()
    }
}

/// Returns the last dot-separated component of `name`, or `name` itself
/// if it has no dots.
fn bare_component(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// How a task is scheduled.
///
/// This names the task the *container* carries rather than the syntax the
/// source declares — see `compile::task_meta_from_config`. Serializing to the
/// lowercase JSON strings the `run` and `compile` contracts use is the
/// representation's business, so callers of this type deal in variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskKind {
    /// Runs on a declared `INTERVAL`.
    Cyclic,
    /// Runs once, on a `SINGLE` trigger.
    Single,
    /// Declares no `INTERVAL`, so it runs as fast as the hardware allows and
    /// needs an assumed cycle time under simulated time (REQ-TOL-mcp-049).
    Freewheeling,
}

/// Task metadata for the compile tool response.
#[derive(Clone, Debug)]
pub struct TaskMeta {
    pub name: String,
    pub priority: u32,
    pub kind: TaskKind,
    pub interval_ms: Option<f64>,
}

/// Program metadata for the compile tool response.
#[derive(Clone, Debug)]
pub struct ProgramMeta {
    pub name: String,
    pub task: Option<String>,
}

/// Error returned when inserting a container that is too large.
#[derive(Debug)]
pub enum InsertError {
    /// The container's byte size exceeds the cache's total byte budget.
    TooLarge { size: usize, max: usize },
}

impl fmt::Display for InsertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InsertError::TooLarge { size, max } => {
                write!(
                    f,
                    "container size ({size} bytes) exceeds cache byte budget ({max} bytes)"
                )
            }
        }
    }
}

/// LRU-bounded container cache.
///
/// Bounded by both entry count and total byte size. Evicts least-recently-used
/// entries when either bound would be exceeded.
pub struct ContainerCache {
    entries: HashMap<String, CachedContainer>,
    lru_order: VecDeque<String>,
    total_bytes: usize,
    next_id: u64,
    max_entries: usize,
    max_bytes: usize,
}

impl ContainerCache {
    /// Creates a new cache with the given capacity bounds.
    pub fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            lru_order: VecDeque::new(),
            total_bytes: 0,
            next_id: 0,
            max_entries,
            max_bytes,
        }
    }

    /// Inserts a container into the cache and returns its opaque ID.
    ///
    /// Returns `InsertError::TooLarge` if the container's byte size exceeds
    /// the entire byte budget.
    pub fn insert(&mut self, container: CachedContainer) -> Result<String, InsertError> {
        if container.byte_size > self.max_bytes {
            return Err(InsertError::TooLarge {
                size: container.byte_size,
                max: self.max_bytes,
            });
        }

        // Evict until there is room for the new entry.
        while self.entries.len() >= self.max_entries
            || self.total_bytes + container.byte_size > self.max_bytes
        {
            if let Some(evict_id) = self.lru_order.pop_front() {
                if let Some(evicted) = self.entries.remove(&evict_id) {
                    self.total_bytes -= evicted.byte_size;
                }
            } else {
                break;
            }
        }

        let id = format!("c_{}", self.next_id);
        self.next_id += 1;
        self.total_bytes += container.byte_size;
        self.lru_order.push_back(id.clone());
        self.entries.insert(id.clone(), container);
        Ok(id)
    }

    /// Looks up a container by ID and touches LRU (moves to most-recent).
    pub fn get(&mut self, id: &str) -> Option<&CachedContainer> {
        if self.entries.contains_key(id) {
            // Move to back of LRU order
            if let Some(pos) = self.lru_order.iter().position(|x| x == id) {
                self.lru_order.remove(pos);
                self.lru_order.push_back(id.to_string());
            }
            self.entries.get(id)
        } else {
            None
        }
    }

    /// Removes a container from the cache. Returns `true` if it existed.
    pub fn remove(&mut self, id: &str) -> bool {
        if let Some(removed) = self.entries.remove(id) {
            self.total_bytes -= removed.byte_size;
            if let Some(pos) = self.lru_order.iter().position(|x| x == id) {
                self.lru_order.remove(pos);
            }
            true
        } else {
            false
        }
    }

    /// Returns the number of entries currently in the cache.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The JSON spelling is the `compile` tool's published contract
    /// (REQ-TOL-mcp-032), so it is pinned here rather than left to the
    /// enum's variant names.
    #[test]
    fn task_kind_when_serialized_then_lowercase_contract_strings() {
        let json = |kind| serde_json::to_string(&kind).unwrap();
        assert_eq!(json(TaskKind::Cyclic), "\"cyclic\"");
        assert_eq!(json(TaskKind::Single), "\"single\"");
        assert_eq!(json(TaskKind::Freewheeling), "\"freewheeling\"");
    }

    fn make_container(size: usize) -> CachedContainer {
        CachedContainer::new(vec![0u8; size], vec![], vec![], VariableSymbolMap::new())
    }

    #[test]
    fn insert_when_within_limits_then_returns_id() {
        let mut cache = ContainerCache::new(10, 1024);
        let id = cache.insert(make_container(100)).unwrap();
        assert!(id.starts_with("c_"));
    }

    #[test]
    fn insert_when_entry_count_at_max_then_evicts_oldest() {
        let mut cache = ContainerCache::new(2, 1024 * 1024);
        let id1 = cache.insert(make_container(10)).unwrap();
        let _id2 = cache.insert(make_container(10)).unwrap();

        // Cache is full (2 entries). Inserting a third should evict id1.
        let _id3 = cache.insert(make_container(10)).unwrap();
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&id1).is_none());
    }

    #[test]
    fn insert_when_byte_budget_exceeded_then_evicts_oldest() {
        let mut cache = ContainerCache::new(100, 200);
        let id1 = cache.insert(make_container(100)).unwrap();
        let _id2 = cache.insert(make_container(80)).unwrap();

        // total_bytes is 180. Inserting 50 more would exceed 200, so evict id1.
        let _id3 = cache.insert(make_container(50)).unwrap();
        assert!(cache.get(&id1).is_none());
    }

    #[test]
    fn insert_when_single_entry_exceeds_budget_then_error() {
        let mut cache = ContainerCache::new(10, 100);
        let result = cache.insert(make_container(200));
        assert!(matches!(result, Err(InsertError::TooLarge { .. })));
    }

    #[test]
    fn get_when_existing_then_returns_entry() {
        let mut cache = ContainerCache::new(10, 1024);
        let id = cache.insert(make_container(42)).unwrap();
        let entry = cache.get(&id).unwrap();
        assert_eq!(entry.byte_size(), 42);
    }

    #[test]
    fn get_when_missing_then_returns_none() {
        let mut cache = ContainerCache::new(10, 1024);
        assert!(cache.get("c_999").is_none());
    }

    #[test]
    fn get_when_accessed_then_updates_lru_order() {
        let mut cache = ContainerCache::new(2, 1024 * 1024);
        let id1 = cache.insert(make_container(10)).unwrap();
        let id2 = cache.insert(make_container(10)).unwrap();

        // Touch id1 so it becomes most-recently-used
        cache.get(&id1);

        // Insert a third — should evict id2 (the LRU), not id1
        let _id3 = cache.insert(make_container(10)).unwrap();
        assert!(cache.get(&id1).is_some());
        assert!(cache.get(&id2).is_none());
    }

    #[test]
    fn remove_when_existing_then_returns_true_and_frees_bytes() {
        let mut cache = ContainerCache::new(10, 1024);
        let id = cache.insert(make_container(100)).unwrap();
        assert!(cache.remove(&id));
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn remove_when_missing_then_returns_false() {
        let mut cache = ContainerCache::new(10, 1024);
        assert!(!cache.remove("c_999"));
    }

    #[test]
    fn eviction_order_when_accessed_then_lru_preserved() {
        let mut cache = ContainerCache::new(3, 1024 * 1024);
        let id1 = cache.insert(make_container(10)).unwrap();
        let id2 = cache.insert(make_container(10)).unwrap();
        let id3 = cache.insert(make_container(10)).unwrap();

        // Access id1 and id3, making id2 the LRU
        cache.get(&id1);
        cache.get(&id3);

        // Insert two more to evict id2 first, then id1
        let _id4 = cache.insert(make_container(10)).unwrap();
        assert!(cache.get(&id2).is_none(), "id2 should have been evicted");

        let _id5 = cache.insert(make_container(10)).unwrap();
        assert!(cache.get(&id1).is_none(), "id1 should have been evicted");
        assert!(cache.get(&id3).is_some(), "id3 should still be present");
    }
}
