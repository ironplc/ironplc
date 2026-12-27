use std::io::{Read, Write};
use std::string::String;
use std::vec;
use std::vec::Vec;

use crate::id_types::{FunctionId, SourceColumn, SourceFileId, SourceLine, VarIndex};
use crate::ContainerError;

// Sub-table tag constants.
const TAG_LINE_MAP: u16 = 1;
const TAG_VAR_NAME: u16 = 2;
const TAG_FUNC_NAME: u16 = 3;
const TAG_STRING_LAYOUT: u16 = 4;
const TAG_SOURCE_FILE: u16 = 6;
const TAG_ENUM_DEF: u16 = 9;
const TAG_READ_ONLY_VAR: u16 = 11;
const TAG_ENUM_VALUE: u16 = 12;
const TAG_TASK_NAME: u16 = 13;

/// Size of each StringLayoutEntry on disk: var_index(2) + data_offset(4) + max_length(2) = 8 bytes.
const STRING_LAYOUT_ENTRY_SIZE: usize = 8;

/// Size of each LineMapEntry on disk: function_id(2) + bytecode_offset(2)
/// + file_id(2) + source_line(2) + source_column(2) = 10 bytes.
const LINE_MAP_ENTRY_SIZE: usize = 10;

/// Size of each ReadOnlyVarEntry on disk: var_index(2) + reason(1)
/// + reserved(1) = 4 bytes.
const READ_ONLY_VAR_ENTRY_SIZE: usize = 4;

/// The most bytes of UTF-8 a name in the debug section holds. Each name is
/// written after a one-byte length (REQ-CF-container-045).
pub const MAX_NAME_BYTES: usize = u8::MAX as usize;

/// BLAKE3 digest size in bytes (32, default output length).
pub const SOURCE_FILE_HASH_LEN: usize = 32;

/// Size of each directory entry: tag(2) + reserved(2) + size(4) = 8 bytes.
const DIR_ENTRY_SIZE: u32 = 8;

/// IEC 61131-3 type tag for debug display interpretation.
///
/// See ADR-0019 for the full encoding table and rationale.
pub mod iec_type_tag {
    pub const BOOL: u8 = 0;
    pub const SINT: u8 = 1;
    pub const INT: u8 = 2;
    pub const DINT: u8 = 3;
    pub const LINT: u8 = 4;
    pub const USINT: u8 = 5;
    pub const UINT: u8 = 6;
    pub const UDINT: u8 = 7;
    pub const ULINT: u8 = 8;
    pub const REAL: u8 = 9;
    pub const LREAL: u8 = 10;
    pub const BYTE: u8 = 11;
    pub const WORD: u8 = 12;
    pub const DWORD: u8 = 13;
    pub const LWORD: u8 = 14;
    pub const STRING: u8 = 15;
    pub const WSTRING: u8 = 16;
    /// A `TIME` compiled under the `signed-ms` behavior policy: a signed
    /// 32-bit count of milliseconds.
    pub const TIME: u8 = 17;
    /// An `LTIME` compiled under the `signed-ns` behavior policy: a signed
    /// 64-bit count of nanoseconds (ADR-0087).
    pub const LTIME: u8 = 18;
    pub const DATE: u8 = 19;
    pub const LDATE: u8 = 20;
    pub const TIME_OF_DAY: u8 = 21;
    pub const LTOD: u8 = 22;
    pub const DATE_AND_TIME: u8 = 23;
    pub const LDT: u8 = 24;
    /// A structure variable. Its slot holds the value's byte offset into the
    /// data region, not the value, so a renderer must not display the slot.
    pub const STRUCT: u8 = 25;
    /// An array variable, including an array of structures. As for
    /// [`STRUCT`], the slot holds a data-region offset.
    pub const ARRAY: u8 = 26;
    /// A function-block instance. As for [`STRUCT`], the slot holds a
    /// data-region offset.
    pub const FB_INSTANCE: u8 = 27;
    /// The CODESYS/TwinCAT one-bit Boolean `BIT` (ADR-0072). Its slot holds
    /// the value as a `BOOL` slot does.
    pub const BIT: u8 = 28;
    /// An `LTIME` compiled under the `unsigned-ns` behavior policy: an
    /// unsigned 64-bit count of nanoseconds (ADR-0087).
    pub const LTIME_UNSIGNED: u8 = 29;
    /// A `TIME` compiled under the `unsigned-ms` behavior policy: an
    /// unsigned 32-bit count of milliseconds (ADR-0088). [`TIME`] is the
    /// signed one.
    pub const TIME_UNSIGNED: u8 = 30;
    /// Anything else. The slot may or may not hold the value; `type_name`
    /// carries whatever the compiler knew. A variable tagged here may hold its
    /// value, which is why the aggregate tags above are distinct rather than
    /// folded into this one. (A subrange carries its base type's tag, not
    /// this one.)
    pub const OTHER: u8 = 255;
}

/// Function ID constants for debug variable ownership.
pub mod function_id {
    use crate::id_types::FunctionId;
    /// Indicates a variable belongs to program/global scope (not a specific function).
    pub const GLOBAL_SCOPE: FunctionId = FunctionId::GLOBAL_SCOPE;
}

/// IEC 61131-3 variable section encoding.
pub mod var_section {
    pub const VAR: u8 = 0;
    pub const VAR_TEMP: u8 = 1;
    pub const VAR_INPUT: u8 = 2;
    pub const VAR_OUTPUT: u8 = 3;
    pub const VAR_IN_OUT: u8 = 4;
    pub const VAR_EXTERNAL: u8 = 5;
    pub const VAR_GLOBAL: u8 = 6;
}

/// A variable name entry (debug section Tag 2).
#[derive(Clone, Debug, PartialEq)]
pub struct VarNameEntry {
    pub var_index: VarIndex,
    pub function_id: FunctionId,
    pub var_section: u8,
    pub iec_type_tag: u8,
    pub name: String,
    pub type_name: String,
}

/// A bytecode-offset → source-location mapping entry (debug section Tag 1).
///
/// Each entry maps a single bytecode offset within a function to a 1-based
/// source line and column. This enables breakpoints, stepping, and stack
/// traces in a debugger. See the bytecode container format spec, Tag 1
/// (LINE_MAP), for the binary layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineMapEntry {
    /// Function containing this mapping.
    pub function_id: FunctionId,
    /// Offset within the function's bytecode.
    pub bytecode_offset: u16,
    /// Index into the SOURCE_FILE_TABLE (debug section Tag 6). Identifies
    /// which source file `source_line`/`source_column` refer to. Entries
    /// from a container without a source file table all carry the default
    /// `SourceFileId(0)`.
    pub file_id: SourceFileId,
    /// Source line number (1-based).
    pub source_line: SourceLine,
    /// Source column number (1-based; 0 = unknown).
    pub source_column: SourceColumn,
}

/// A source file table entry (debug section Tag 6).
///
/// One entry per distinct source file referenced by the line map. The
/// table is index-addressed: `LineMapEntry.file_id` is an index into
/// `DebugSection.source_files`. The `content_hash` is BLAKE3 over the
/// exact source bytes the parser saw, so a debugger can detect drift
/// against the user's working copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFileEntry {
    /// Path identifying the source file. Format is whatever the compiler
    /// driver records (typically an absolute or workspace-relative path).
    pub path: String,
    /// BLAKE3-256 of the source bytes; all-zero means "no hash available".
    pub content_hash: [u8; SOURCE_FILE_HASH_LEN],
}

/// A function name entry (debug section Tag 3).
#[derive(Clone, Debug, PartialEq)]
pub struct FuncNameEntry {
    pub function_id: FunctionId,
    pub name: String,
}

/// Layout of a STRING or WSTRING variable in the data region (debug section
/// Tag 4).
///
/// String values do not live in the variable table — the slot is unused.
/// The value lives at `data_offset` in the data region: a 6-byte header
/// `[max_length: u16][cur_length: u16][char_width: u16]` followed by the
/// content (ADR-0035; see `string_layout.rs`). `max_length` is in code units.
/// Tools that render or read variable values use this entry to locate the
/// string, and read it with [`StoredString::read`](crate::StoredString::read).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringLayoutEntry {
    pub var_index: VarIndex,
    pub data_offset: u32,
    pub max_length: u16,
}

/// An enumeration type definition entry (debug section Tags 9 and 12).
///
/// Maps an enumeration type to its members' names and the value each holds
/// at runtime. Tag 9 (ENUM_DEF) records the names; Tag 12 (ENUM_VALUE)
/// records the values of a type whose members do not hold their positions.
/// See `specs/design/enumeration-codegen.md`; the payload formats are
/// REQ-EN-container-061 and REQ-EN-container-065 (owned by this crate).
#[derive(Clone, Debug, PartialEq)]
pub struct EnumDefEntry {
    /// The user-defined type name (e.g., "COLOR").
    pub type_name: String,
    /// Member names in declaration order (e.g., ["RED", "GREEN", "BLUE"]).
    pub values: Vec<String>,
    /// The value each member of [`values`](Self::values) holds at runtime,
    /// in the same order: its position, unless the declaration gives it
    /// another (`(A := 1, B := 5)`).
    pub ordinals: Vec<i32>,
}

impl EnumDefEntry {
    /// An enumeration whose members hold their positions: the first 0, the
    /// next 1, and so on.
    pub fn positional(type_name: impl Into<String>, values: Vec<String>) -> Self {
        let ordinals = (0..values.len()).map(position_ordinal).collect();
        EnumDefEntry {
            type_name: type_name.into(),
            values,
            ordinals,
        }
    }

    /// Whether every member holds its position, so Tag 12 need not record
    /// the type (REQ-EN-container-066).
    pub fn is_positional(&self) -> bool {
        self.ordinals
            .iter()
            .enumerate()
            .all(|(position, ordinal)| *ordinal == position_ordinal(position))
    }
}

/// The ordinal of the member at `position`. An enumeration has at most
/// 65,536 members (P2020), so every position fits.
fn position_ordinal(position: usize) -> i32 {
    position as i32
}

/// Why a variable is read-only (debug section Tag 11). A reader treats a
/// reason it does not know as read-only (REQ-VA-container-015).
pub mod read_only_reason {
    /// The variable is `CONSTANT`, declared or inferred.
    pub const CONSTANT: u8 = 0;
    /// A global the VM maintains, such as `__SYSTEM_UP_TIME`, which it
    /// overwrites before every scan.
    pub const MAINTAINED_BY_VM: u8 = 1;
}

/// A variable that nothing outside the program may write (debug section
/// Tag 11). See `specs/design/vm-variable-access.md` §3.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadOnlyVarEntry {
    /// A program variable or a global.
    pub var_index: VarIndex,
    /// Why it is read-only: one of [`read_only_reason`], or a reason a later
    /// compiler records, which is read-only all the same.
    pub reason: u8,
}

/// The name of a task (debug section Tag 13). See
/// `specs/design/bytecode-container-format.md`, Tag 13.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskNameEntry {
    /// The task's position in the task table, counting from 0.
    pub task_index: u16,
    /// The task's name as the source declares it.
    pub name: String,
}

/// The debug section of a bytecode container.
#[derive(Clone, Debug, Default)]
pub struct DebugSection {
    pub var_names: Vec<VarNameEntry>,
    pub func_names: Vec<FuncNameEntry>,
    /// Bytecode-offset → source-location mappings (debug section Tag 1).
    /// Empty when no source map is present.
    ///
    /// Invariant: entries are sorted by `(function_id, bytecode_offset)` so
    /// that [`lookup_source_location`](Self::lookup_source_location) can use
    /// a binary search. [`crate::builder::ContainerBuilder::build`] restores
    /// this order; callers constructing a `DebugSection` directly (or
    /// hand-crafting on-disk bytes) must do so themselves.
    pub line_map: Vec<LineMapEntry>,
    /// STRING variable data-region layouts (debug section Tag 4).
    pub string_layouts: Vec<StringLayoutEntry>,
    /// Source file table (debug section Tag 6).
    ///
    /// Index-addressed by `LineMapEntry.file_id`. Each entry pairs a path
    /// with a BLAKE3 hash of the file's source bytes for drift detection.
    pub source_files: Vec<SourceFileEntry>,
    /// Enumeration type definitions (debug section Tags 9 and 12): each
    /// enumeration type's member names and the value each holds.
    pub enum_defs: Vec<EnumDefEntry>,
    /// The variables nothing outside the program may write (debug section
    /// Tag 11). `None` when the section has no Tag 11 payload: the compiler
    /// recorded nothing, so no variable is known to be safe to write. That
    /// is not the same as an empty table (REQ-VA-container-014).
    pub read_only_vars: Option<Vec<ReadOnlyVarEntry>>,
    /// The names of the tasks the source names (debug section Tag 13), in
    /// task-table order. A task without an entry has no name: the implicit
    /// task of a program declared without a `CONFIGURATION`, or any task of
    /// a container written before Tag 13 existed.
    pub task_names: Vec<TaskNameEntry>,
}

/// Sorts a line map by `(function_id, bytecode_offset)` to satisfy the
/// invariant required by [`DebugSection::lookup_source_location`].
pub(crate) fn sort_line_map(entries: &mut [LineMapEntry]) {
    entries.sort_by_key(|e| (e.function_id.raw(), e.bytecode_offset));
}

impl DebugSection {
    /// Returns the serialized size of this debug section in bytes.
    pub fn section_size(&self) -> u32 {
        let sub_tables = self.sub_tables();
        // Header: sub_table_count(2) + directory entries
        let header_size = 2 + sub_tables.len() as u32 * DIR_ENTRY_SIZE;
        header_size
            + sub_tables
                .iter()
                .map(|(_, payload)| payload.len() as u32)
                .sum::<u32>()
    }

    /// Writes the debug section to the given writer.
    pub fn write_to(&self, w: &mut impl Write) -> Result<(), ContainerError> {
        let sub_tables = self.sub_tables();
        w.write_all(&(sub_tables.len() as u16).to_le_bytes())?;

        // Write a directory entry for each sub-table, then the payloads in
        // directory order.
        for (tag, payload) in &sub_tables {
            w.write_all(&tag.to_le_bytes())?;
            w.write_all(&0u16.to_le_bytes())?; // reserved
            w.write_all(&(payload.len() as u32).to_le_bytes())?;
        }
        for (_, payload) in &sub_tables {
            w.write_all(payload)?;
        }

        Ok(())
    }

    /// The sub-tables this section writes, in directory order, each with its
    /// encoded payload. A sub-table with no entries is left out, except the
    /// read-only variables', whose absence says that they are not known.
    ///
    /// This is the one place that lists the sub-tables a section writes, so
    /// the directory, the payloads and [`section_size`](Self::section_size)
    /// cannot disagree.
    fn sub_tables(&self) -> Vec<(u16, Vec<u8>)> {
        [
            (
                TAG_LINE_MAP,
                encode_non_empty(&self.line_map, encode_line_map_entry),
            ),
            (
                TAG_VAR_NAME,
                encode_non_empty(&self.var_names, encode_var_name_entry),
            ),
            (
                TAG_FUNC_NAME,
                encode_non_empty(&self.func_names, encode_func_name_entry),
            ),
            (
                TAG_STRING_LAYOUT,
                encode_non_empty(&self.string_layouts, encode_string_layout_entry),
            ),
            (
                TAG_SOURCE_FILE,
                encode_non_empty(&self.source_files, encode_source_file_entry),
            ),
            (
                TAG_ENUM_DEF,
                encode_non_empty(&self.enum_defs, encode_enum_def_entry),
            ),
            (
                TAG_READ_ONLY_VAR,
                self.read_only_vars
                    .as_deref()
                    .map(|entries| encode_entries(entries, encode_read_only_var_entry)),
            ),
            (
                TAG_ENUM_VALUE,
                encode_non_empty(
                    &self
                        .enum_defs
                        .iter()
                        .filter(|entry| !entry.is_positional())
                        .collect::<Vec<_>>(),
                    encode_enum_value_entry,
                ),
            ),
            (
                TAG_TASK_NAME,
                encode_non_empty(&self.task_names, encode_task_name_entry),
            ),
        ]
        .into_iter()
        .filter_map(|(tag, payload)| Some((tag, payload?)))
        .collect()
    }

    /// Reads a debug section from the given reader.
    pub fn read_from(r: &mut impl Read) -> Result<Self, ContainerError> {
        let sub_table_count = read_u16(r)? as usize;

        // Read directory entries.
        let mut directory = Vec::with_capacity(sub_table_count);
        for _ in 0..sub_table_count {
            let mut entry_buf = [0u8; 8];
            r.read_exact(&mut entry_buf)?;
            let tag = u16::from_le_bytes([entry_buf[0], entry_buf[1]]);
            // entry_buf[2..4] is reserved
            let size = u32::from_le_bytes([entry_buf[4], entry_buf[5], entry_buf[6], entry_buf[7]]);
            directory.push((tag, size));
        }

        let mut section = DebugSection::default();
        let mut enum_values = Vec::new();

        // Read payloads in directory order, skipping unknown tags.
        for (tag, size) in &directory {
            match *tag {
                TAG_LINE_MAP => section.line_map = read_entries(r, read_line_map_entry)?,
                TAG_VAR_NAME => section.var_names = read_entries(r, read_var_name_entry)?,
                TAG_FUNC_NAME => section.func_names = read_entries(r, read_func_name_entry)?,
                TAG_STRING_LAYOUT => {
                    section.string_layouts = read_entries(r, read_string_layout_entry)?
                }
                TAG_SOURCE_FILE => section.source_files = read_entries(r, read_source_file_entry)?,
                TAG_ENUM_DEF => section.enum_defs = read_entries(r, read_enum_def_entry)?,
                TAG_READ_ONLY_VAR => {
                    section.read_only_vars = Some(read_entries(r, read_read_only_var_entry)?)
                }
                TAG_ENUM_VALUE => enum_values = read_entries(r, read_enum_value_entry)?,
                TAG_TASK_NAME => section.task_names = read_entries(r, read_task_name_entry)?,
                _ => {
                    // Skip unknown tags by reading and discarding their payload.
                    let mut skip_buf = vec![0u8; *size as usize];
                    r.read_exact(&mut skip_buf)?;
                }
            }
        }

        // Tags may come in any order, so the values join the names once both
        // are read.
        for (type_name, ordinals) in enum_values {
            let entry = section
                .enum_defs
                .iter_mut()
                .find(|entry| entry.type_name == type_name)
                .filter(|entry| entry.values.len() == ordinals.len())
                .ok_or(ContainerError::InvalidDebugSection)?;
            entry.ordinals = ordinals;
        }

        Ok(section)
    }

    /// The name the TASK_NAME sub-table (Tag 13) records for the task at
    /// `task_index` in the task table, or `None` when it records none. When
    /// the sub-table holds more than one entry for an index, the first one
    /// wins.
    pub fn task_name(&self, task_index: usize) -> Option<&str> {
        self.task_names
            .iter()
            .find(|entry| usize::from(entry.task_index) == task_index)
            .map(|entry| entry.name.as_str())
    }

    /// Each name the section holds that is longer than [`MAX_NAME_BYTES`]
    /// bytes of UTF-8, in the order the section writes them: a variable's
    /// name and type name, a function's name, an enumeration's type name and
    /// member names, and a task's name (REQ-CF-container-045).
    ///
    /// Each is written after a one-byte length, so a section that holds one
    /// does not read back as it was written.
    pub fn long_names(&self) -> impl Iterator<Item = &str> {
        let variables = self
            .var_names
            .iter()
            .flat_map(|entry| [entry.name.as_str(), entry.type_name.as_str()]);
        let functions = self.func_names.iter().map(|entry| entry.name.as_str());
        let enumerations = self.enum_defs.iter().flat_map(|entry| {
            core::iter::once(entry.type_name.as_str())
                .chain(entry.values.iter().map(String::as_str))
        });
        let tasks = self.task_names.iter().map(|entry| entry.name.as_str());
        variables
            .chain(functions)
            .chain(enumerations)
            .chain(tasks)
            .filter(|name| name.len() > MAX_NAME_BYTES)
    }

    /// Looks up the source location for a given function and bytecode offset.
    ///
    /// Returns the entry whose `bytecode_offset` is the largest value
    /// `<= bytecode_offset` for the given function. This implements the
    /// standard "find enclosing source line" lookup used by debuggers when
    /// the PC does not exactly match an entry. Returns `None` if no entry
    /// for that function precedes the requested offset.
    ///
    /// Runs in O(log N) by binary-searching the slice; relies on the
    /// `(function_id, bytecode_offset)` sort invariant documented on
    /// [`Self::line_map`].
    pub fn lookup_source_location(
        &self,
        function_id: FunctionId,
        bytecode_offset: u16,
    ) -> Option<LineMapEntry> {
        // Find the position one past the last entry that is <= the requested
        // key. The predecessor (if any) within the same function is the hit.
        let key = (function_id.raw(), bytecode_offset);
        let upper = self
            .line_map
            .partition_point(|e| (e.function_id.raw(), e.bytecode_offset) <= key);
        let candidate = self.line_map.get(upper.checked_sub(1)?)?;
        if candidate.function_id == function_id {
            Some(*candidate)
        } else {
            None
        }
    }
}

// Every sub-table's payload is a u16 entry count followed by the entries. The
// functions below are the on-disk layout of each kind of entry, which
// `specs/design/bytecode-container-format.md` specifies per tag.

/// Encodes `entries` as a sub-table payload, or `None` when there are none.
fn encode_non_empty<T>(entries: &[T], encode_entry: fn(&T, &mut Vec<u8>)) -> Option<Vec<u8>> {
    (!entries.is_empty()).then(|| encode_entries(entries, encode_entry))
}

/// Encodes `entries` as a sub-table payload: the entry count, then each
/// entry.
fn encode_entries<T>(entries: &[T], encode_entry: fn(&T, &mut Vec<u8>)) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for entry in entries {
        encode_entry(entry, &mut payload);
    }
    payload
}

/// Reads a sub-table payload: the entry count, then each entry.
fn read_entries<R: Read, T>(
    r: &mut R,
    read_entry: fn(&mut R) -> Result<T, ContainerError>,
) -> Result<Vec<T>, ContainerError> {
    let count = read_u16(r)? as usize;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        entries.push(read_entry(r)?);
    }
    Ok(entries)
}

fn read_u16(r: &mut impl Read) -> Result<u16, ContainerError> {
    let mut buf2 = [0u8; 2];
    r.read_exact(&mut buf2)?;
    Ok(u16::from_le_bytes(buf2))
}

/// Writes a name as a one-byte length and its UTF-8 bytes. A name longer
/// than [`MAX_NAME_BYTES`] does not fit; [`DebugSection::long_names`] finds
/// one, and the compiler refuses a program that needs one
/// (REQ-CF-codegen-046).
fn encode_short_string(text: &str, out: &mut Vec<u8>) {
    out.push(text.len() as u8);
    out.extend_from_slice(text.as_bytes());
}

/// Reads a name written by [`encode_short_string`].
fn read_short_string(r: &mut impl Read) -> Result<String, ContainerError> {
    let mut len_buf = [0u8; 1];
    r.read_exact(&mut len_buf)?;
    let mut text_buf = vec![0u8; len_buf[0] as usize];
    r.read_exact(&mut text_buf)?;
    String::from_utf8(text_buf).map_err(|_| ContainerError::InvalidDebugSection)
}

fn encode_line_map_entry(entry: &LineMapEntry, out: &mut Vec<u8>) {
    out.extend_from_slice(&entry.function_id.to_le_bytes());
    out.extend_from_slice(&entry.bytecode_offset.to_le_bytes());
    out.extend_from_slice(&entry.file_id.to_le_bytes());
    out.extend_from_slice(&entry.source_line.to_le_bytes());
    out.extend_from_slice(&entry.source_column.to_le_bytes());
}

fn read_line_map_entry(r: &mut impl Read) -> Result<LineMapEntry, ContainerError> {
    let mut entry_buf = [0u8; LINE_MAP_ENTRY_SIZE];
    r.read_exact(&mut entry_buf)?;
    Ok(LineMapEntry {
        function_id: FunctionId::new(u16::from_le_bytes([entry_buf[0], entry_buf[1]])),
        bytecode_offset: u16::from_le_bytes([entry_buf[2], entry_buf[3]]),
        file_id: SourceFileId::new(u16::from_le_bytes([entry_buf[4], entry_buf[5]])),
        source_line: SourceLine::new(u16::from_le_bytes([entry_buf[6], entry_buf[7]])),
        source_column: SourceColumn::new(u16::from_le_bytes([entry_buf[8], entry_buf[9]])),
    })
}

fn encode_var_name_entry(entry: &VarNameEntry, out: &mut Vec<u8>) {
    out.extend_from_slice(&entry.var_index.to_le_bytes());
    out.extend_from_slice(&entry.function_id.to_le_bytes());
    out.push(entry.var_section);
    out.push(entry.iec_type_tag);
    encode_short_string(&entry.name, out);
    encode_short_string(&entry.type_name, out);
}

fn read_var_name_entry(r: &mut impl Read) -> Result<VarNameEntry, ContainerError> {
    let mut hdr = [0u8; 6];
    r.read_exact(&mut hdr)?;
    Ok(VarNameEntry {
        var_index: VarIndex::new(u16::from_le_bytes([hdr[0], hdr[1]])),
        function_id: FunctionId::new(u16::from_le_bytes([hdr[2], hdr[3]])),
        var_section: hdr[4],
        iec_type_tag: hdr[5],
        name: read_short_string(r)?,
        type_name: read_short_string(r)?,
    })
}

fn encode_func_name_entry(entry: &FuncNameEntry, out: &mut Vec<u8>) {
    out.extend_from_slice(&entry.function_id.to_le_bytes());
    encode_short_string(&entry.name, out);
}

fn read_func_name_entry(r: &mut impl Read) -> Result<FuncNameEntry, ContainerError> {
    Ok(FuncNameEntry {
        function_id: FunctionId::new(read_u16(r)?),
        name: read_short_string(r)?,
    })
}

fn encode_task_name_entry(entry: &TaskNameEntry, out: &mut Vec<u8>) {
    out.extend_from_slice(&entry.task_index.to_le_bytes());
    encode_short_string(&entry.name, out);
}

fn read_task_name_entry(r: &mut impl Read) -> Result<TaskNameEntry, ContainerError> {
    Ok(TaskNameEntry {
        task_index: read_u16(r)?,
        name: read_short_string(r)?,
    })
}

fn encode_string_layout_entry(entry: &StringLayoutEntry, out: &mut Vec<u8>) {
    out.extend_from_slice(&entry.var_index.to_le_bytes());
    out.extend_from_slice(&entry.data_offset.to_le_bytes());
    out.extend_from_slice(&entry.max_length.to_le_bytes());
}

fn read_string_layout_entry(r: &mut impl Read) -> Result<StringLayoutEntry, ContainerError> {
    let mut entry_buf = [0u8; STRING_LAYOUT_ENTRY_SIZE];
    r.read_exact(&mut entry_buf)?;
    Ok(StringLayoutEntry {
        var_index: VarIndex::new(u16::from_le_bytes([entry_buf[0], entry_buf[1]])),
        data_offset: u32::from_le_bytes([entry_buf[2], entry_buf[3], entry_buf[4], entry_buf[5]]),
        max_length: u16::from_le_bytes([entry_buf[6], entry_buf[7]]),
    })
}

fn encode_source_file_entry(entry: &SourceFileEntry, out: &mut Vec<u8>) {
    let path_bytes = entry.path.as_bytes();
    out.extend_from_slice(&(path_bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(path_bytes);
    out.extend_from_slice(&entry.content_hash);
}

fn read_source_file_entry(r: &mut impl Read) -> Result<SourceFileEntry, ContainerError> {
    let path_len = read_u16(r)? as usize;
    let mut path_bytes = vec![0u8; path_len];
    r.read_exact(&mut path_bytes)?;
    let path = String::from_utf8(path_bytes).map_err(|_| ContainerError::InvalidDebugSection)?;
    let mut content_hash = [0u8; SOURCE_FILE_HASH_LEN];
    r.read_exact(&mut content_hash)?;
    Ok(SourceFileEntry { path, content_hash })
}

fn encode_enum_def_entry(entry: &EnumDefEntry, out: &mut Vec<u8>) {
    encode_short_string(&entry.type_name, out);
    out.extend_from_slice(&(entry.values.len() as u16).to_le_bytes());
    for value in &entry.values {
        encode_short_string(value, out);
    }
}

/// Reads a Tag 9 entry. Its members hold their positions until a Tag 12
/// entry for the type says otherwise (REQ-EN-container-067).
fn read_enum_def_entry(r: &mut impl Read) -> Result<EnumDefEntry, ContainerError> {
    let type_name = read_short_string(r)?;
    let value_count = read_u16(r)? as usize;
    let mut values = Vec::with_capacity(value_count);
    for _ in 0..value_count {
        values.push(read_short_string(r)?);
    }
    Ok(EnumDefEntry::positional(type_name, values))
}

fn encode_enum_value_entry(entry: &&EnumDefEntry, out: &mut Vec<u8>) {
    encode_short_string(&entry.type_name, out);
    out.extend_from_slice(&(entry.ordinals.len() as u16).to_le_bytes());
    for ordinal in &entry.ordinals {
        out.extend_from_slice(&ordinal.to_le_bytes());
    }
}

/// Reads a Tag 12 entry: a type name and the value of each of its members,
/// in the order its Tag 9 entry names them.
fn read_enum_value_entry(r: &mut impl Read) -> Result<(String, Vec<i32>), ContainerError> {
    let type_name = read_short_string(r)?;
    let value_count = read_u16(r)? as usize;
    let mut ordinals = Vec::with_capacity(value_count);
    for _ in 0..value_count {
        let mut bytes = [0u8; 4];
        r.read_exact(&mut bytes)?;
        ordinals.push(i32::from_le_bytes(bytes));
    }
    Ok((type_name, ordinals))
}

fn encode_read_only_var_entry(entry: &ReadOnlyVarEntry, out: &mut Vec<u8>) {
    out.extend_from_slice(&entry.var_index.to_le_bytes());
    out.push(entry.reason);
    out.push(0); // reserved
}

fn read_read_only_var_entry(r: &mut impl Read) -> Result<ReadOnlyVarEntry, ContainerError> {
    let mut entry_buf = [0u8; READ_ONLY_VAR_ENTRY_SIZE];
    r.read_exact(&mut entry_buf)?;
    // entry_buf[3] is reserved
    Ok(ReadOnlyVarEntry {
        var_index: VarIndex::new(u16::from_le_bytes([entry_buf[0], entry_buf[1]])),
        reason: entry_buf[2],
    })
}

#[cfg(test)]
mod tests;
