//! The bundled base sets.
//!
//! A base set is what a compilation has with no library reference: which of
//! the analyzer's standard functions and function blocks it keeps, which
//! edition's tables it starts from, whether `CONCAT` and the comparisons are
//! extensible, and the ST sources of any vendor declarations it adds. Each is
//! a `base-set.toml` file under `resources/`, embedded in the crate when it
//! is built, so a compilation reads no file for one.
//!
//! This crate parses those files into plain data. It knows nothing of the
//! analyzer's tables: the analyzer checks each keep list against them and
//! builds its environments from the selected base set.
//!
//! See `specs/design/base-sets-and-library-definitions.md` and ADR-0074.

use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;

/// The name of a bundled base set, as `--base-set` takes it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BaseSetName {
    /// IEC 61131-3:2003 (Edition 2): every name of the Edition 2 tables.
    #[default]
    Iec61131_3Ed2,
    /// IEC 61131-3:2013 (Edition 3): every name of the Edition 3 tables.
    Iec61131_3Ed3,
    /// What RuSTy provides, with its standard library.
    Rusty,
    /// What a CODESYS project has with no library reference.
    Codesys,
    /// What a TwinCAT project has with no library reference.
    TwinCat,
    /// What the Open Industry Project (OIP) has.
    Oip,
}

impl BaseSetName {
    /// Every bundled base set.
    pub const ALL: &[BaseSetName] = &[
        BaseSetName::Iec61131_3Ed2,
        BaseSetName::Iec61131_3Ed3,
        BaseSetName::Rusty,
        BaseSetName::Codesys,
        BaseSetName::TwinCat,
        BaseSetName::Oip,
    ];

    /// The name as `--base-set` takes it, and as its file's `name` gives it.
    pub fn as_str(&self) -> &'static str {
        match self {
            BaseSetName::Iec61131_3Ed2 => "iec61131-3-ed2",
            BaseSetName::Iec61131_3Ed3 => "iec61131-3-ed3",
            BaseSetName::Rusty => "rusty",
            BaseSetName::Codesys => "codesys",
            BaseSetName::TwinCat => "twincat",
            BaseSetName::Oip => "oip",
        }
    }

    /// A one-line description of what the base set holds.
    pub fn description(&self) -> &'static str {
        match self {
            BaseSetName::Iec61131_3Ed2 => {
                "IEC 61131-3:2003 (Edition 2): every standard function and function block."
            }
            BaseSetName::Iec61131_3Ed3 => {
                "IEC 61131-3:2013 (Edition 3): every standard function and function block."
            }
            BaseSetName::Rusty => "What RuSTy provides, with its standard library.",
            BaseSetName::Codesys => "What a CODESYS project has with no library reference.",
            BaseSetName::TwinCat => "What a TwinCAT project has with no library reference.",
            BaseSetName::Oip => "What the Open Industry Project (OIP) has.",
        }
    }

    /// The text of the ST source `file` the bundled base set lists in its
    /// `sources`, or `None` if it bundles no source of that name.
    pub fn source(&self, file: &str) -> Option<&'static str> {
        match (self, file) {
            (BaseSetName::TwinCat, "BOOL_TO_STRING.st") => {
                Some(include_str!("../resources/twincat/BOOL_TO_STRING.st"))
            }
            (BaseSetName::TwinCat, "ST_LibVersion.st") => {
                Some(include_str!("../resources/twincat/ST_LibVersion.st"))
            }
            // The two document TIME alike, so they share one source.
            (BaseSetName::Codesys | BaseSetName::TwinCat, "TIME.st") => {
                Some(include_str!("../resources/codesys/TIME.st"))
            }
            (BaseSetName::Rusty, "TIME.st") => Some(include_str!("../resources/rusty/TIME.st")),
            _ => None,
        }
    }

    /// The text of the base set's `base-set.toml`.
    fn file(&self) -> &'static str {
        match self {
            BaseSetName::Iec61131_3Ed2 => {
                include_str!("../resources/iec61131-3-ed2/base-set.toml")
            }
            BaseSetName::Iec61131_3Ed3 => {
                include_str!("../resources/iec61131-3-ed3/base-set.toml")
            }
            BaseSetName::Rusty => include_str!("../resources/rusty/base-set.toml"),
            BaseSetName::Codesys => include_str!("../resources/codesys/base-set.toml"),
            BaseSetName::TwinCat => include_str!("../resources/twincat/base-set.toml"),
            BaseSetName::Oip => include_str!("../resources/oip/base-set.toml"),
        }
    }
}

impl fmt::Display for BaseSetName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

/// The error for a string that names no bundled base set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseBaseSetNameError {
    /// The string that named no base set.
    pub given: String,
}

impl fmt::Display for ParseBaseSetNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = BaseSetName::ALL.iter().map(|n| n.as_str()).collect();
        write!(
            f,
            "unknown base set '{}'; the base sets are {}",
            self.given,
            names.join(", ")
        )
    }
}

impl std::error::Error for ParseBaseSetNameError {}

/// Parse a [`BaseSetName`]. The comparison is case-sensitive.
impl FromStr for BaseSetName {
    type Err = ParseBaseSetNameError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        BaseSetName::ALL
            .iter()
            .find(|name| name.as_str() == s)
            .copied()
            .ok_or_else(|| ParseBaseSetNameError {
                given: s.to_string(),
            })
    }
}

/// Which edition's tables a base set starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    /// IEC 61131-3:2003.
    Ed2,
    /// IEC 61131-3:2013, whose tables add `ATAN2` and the `_INT` counters.
    Ed3,
}

/// The globals the compiler provides that a base set's ST sources read, as
/// its `system_globals` key names them. A compilation has them whenever it
/// selects the base set, whatever its dialect flags say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemGlobals {
    /// `uptime`: `__SYSTEM_UP_TIME` and `__SYSTEM_UP_LTIME`.
    Uptime,
    /// `time-of-day`: `__SYSTEM_TIME_OF_DAY`.
    TimeOfDay,
}

/// The error for a `base-set.toml` that does not parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseSetError {
    /// The base set the file is for.
    pub base_set: String,
    /// What is wrong with it.
    pub message: String,
}

impl fmt::Display for BaseSetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "base set '{}': {}", self.base_set, self.message)
    }
}

impl std::error::Error for BaseSetError {}

/// An `[[overload]]` entry of a `base-set.toml`: a name that stands for a
/// list of the base set's own functions, one of which the argument's type
/// selects (ADR-0094).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overload {
    /// The name a program calls.
    pub name: String,
    /// The functions the name stands for, as the file writes them. Never
    /// empty.
    pub implementations: Vec<String>,
}

/// A parsed `base-set.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct BaseSet {
    name: String,
    references: Vec<String>,
    edition: Edition,
    extensible_concat: bool,
    extensible_compare: bool,
    keep: Vec<String>,
    kept: HashSet<String>,
    functions: Vec<toml::Table>,
    overloads: Vec<Overload>,
    sources: Vec<String>,
    system_globals: Vec<SystemGlobals>,
}

/// The keys a `base-set.toml` may have.
const KEYS: &[&str] = &[
    "name",
    "references",
    "edition",
    "extensible_concat",
    "extensible_compare",
    "keep",
    "function",
    "overload",
    "sources",
    "system_globals",
];

impl BaseSet {
    /// The bundled base set of this name.
    pub fn bundled(name: BaseSetName) -> Result<BaseSet, BaseSetError> {
        Self::from_toml(name.file(), name.as_str())
    }

    /// Parse a `base-set.toml`. `origin` names the base set in an error.
    ///
    /// A file with an unknown key, a missing key, an empty `references`, an
    /// edition other than 2 or 3, or a name kept twice does not parse.
    pub fn from_toml(text: &str, origin: &str) -> Result<BaseSet, BaseSetError> {
        let error = |message: String| BaseSetError {
            base_set: origin.to_string(),
            message,
        };

        let table: toml::Table =
            toml::from_str(text).map_err(|e| error(format!("not valid TOML: {e}")))?;

        if let Some(key) = table.keys().find(|key| !KEYS.contains(&key.as_str())) {
            return Err(error(format!("unknown key `{key}`")));
        }

        let name = match table.get("name").and_then(|v| v.as_str()) {
            Some(name) if !name.is_empty() => name.to_string(),
            _ => return Err(error("`name` must be a non-empty string".to_string())),
        };

        let references = string_array(&table, "references").map_err(error)?;
        if references.is_empty() {
            return Err(error("`references` must not be empty".to_string()));
        }

        let edition = match table.get("edition").and_then(|v| v.as_integer()) {
            Some(2) => Edition::Ed2,
            Some(3) => Edition::Ed3,
            _ => return Err(error("`edition` must be 2 or 3".to_string())),
        };

        let extensible_concat = boolean(&table, "extensible_concat").map_err(error)?;
        let extensible_compare = boolean(&table, "extensible_compare").map_err(error)?;

        let keep = string_array(&table, "keep").map_err(error)?;
        let mut kept = HashSet::with_capacity(keep.len());
        for kept_name in &keep {
            // IEC 61131-3 names are case-insensitive, so `len` and `LEN` are
            // the same name kept twice.
            if !kept.insert(kept_name.to_uppercase()) {
                return Err(error(format!("`keep` lists `{kept_name}` twice")));
            }
        }

        let functions = match table.get("function") {
            None => Vec::new(),
            Some(toml::Value::Array(items)) => items
                .iter()
                .map(|item| {
                    item.as_table()
                        .cloned()
                        .ok_or_else(|| error("`function` must be a list of tables".to_string()))
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(_) => return Err(error("`function` must be a list of tables".to_string())),
        };

        let overloads = match table.get("overload") {
            None => Vec::new(),
            Some(toml::Value::Array(items)) => items
                .iter()
                .map(|item| {
                    item.as_table()
                        .ok_or_else(|| "`overload` must be a list of tables".to_string())
                        .and_then(overload)
                        .map_err(error)
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(_) => return Err(error("`overload` must be a list of tables".to_string())),
        };

        let sources = if table.contains_key("sources") {
            string_array(&table, "sources").map_err(error)?
        } else {
            Vec::new()
        };

        let system_globals = if table.contains_key("system_globals") {
            string_array(&table, "system_globals")
                .map_err(error)?
                .iter()
                .map(|name| match name.as_str() {
                    "uptime" => Ok(SystemGlobals::Uptime),
                    "time-of-day" => Ok(SystemGlobals::TimeOfDay),
                    other => Err(error(format!("unknown system global `{other}`"))),
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };

        Ok(BaseSet {
            name,
            references,
            edition,
            extensible_concat,
            extensible_compare,
            keep,
            kept,
            functions,
            overloads,
            sources,
            system_globals,
        })
    }

    /// The base set's name, as its file gives it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The public sources the base set was authored from. Never empty.
    pub fn references(&self) -> &[String] {
        &self.references
    }

    /// Which edition's tables the base set starts from.
    pub fn edition(&self) -> Edition {
        self.edition
    }

    /// Whether `CONCAT` takes more than two inputs.
    pub fn extensible_concat(&self) -> bool {
        self.extensible_concat
    }

    /// Whether `GT`, `GE`, `EQ`, `LE` and `LT` take more than two inputs.
    pub fn extensible_compare(&self) -> bool {
        self.extensible_compare
    }

    /// The names the base set keeps, as its file writes them.
    pub fn keep(&self) -> &[String] {
        &self.keep
    }

    /// Whether the base set keeps this name, compared case-insensitively.
    pub fn keeps(&self, name: &str) -> bool {
        self.kept.contains(&name.to_uppercase())
    }

    /// The base set's `[[function]]` entries, as its file writes them: each
    /// the declaration of a kept function that replaces the tables'. The
    /// analyzer reads them in a library definition's entry format.
    pub fn functions(&self) -> &[toml::Table] {
        &self.functions
    }

    /// The base set's `[[overload]]` entries, in the order its file writes
    /// them. The analyzer checks each against the functions the base set has.
    pub fn overloads(&self) -> &[Overload] {
        &self.overloads
    }

    /// The ST files the base set adds, by name.
    pub fn sources(&self) -> &[String] {
        &self.sources
    }

    /// The globals of the compiler's that the ST sources read.
    pub fn system_globals(&self) -> &[SystemGlobals] {
        &self.system_globals
    }
}

/// Read a required array of strings.
fn string_array(table: &toml::Table, key: &str) -> Result<Vec<String>, String> {
    let shape_error = || format!("`{key}` must be an array of strings");
    let array = table
        .get(key)
        .ok_or_else(|| format!("missing `{key}`"))?
        .as_array()
        .ok_or_else(shape_error)?;
    array
        .iter()
        .map(|item| item.as_str().map(str::to_string).ok_or_else(shape_error))
        .collect()
}

/// Read an `[[overload]]` table: a non-empty `name` and a non-empty
/// `implementations` list, and no other key.
fn overload(table: &toml::Table) -> Result<Overload, String> {
    if let Some(key) = table
        .keys()
        .find(|key| !matches!(key.as_str(), "name" | "implementations"))
    {
        return Err(format!("overload has unknown key `{key}`"));
    }
    let name = match table.get("name").and_then(|v| v.as_str()) {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => return Err("an overload's `name` must be a non-empty string".to_string()),
    };
    let implementations = string_array(table, "implementations")
        .map_err(|message| format!("overload {name}: {message}"))?;
    if implementations.is_empty() {
        return Err(format!("overload {name} has no implementations"));
    }
    Ok(Overload {
        name,
        implementations,
    })
}

/// Read a required boolean.
fn boolean(table: &toml::Table, key: &str) -> Result<bool, String> {
    table
        .get(key)
        .ok_or_else(|| format!("missing `{key}`"))?
        .as_bool()
        .ok_or_else(|| format!("`{key}` must be true or false"))
}

#[cfg(test)]
mod tests;

// Spec conformance testing infrastructure (test-only).
#[cfg(test)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}
