//! A handle to one variable, and reading and writing its value.

use ironplc_container::debug_format::{DecodeError, EncodeError, Encoded, Value, ValueType};
use ironplc_container::debug_section::{iec_type_tag, var_section, EnumDefEntry, VarNameEntry};
use ironplc_container::{
    string_region_size, CharWidth, Slot, StoredString, StringLayoutEntry, VarIndex,
};
use ironplc_vm::error::Trap;
use ironplc_vm::{VariableView, VmRunning};

use crate::error::{AccessError, ReadOnlyReason};

/// The type names the debug section gives an array of strings.
const ARRAY_OF_STRING: &str = "ARRAY OF STRING";
const ARRAY_OF_WSTRING: &str = "ARRAY OF WSTRING";

/// A program variable or global, found by [`Variables::find`].
///
/// The handle holds whatever is needed to reach the variable, and none of it
/// is public: the same handle reads and writes, whether the value lives in a
/// slot or in the data region. It belongs to the container it was found in.
///
/// [`Variables::find`]: crate::Variables::find
#[derive(Clone, Debug)]
pub struct Variable {
    name: String,
    type_name: String,
    var_index: VarIndex,
    section: Option<VarSection>,
    storage: Storage,
    read_only: Option<ReadOnlyReason>,
}

/// The section of a program or configuration a variable is declared in.
///
/// It describes the declaration; it does not decide whether the variable can
/// be written (`specs/design/vm-variable-access.md` §1.5).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VarSection {
    /// `VAR`
    Var,
    /// `VAR_TEMP`
    Temp,
    /// `VAR_INPUT`
    Input,
    /// `VAR_OUTPUT`
    Output,
    /// `VAR_IN_OUT`
    InOut,
    /// `VAR_EXTERNAL`
    External,
    /// `VAR_GLOBAL`
    Global,
}

impl VarSection {
    /// The section the debug section's code `code` names, or `None` for a
    /// code this version does not know.
    fn from_code(code: u8) -> Option<VarSection> {
        Some(match code {
            var_section::VAR => VarSection::Var,
            var_section::VAR_TEMP => VarSection::Temp,
            var_section::VAR_INPUT => VarSection::Input,
            var_section::VAR_OUTPUT => VarSection::Output,
            var_section::VAR_IN_OUT => VarSection::InOut,
            var_section::VAR_EXTERNAL => VarSection::External,
            var_section::VAR_GLOBAL => VarSection::Global,
            _ => return None,
        })
    }
}

/// Where a variable's value lives, and how it is encoded there.
#[derive(Clone, Debug)]
enum Storage {
    /// The whole value is in the variable's slot.
    Slot(ValueType),
    /// An enumeration whose slot holds the number of one of the members its
    /// type's entry records.
    Enumerated(EnumDefEntry),
    /// A `STRING` or `WSTRING` whose header starts at `data_offset` in the
    /// data region.
    String {
        data_offset: u32,
        capacity: u16,
        char_width: CharWidth,
    },
    /// A type this API does not read or write.
    Unsupported,
}

impl Variable {
    /// The handle for the variable `entry` names. `string` is its string
    /// layout, `enumeration` its type's members when the type is an
    /// enumeration, and `read_only` why nothing outside the program may write
    /// it.
    pub(crate) fn new(
        entry: &VarNameEntry,
        string: Option<&StringLayoutEntry>,
        enumeration: Option<&EnumDefEntry>,
        read_only: Option<ReadOnlyReason>,
    ) -> Variable {
        let storage = match (entry.iec_type_tag, string) {
            (iec_type_tag::STRING, Some(layout)) => Storage::String {
                data_offset: layout.data_offset,
                capacity: layout.max_length,
                char_width: CharWidth::Narrow,
            },
            (iec_type_tag::WSTRING, Some(layout)) => Storage::String {
                data_offset: layout.data_offset,
                capacity: layout.max_length,
                char_width: CharWidth::Wide,
            },
            (tag, _) => match enumeration {
                // An enumeration is recorded under the tag of the integer that
                // holds it, and recognized by its type's name
                // (REQ-VA-vm-variables-024).
                Some(members) => Storage::Enumerated(members.clone()),
                None => ValueType::from_slot_tag(tag).map_or(Storage::Unsupported, Storage::Slot),
            },
        };
        Variable {
            name: entry.name.clone(),
            type_name: entry.type_name.clone(),
            var_index: entry.var_index,
            section: VarSection::from_code(entry.var_section),
            storage,
            read_only,
        }
    }

    /// The slot the debug section records for the variable.
    pub(crate) fn var_index(&self) -> VarIndex {
        self.var_index
    }

    /// The variable's name, as declared (REQ-VA-vm-variables-004).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The variable's declared type name, such as `INT`, `STRING` or the name
    /// of a subrange or enumeration type (REQ-VA-vm-variables-004).
    pub fn type_name(&self) -> &str {
        &self.type_name
    }

    /// The type the variable reads and writes as: a subrange's base type, and
    /// for a string its capacity in code units. `None` for a type this API
    /// does not read or write (REQ-VA-vm-variables-005).
    pub fn value_type(&self) -> Option<ValueType> {
        match self.storage {
            Storage::Slot(value_type) => Some(value_type),
            Storage::Enumerated(_) => Some(ValueType::Enumerated),
            Storage::String {
                capacity,
                char_width: CharWidth::Narrow,
                ..
            } => Some(ValueType::String { capacity }),
            Storage::String {
                capacity,
                char_width: CharWidth::Wide,
                ..
            } => Some(ValueType::WString { capacity }),
            Storage::Unsupported => None,
        }
    }

    /// For an enumeration, each member in declaration order: its name, as
    /// [`read`](Self::read) returns it, and the number its storage holds for
    /// it (REQ-VA-vm-variables-067). `None` for any other variable
    /// (REQ-VA-vm-variables-068).
    ///
    /// For a surface that shows an enumeration as a number; reading and
    /// writing still go by the member's name.
    pub fn enumeration_members(&self) -> Option<impl Iterator<Item = (&str, i32)> + '_> {
        match &self.storage {
            Storage::Enumerated(members) => Some(
                members
                    .values
                    .iter()
                    .map(String::as_str)
                    .zip(members.ordinals.iter().copied()),
            ),
            _ => None,
        }
    }

    /// `false` exactly when [`write`](Self::write) refuses the variable as
    /// read-only (REQ-VA-vm-variables-004).
    pub fn is_writable(&self) -> bool {
        self.read_only.is_none()
    }

    /// Why [`write`](Self::write) refuses the variable, or `None` exactly
    /// when it is writable (REQ-VA-vm-variables-008).
    pub fn read_only_reason(&self) -> Option<ReadOnlyReason> {
        self.read_only
    }

    /// The section the variable is declared in, or `None` for one the
    /// container records in a form this version does not know
    /// (REQ-VA-vm-variables-009).
    pub fn section(&self) -> Option<VarSection> {
        self.section
    }

    /// Reads the variable's value from a VM in any state: running, stopped
    /// or faulted (REQ-VA-vm-variables-030). A read changes nothing in the VM
    /// (REQ-VA-vm-variables-031).
    pub fn read(&self, vm: &impl VariableView) -> Result<Value, AccessError> {
        match &self.storage {
            Storage::Slot(_) | Storage::Enumerated(_) => self.decode_slot(self.read_slot(vm)?),
            Storage::String {
                data_offset,
                capacity,
                char_width,
            } => {
                let stored =
                    self.stored_string(vm.data_region(), *data_offset, *capacity, *char_width)?;
                Value::decode_string(stored.char_width, stored.content)
                    .map_err(|error| self.decode_error(error))
            }
            Storage::Unsupported => Err(self.unsupported()),
        }
    }

    /// Reads the string at position `index`, counting from 0, of an
    /// `ARRAY OF STRING` or `ARRAY OF WSTRING` variable
    /// (REQ-VA-vm-variables-080). [`AccessError::Unsupported`] for a variable
    /// of any other type (REQ-VA-vm-variables-081).
    ///
    /// The caller keeps `index` within the declared bounds: the container
    /// records no bounds for a variable. A position whose storage is not a
    /// string of the array's element type is
    /// [`AccessError::ContainerMismatch`] (REQ-VA-vm-variables-082).
    pub fn read_string_element(
        &self,
        vm: &impl VariableView,
        index: u32,
    ) -> Result<String, AccessError> {
        if !matches!(self.type_name.as_str(), ARRAY_OF_STRING | ARRAY_OF_WSTRING) {
            return Err(self.unsupported());
        }
        let mismatch = || AccessError::ContainerMismatch {
            variable: self.name.clone(),
        };
        // The slot holds where the array starts. Every element has the
        // layout of the first, whose header gives its capacity and encoding.
        let start = u32::try_from(self.read_slot(vm)?.as_u64()).map_err(|_| mismatch())?;
        let first = StoredString::read(vm.data_region(), start).map_err(|_| mismatch())?;
        let offset = index
            .checked_mul(string_region_size(first.max_length, first.char_width))
            .and_then(|distance| start.checked_add(distance))
            .ok_or_else(mismatch)?;
        let element =
            self.stored_string(vm.data_region(), offset, first.max_length, first.char_width)?;
        match Value::decode_string(element.char_width, element.content) {
            Ok(Value::String(text)) => Ok(text),
            Ok(_) => Err(mismatch()),
            Err(error) => Err(self.decode_error(error)),
        }
    }

    /// Writes `value` to the variable of a running VM
    /// (REQ-VA-vm-variables-040).
    ///
    /// The checks come in this order: whether the variable may be written at
    /// all ([`AccessError::ReadOnly`]), whether its type is one this API
    /// writes ([`AccessError::Unsupported`]), whether its type holds the
    /// value, and for a string whether the VM's storage is what the
    /// container records ([`AccessError::ContainerMismatch`]). A refused
    /// write stores nothing (REQ-VA-vm-variables-041). After a write the VM
    /// holds what it would hold had the program assigned the value
    /// (REQ-VA-vm-variables-042).
    pub fn write(&self, vm: &mut VmRunning<'_>, value: &Value) -> Result<(), AccessError> {
        if let Some(reason) = self.read_only {
            return Err(AccessError::ReadOnly {
                variable: self.name.clone(),
                reason,
            });
        }
        let encoded = match &self.storage {
            Storage::Enumerated(members) => members.encode(value),
            _ => self
                .value_type()
                .ok_or_else(|| self.unsupported())?
                .encode(value),
        }
        .map_err(|error| self.encode_error(error))?;
        match (encoded, &self.storage) {
            (Encoded::Slot(slot), Storage::Slot(_) | Storage::Enumerated(_)) => vm
                .write_variable_raw(self.var_index, slot.as_u64())
                .map_err(|trap| self.vm_error(trap)),
            (
                Encoded::String(content),
                Storage::String {
                    data_offset,
                    capacity,
                    char_width,
                },
            ) => {
                self.stored_string(vm.data_region(), *data_offset, *capacity, *char_width)?;
                vm.write_string(*data_offset, content.as_string_ref())
                    .map_err(|trap| self.vm_error(trap))
            }
            // `value_type` comes from `storage`, so each encoding lands in
            // the storage it was made for.
            _ => Err(self.unsupported()),
        }
    }

    /// The value `slot` holds, for a variable whose whole value is in its slot.
    pub(crate) fn decode_slot(&self, slot: Slot) -> Result<Value, AccessError> {
        match &self.storage {
            Storage::Slot(value_type) => value_type.decode_slot(slot),
            Storage::Enumerated(members) => members.decode_slot(slot),
            Storage::String { .. } | Storage::Unsupported => Err(DecodeError::NotInSlot),
        }
        .map_err(|error| self.decode_error(error))
    }

    /// How a string stores its characters, or `None` for a variable that is not
    /// a string.
    pub(crate) fn char_width(&self) -> Option<CharWidth> {
        match self.storage {
            Storage::String { char_width, .. } => Some(char_width),
            _ => None,
        }
    }

    /// The bytes of a string's content in `data_region`, without its header,
    /// or `None` for a variable that is not a string, or whose storage is not
    /// what the container records.
    pub(crate) fn string_content<'a>(&self, data_region: &'a [u8]) -> Option<&'a [u8]> {
        let Storage::String {
            data_offset,
            capacity,
            char_width,
        } = self.storage
        else {
            return None;
        };
        self.stored_string(data_region, data_offset, capacity, char_width)
            .ok()
            .map(|stored| stored.content)
    }

    /// The variable's slot.
    fn read_slot(&self, vm: &impl VariableView) -> Result<Slot, AccessError> {
        vm.read_variable_raw(self.var_index)
            .map(Slot::from_u64)
            .map_err(|trap| self.vm_error(trap))
    }

    /// The string at `data_offset` in `data_region`, when its header has the
    /// capacity and encoding the container records for this variable and its
    /// length is within that capacity; otherwise
    /// [`AccessError::ContainerMismatch`] (REQ-VA-vm-variables-044).
    fn stored_string<'a>(
        &self,
        data_region: &'a [u8],
        data_offset: u32,
        capacity: u16,
        char_width: CharWidth,
    ) -> Result<StoredString<'a>, AccessError> {
        StoredString::read(data_region, data_offset)
            .ok()
            .filter(|stored| {
                stored.max_length == capacity
                    && stored.char_width == char_width
                    && stored.content.len() <= usize::from(capacity) * char_width.as_usize()
            })
            .ok_or_else(|| AccessError::ContainerMismatch {
                variable: self.name.clone(),
            })
    }

    /// The error for stored content that has no value.
    fn decode_error(&self, error: DecodeError) -> AccessError {
        match error {
            // A `WSTRING` holding an unpaired surrogate
            // (REQ-VA-vm-variables-032), an `LDATE` or `LDATE_AND_TIME`
            // after 9999-12-31, or an enumeration holding a number none of
            // its members holds (REQ-VA-vm-variables-033).
            DecodeError::UnpairedSurrogate | DecodeError::NoValue => AccessError::Unrepresentable {
                variable: self.name.clone(),
            },
            // `storage` decodes a string from the data region and an
            // enumeration through its members, so no slot of a type held
            // elsewhere reaches the codec.
            DecodeError::NotInSlot => self.unsupported(),
        }
    }

    /// The error for a value the variable's type cannot hold.
    fn encode_error(&self, error: EncodeError) -> AccessError {
        let variable = self.name.clone();
        let declared_type = self.type_name.clone();
        match error {
            EncodeError::TypeMismatch => AccessError::TypeMismatch {
                variable,
                declared_type,
            },
            EncodeError::OutOfRange => AccessError::OutOfRange {
                variable,
                declared_type,
            },
            EncodeError::CharacterNotRepresentable {
                character,
                position,
            } => AccessError::CharacterNotRepresentable {
                variable,
                character,
                position,
            },
            EncodeError::TooLong { capacity, length } => AccessError::TooLong {
                variable,
                capacity,
                length,
            },
            // `write` encodes an enumeration through its members, so
            // `ValueType::Enumerated` never reaches the codec alone.
            EncodeError::NeedsMembers => AccessError::Unsupported {
                variable,
                declared_type,
            },
        }
    }

    fn unsupported(&self) -> AccessError {
        AccessError::Unsupported {
            variable: self.name.clone(),
            declared_type: self.type_name.clone(),
        }
    }

    fn vm_error(&self, trap: Trap) -> AccessError {
        AccessError::Vm {
            variable: self.name.clone(),
            trap,
        }
    }
}
