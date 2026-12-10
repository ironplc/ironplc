//! A handle to one variable, and reading and writing its value.

use ironplc_container::debug_format::{DecodeError, EncodeError, Encoded, Value, ValueType};
use ironplc_container::debug_section::{iec_type_tag, EnumDefEntry, VarNameEntry};
use ironplc_container::{CharWidth, Slot, StoredString, StringLayoutEntry, VarIndex};
use ironplc_vm::error::Trap;
use ironplc_vm::{VariableView, VmRunning};

use crate::error::{AccessError, ReadOnlyReason};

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
    storage: Storage,
    read_only: Option<ReadOnlyReason>,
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
            storage,
            read_only,
        }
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

    /// `false` exactly when [`write`](Self::write) refuses the variable as
    /// read-only (REQ-VA-vm-variables-004).
    pub fn is_writable(&self) -> bool {
        self.read_only.is_none()
    }

    /// Reads the variable's value from a VM in any state: running, stopped
    /// or faulted (REQ-VA-vm-variables-030). A read changes nothing in the VM
    /// (REQ-VA-vm-variables-031).
    pub fn read(&self, vm: &impl VariableView) -> Result<Value, AccessError> {
        match &self.storage {
            Storage::Slot(value_type) => value_type
                .decode_slot(self.read_slot(vm)?)
                .map_err(|error| self.decode_error(error)),
            Storage::Enumerated(members) => members
                .decode_slot(self.read_slot(vm)?)
                .map_err(|error| self.decode_error(error)),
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
