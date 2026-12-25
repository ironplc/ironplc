//! Library definitions: vendor libraries of standard operations.
//!
//! A library definition declares the functions and function blocks of a
//! vendor library under the vendor's names and types, each running one of
//! the compiler's own operations (ADR-0074,
//! `specs/design/base-sets-and-library-definitions.md`). It is a TOML file
//! under `resources/definitions/`, embedded in the compiler when it is
//! built, and it is in scope only when its library is activated, as a
//! compatibility library is.
//!
//! This module parses a definition into plain data. `declare` checks each
//! entry against its operation and declares it in a compilation's
//! environments.

mod declare;

pub(crate) use declare::{declare, function_signature};

use std::fmt;

use toml::{Table, Value};

/// The names of the bundled library definitions, as a reference names them.
pub const BUNDLED: &[&str] = &["Tc2_Standard"];

/// The text of the bundled definition named `name`, compared
/// case-sensitively, as a library reference is.
fn bundled_text(name: &str) -> Option<&'static str> {
    match name {
        "Tc2_Standard" => Some(include_str!("../resources/definitions/Tc2_Standard.toml")),
        // A definition only the analyzer's own tests activate, with the
        // forms no bundled definition uses yet: inputs that give operand
        // numbers, and entries that name no operation.
        #[cfg(test)]
        "IronPLC_Test" => Some(include_str!("library_definition/test_definition.toml")),
        _ => None,
    }
}

/// A library definition, as its file writes it.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryDefinition {
    /// The library's name, as a reference names it.
    pub name: String,
    /// Who defines the library.
    pub vendor: String,
    /// The public sources the definition was authored from. Never empty.
    pub references: Vec<String>,
    /// The function entries, in the order the file lists them.
    pub functions: Vec<FunctionEntry>,
    /// The function block entries, in the order the file lists them.
    pub function_blocks: Vec<BlockEntry>,
}

/// One function of a definition.
#[derive(Clone, Debug, PartialEq)]
pub struct FunctionEntry {
    /// The name a program calls.
    pub name: String,
    /// The name of the standard function whose operation the entry runs,
    /// or `None` for an entry IronPLC declares but cannot run yet.
    pub operation: Option<String>,
    /// The inputs, in the vendor's order.
    pub inputs: Vec<Field>,
    /// The return type.
    pub returns: EntryType,
}

/// One function block of a definition.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockEntry {
    /// The name a program declares an instance with.
    pub name: String,
    /// The name of the standard function block whose operation the entry
    /// runs, or `None` for an entry IronPLC declares but cannot run yet.
    pub operation: Option<String>,
    /// For a counter, the type it counts in, where that is not the type the
    /// operation's name counts in.
    pub width: Option<String>,
    /// The inputs, in the vendor's order.
    pub inputs: Vec<Field>,
    /// The outputs, in the vendor's order.
    pub outputs: Vec<Field>,
    /// The fields the operation keeps, such as an edge detector's memory.
    pub internals: Vec<Field>,
}

/// An input, output or internal field of an entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub field_type: EntryType,
    /// For a function's input, which of the operation's operands it is,
    /// counting from 1, where the vendor lists the inputs in another order
    /// than the operation's. `None` for the operand at the input's own
    /// position.
    pub operand: Option<usize>,
}

/// The type of an entry's field or result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryType {
    /// An elementary type, by name, such as `INT` or `STRING`.
    Elementary(String),
    /// A string of a stated capacity: `STRING(255)` or `WSTRING(255)`.
    SizedString { wide: bool, length: u128 },
}

impl fmt::Display for EntryType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EntryType::Elementary(name) => f.write_str(name),
            EntryType::SizedString { wide, length } => {
                write!(f, "{}STRING({length})", if *wide { "W" } else { "" })
            }
        }
    }
}

/// Why a definition does not load: what is wrong, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefinitionError {
    /// The definition's name, as its file or its reference names it.
    pub definition: String,
    /// What is wrong, naming the entry where there is one.
    pub message: String,
}

impl fmt::Display for DefinitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "library definition {}: {}",
            self.definition, self.message
        )
    }
}

impl LibraryDefinition {
    /// The bundled definition named `name`, or `None` when no bundled
    /// definition has that name.
    pub fn bundled(name: &str) -> Option<Result<LibraryDefinition, DefinitionError>> {
        bundled_text(name).map(|text| LibraryDefinition::from_toml(text, name))
    }

    /// Parses a definition from `text`. `origin` names it in an error.
    pub fn from_toml(text: &str, origin: &str) -> Result<LibraryDefinition, DefinitionError> {
        let error = |message: String| DefinitionError {
            definition: origin.to_string(),
            message,
        };
        let table: Table = text
            .parse()
            .map_err(|err: toml::de::Error| error(err.message().to_string()))?;
        let mut reader = Reader::new(&table, "the definition");
        let name = reader.string("name").map_err(error)?;
        let vendor = reader.string("vendor").map_err(error)?;
        let references = reader.strings("references").map_err(error)?;
        if references.is_empty() {
            return Err(error("`references` is empty".to_string()));
        }
        let functions = reader
            .tables("function")
            .map_err(error)?
            .into_iter()
            .map(function_entry)
            .collect::<Result<Vec<_>, _>>()
            .map_err(error)?;
        let function_blocks = reader
            .tables("function_block")
            .map_err(error)?
            .into_iter()
            .map(block_entry)
            .collect::<Result<Vec<_>, _>>()
            .map_err(error)?;
        reader.finish().map_err(error)?;
        Ok(LibraryDefinition {
            name,
            vendor,
            references,
            functions,
            function_blocks,
        })
    }
}

/// Parses one function entry, as a definition or a base set writes it.
pub(crate) fn function_entry(table: &Table) -> Result<FunctionEntry, String> {
    let mut reader = Reader::new(table, "a function");
    let name = reader.string("name")?;
    let in_entry = |message: String| format!("function {name}: {message}");
    let entry = FunctionEntry {
        operation: reader.optional_string("operation").map_err(in_entry)?,
        inputs: reader.fields("inputs").map_err(in_entry)?,
        returns: entry_type(&reader.string("returns").map_err(in_entry)?).map_err(in_entry)?,
        name: name.clone(),
    };
    reader.finish().map_err(in_entry)?;
    Ok(entry)
}

fn block_entry(table: &Table) -> Result<BlockEntry, String> {
    let mut reader = Reader::new(table, "a function block");
    let name = reader.string("name")?;
    let in_entry = |message: String| format!("function block {name}: {message}");
    let entry = BlockEntry {
        operation: reader.optional_string("operation").map_err(in_entry)?,
        width: reader.optional_string("width").map_err(in_entry)?,
        inputs: reader.fields("inputs").map_err(in_entry)?,
        outputs: reader.fields("outputs").map_err(in_entry)?,
        internals: reader.optional_fields("internals").map_err(in_entry)?,
        name: name.clone(),
    };
    reader.finish().map_err(in_entry)?;
    let fields = entry
        .inputs
        .iter()
        .chain(&entry.outputs)
        .chain(&entry.internals);
    if let Some(field) = fields.into_iter().find(|field| field.operand.is_some()) {
        return Err(in_entry(format!(
            "field {} has an `operand`, which only a function's input has",
            field.name
        )));
    }
    Ok(entry)
}

/// Parses a type as a definition writes it: an elementary type's name, or
/// `STRING(n)` or `WSTRING(n)`.
fn entry_type(text: &str) -> Result<EntryType, String> {
    let upper = text.trim().to_uppercase();
    let Some((base, rest)) = upper.split_once('(') else {
        return Ok(EntryType::Elementary(upper));
    };
    let wide = match base {
        "STRING" => false,
        "WSTRING" => true,
        _ => return Err(format!("type `{text}` is not STRING(n) or WSTRING(n)")),
    };
    let length = rest
        .strip_suffix(')')
        .and_then(|digits| digits.parse::<u128>().ok())
        .filter(|length| *length > 0)
        .ok_or_else(|| format!("type `{text}` has no length"))?;
    Ok(EntryType::SizedString { wide, length })
}

/// Reads the keys of one table, so that `finish` can report a key nothing
/// read.
struct Reader<'a> {
    table: &'a Table,
    what: &'static str,
    read: Vec<&'static str>,
}

impl<'a> Reader<'a> {
    fn new(table: &'a Table, what: &'static str) -> Self {
        Self {
            table,
            what,
            read: Vec::new(),
        }
    }

    fn value(&mut self, key: &'static str) -> Option<&'a Value> {
        self.read.push(key);
        self.table.get(key)
    }

    fn string(&mut self, key: &'static str) -> Result<String, String> {
        self.optional_string(key)?
            .ok_or_else(|| format!("{} has no `{key}`", self.what))
    }

    fn optional_string(&mut self, key: &'static str) -> Result<Option<String>, String> {
        match self.value(key) {
            None => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.clone())),
            Some(_) => Err(format!("`{key}` is not a string")),
        }
    }

    /// An operand number: an integer from 1.
    fn optional_operand(&mut self, key: &'static str) -> Result<Option<usize>, String> {
        match self.value(key) {
            None => Ok(None),
            Some(Value::Integer(number)) if *number >= 1 => usize::try_from(*number)
                .map(Some)
                .map_err(|_| format!("`{key}` is too large")),
            Some(_) => Err(format!("`{key}` is not an integer from 1")),
        }
    }

    fn strings(&mut self, key: &'static str) -> Result<Vec<String>, String> {
        let Some(Value::Array(items)) = self.value(key) else {
            return Err(format!("{} has no list `{key}`", self.what));
        };
        items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| format!("`{key}` holds a value that is not a string"))
            })
            .collect()
    }

    fn tables(&mut self, key: &'static str) -> Result<Vec<&'a Table>, String> {
        match self.value(key) {
            None => Ok(Vec::new()),
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| {
                    item.as_table()
                        .ok_or_else(|| format!("`{key}` holds a value that is not a table"))
                })
                .collect(),
            Some(_) => Err(format!("`{key}` is not a list of tables")),
        }
    }

    fn fields(&mut self, key: &'static str) -> Result<Vec<Field>, String> {
        if self.table.get(key).is_none() {
            self.read.push(key);
            return Err(format!("has no `{key}`"));
        }
        self.optional_fields(key)
    }

    fn optional_fields(&mut self, key: &'static str) -> Result<Vec<Field>, String> {
        self.tables(key)?
            .into_iter()
            .map(|table| {
                let mut reader = Reader::new(table, "a field");
                let name = reader.string("name")?;
                let field_type = entry_type(&reader.string("type")?)?;
                let operand = reader.optional_operand("operand")?;
                reader.finish()?;
                Ok(Field {
                    name,
                    field_type,
                    operand,
                })
            })
            .collect()
    }

    /// Fails for a key that nothing read: a key the format does not have.
    fn finish(self) -> Result<(), String> {
        match self
            .table
            .keys()
            .find(|key| self.read.iter().all(|read| *read != key.as_str()))
        {
            Some(key) => Err(format!("{} has the unknown key `{key}`", self.what)),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod analysis_tests;
