//! Why a variable cannot be found, read or written.

use std::fmt;

use ironplc_vm::error::Trap;

/// Why a variable cannot be written from outside the program
/// (`specs/design/vm-variable-access.md` §1.5).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadOnlyReason {
    /// The variable is `CONSTANT`: declared so, or inferred so by the
    /// compiler because nothing in the program writes it. The compiled
    /// program may use its initial value in place of reading it.
    Constant,
    /// A global the VM maintains, such as `__SYSTEM_UP_TIME`, which it
    /// overwrites before every scan.
    MaintainedByVm,
    /// The container does not record, in a form this version understands,
    /// whether the variable can be written: it comes from a compiler older
    /// than this API, or records a reason this version does not know.
    NotRecorded,
}

impl fmt::Display for ReadOnlyReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ReadOnlyReason::Constant => "it is constant",
            ReadOnlyReason::MaintainedByVm => "the VM maintains it",
            ReadOnlyReason::NotRecorded => {
                "the container does not record which variables can be written"
            }
        })
    }
}

/// Why a variable cannot be found, read or written.
///
/// Every error from [`find`](crate::Variables::find),
/// [`read`](crate::Variable::read) or [`write`](crate::Variable::write)
/// carries the name of the variable, and its declared type where the type is
/// the reason (REQ-VA-vm-variables-060).
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessError {
    /// The container has no debug section, so no variable can be found by
    /// name.
    NoDebugSection,
    /// No program variable or global is called `name`; from
    /// [`find_in`](crate::Variables::find_in), no program variable of that
    /// program instance is, or the task table has no such instance.
    NotFound { name: String },
    /// The variable's type is not one this API reads and writes.
    Unsupported {
        variable: String,
        declared_type: String,
    },
    /// The value is of another kind than the variable's type holds, such as
    /// an `Int` for a `BOOL`.
    TypeMismatch {
        variable: String,
        declared_type: String,
    },
    /// The value is of the right kind, but the variable's type cannot hold it
    /// exactly.
    OutOfRange {
        variable: String,
        declared_type: String,
    },
    /// A character of a string value that the string's encoding cannot hold.
    /// `position` counts the value's characters from 0.
    CharacterNotRepresentable {
        variable: String,
        character: char,
        position: usize,
    },
    /// A string value of `length` code units, more than the variable's
    /// `capacity`. It is refused, not cut to the capacity as an assignment in
    /// the program would cut it.
    TooLong {
        variable: String,
        capacity: u16,
        length: usize,
    },
    /// Nothing outside the program may write the variable.
    ReadOnly {
        variable: String,
        reason: ReadOnlyReason,
    },
    /// The VM's storage for the variable is not what the container this
    /// handle came from records, such as when the handle is used with a VM
    /// that runs another container.
    ContainerMismatch { variable: String },
    /// The variable holds content no [`Value`](crate::Value) of its type can
    /// represent: a `WSTRING` with a surrogate code unit that is not part of a
    /// pair, an `LDATE` or `LDATE_AND_TIME` after 9999-12-31, the last day a
    /// `time::Date` holds, or an enumeration holding a number none of its
    /// members holds.
    Unrepresentable { variable: String },
    /// The VM refused the access. The checks this crate makes first leave
    /// only a corrupt data region, or a defect in this crate, to reach it.
    Vm { variable: String, trap: Trap },
}

impl fmt::Display for AccessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AccessError::NoDebugSection => write!(
                f,
                "the container has no debug section, so its variables cannot be found by name"
            ),
            AccessError::NotFound { name } => {
                write!(f, "no program variable or global is named '{name}'")
            }
            AccessError::Unsupported {
                variable,
                declared_type,
            } => write!(
                f,
                "variable '{variable}' is of type {declared_type}, which cannot be read or written as a value"
            ),
            AccessError::TypeMismatch {
                variable,
                declared_type,
            } => write!(
                f,
                "variable '{variable}' of type {declared_type} does not hold a value of that kind"
            ),
            AccessError::OutOfRange {
                variable,
                declared_type,
            } => write!(
                f,
                "variable '{variable}' of type {declared_type} cannot hold the value exactly"
            ),
            AccessError::CharacterNotRepresentable {
                variable,
                character,
                position,
            } => write!(
                f,
                "variable '{variable}' cannot hold the character U+{:04X} at position {position} of the value",
                u32::from(*character)
            ),
            AccessError::TooLong {
                variable,
                capacity,
                length,
            } => write!(
                f,
                "variable '{variable}' holds at most {capacity} characters, and the value has {length}"
            ),
            AccessError::ReadOnly { variable, reason } => {
                write!(f, "variable '{variable}' cannot be written: {reason}")
            }
            AccessError::ContainerMismatch { variable } => write!(
                f,
                "the VM's storage for variable '{variable}' is not what its container records"
            ),
            AccessError::Unrepresentable { variable } => write!(
                f,
                "variable '{variable}' holds content that no value of its type can represent"
            ),
            AccessError::Vm { variable, trap } => write!(f, "variable '{variable}': {trap}"),
        }
    }
}

impl std::error::Error for AccessError {}
