//! The object table: each variable a reference can name, where it is stored
//! and how it is held.
//!
//! ADR-0089 requires every access through a reference to be checked against
//! the variable the reference names, and this table is the record of that
//! variable (`specs/design/bytecode-container-format.md`, "Object Table").
//! It is the last part of the type section, and has three lists:
//!
//! | List | Each entry |
//! |---|---|
//! | held types | how one value is held, down to each element and field |
//! | slot objects | a slot of the variable table, and the held type of its variable |
//! | run objects | where a run of the data region starts, and its held type |
//!
//! A slot whose variable is a scalar or a reference holds the value itself.
//! A slot whose variable is a string, an array or a structure holds the
//! offset of the variable's run of the data region.
//!
//! A check made against the table is only as good as the table, so
//! [`ObjectTable::validate`] says whether a table describes storage a
//! container has. The VM asks it when a container is loaded.

use std::io::{Read, Write};
use std::vec::Vec;

use crate::string_layout::string_region_size;
use crate::type_section::SLOT_BYTES;
use crate::{CharWidth, ContainerError, VarIndex};

/// How a scalar is held in its 8-byte slot.
///
/// A value narrower than 32 bits is extended by its own type's sign, so a
/// signed and an unsigned one are held differently. Wider values are all
/// held one way: a `DINT`, a `UDINT`, a `DWORD`, a `REAL` and a `TIME` are
/// each 32 bits in a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ScalarForm {
    /// A `BOOL`: 0 or 1.
    Bool = 0,
    /// 8 bits, extended by its sign: a `SINT`.
    S8 = 1,
    /// 8 bits, extended with zeros: a `USINT` or a `BYTE`.
    U8 = 2,
    /// 16 bits, extended by its sign: an `INT`.
    S16 = 3,
    /// 16 bits, extended with zeros: a `UINT` or a `WORD`.
    U16 = 4,
    /// 32 bits.
    B32 = 5,
    /// 64 bits.
    B64 = 6,
}

impl ScalarForm {
    /// The form the byte `v` encodes; an error for a byte that encodes none.
    pub fn from_u8(v: u8) -> Result<Self, ContainerError> {
        match v {
            0 => Ok(ScalarForm::Bool),
            1 => Ok(ScalarForm::S8),
            2 => Ok(ScalarForm::U8),
            3 => Ok(ScalarForm::S16),
            4 => Ok(ScalarForm::U16),
            5 => Ok(ScalarForm::B32),
            6 => Ok(ScalarForm::B64),
            _ => Err(ContainerError::InvalidHeldType(v)),
        }
    }
}

/// One field of a structure: where it starts in the structure, in bytes,
/// and the index of its held type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HeldField {
    pub offset: u32,
    pub held_type: u16,
}

/// How one value is held. An array and a structure name the held types of
/// their elements and fields by index, and each such index is lower than
/// the type's own, so the types cannot form a cycle.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum HeldType {
    /// A scalar in an 8-byte slot.
    Scalar(ScalarForm),
    /// A reference in an 8-byte slot.
    Reference,
    /// A string: its header, then room for `max_length` code units.
    String {
        char_width: CharWidth,
        max_length: u16,
    },
    /// `count` elements of the held type `element`, each `stride` bytes
    /// after the one before.
    Array {
        element: u16,
        count: u32,
        stride: u32,
    },
    /// A structure of `size` bytes, with its fields in the order they lie.
    Structure { size: u32, fields: Vec<HeldField> },
}

const KIND_SCALAR: u8 = 0;
const KIND_REFERENCE: u8 = 1;
const KIND_STRING: u8 = 2;
const KIND_ARRAY: u8 = 3;
const KIND_STRUCTURE: u8 = 4;

/// The bytes a held field takes on disk.
const HELD_FIELD_SIZE: u32 = 6;
/// The bytes a slot object takes on disk.
const SLOT_OBJECT_SIZE: u32 = 4;
/// The bytes a run object takes on disk.
const RUN_OBJECT_SIZE: u32 = 8;

impl HeldType {
    /// The bytes this held type takes on disk.
    fn disk_size(&self) -> u32 {
        match self {
            HeldType::Scalar(_) | HeldType::Reference => 2,
            HeldType::String { .. } => 4,
            HeldType::Array { .. } => 12,
            HeldType::Structure { fields, .. } => 8 + fields.len() as u32 * HELD_FIELD_SIZE,
        }
    }
}

/// A slot of the variable table a reference can name, and the held type of
/// its variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotObject {
    pub var_index: VarIndex,
    pub held_type: u16,
}

/// A run of the data region a reference can name: the byte it starts at,
/// and its held type, which gives its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunObject {
    pub data_offset: u32,
    pub held_type: u16,
}

/// What is wrong with an object table, as [`ObjectTable::validate`] finds
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectTableDefect {
    /// The held type names an element or a field type that is not before
    /// it in the table.
    TypeOrder { held_type: u16 },
    /// The array has no elements, a stride smaller than its element, or a
    /// size that does not fit in 32 bits.
    ArrayLayout { held_type: u16 },
    /// A field of the structure lies before the end of the field ahead of
    /// it, or past the structure's end.
    StructureLayout { held_type: u16 },
    /// A slot object or a run object names a held type the table does not
    /// have.
    UnknownType { held_type: u16 },
    /// The slot object's slot is not after the one before it.
    SlotOrder { var_index: VarIndex },
    /// The slot object's slot is not in the variable table.
    SlotOutOfRange { var_index: VarIndex },
    /// The run object starts before the end of the one before it.
    RunOrder { data_offset: u32 },
    /// The run object ends past the end of the data region.
    RunOutOfRange { data_offset: u32 },
}

impl core::fmt::Display for ObjectTableDefect {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ObjectTableDefect::TypeOrder { held_type } => {
                write!(
                    f,
                    "held type {held_type} names a type that is not before it"
                )
            }
            ObjectTableDefect::ArrayLayout { held_type } => {
                write!(
                    f,
                    "held type {held_type} is an array whose elements do not fit"
                )
            }
            ObjectTableDefect::StructureLayout { held_type } => {
                write!(
                    f,
                    "held type {held_type} is a structure whose fields do not fit"
                )
            }
            ObjectTableDefect::UnknownType { held_type } => {
                write!(
                    f,
                    "an object names held type {held_type}, which the table lacks"
                )
            }
            ObjectTableDefect::SlotOrder { var_index } => {
                write!(f, "the object of slot {var_index} is out of order")
            }
            ObjectTableDefect::SlotOutOfRange { var_index } => {
                write!(
                    f,
                    "the object of slot {var_index} is outside the variable table"
                )
            }
            ObjectTableDefect::RunOrder { data_offset } => {
                write!(
                    f,
                    "the run at byte {data_offset} overlaps the one before it"
                )
            }
            ObjectTableDefect::RunOutOfRange { data_offset } => {
                write!(
                    f,
                    "the run at byte {data_offset} ends outside the data region"
                )
            }
        }
    }
}

/// The object table of a container.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectTable {
    /// The held types, which the objects name by index.
    pub held_types: Vec<HeldType>,
    /// The slots a reference can name, in the order of their slots.
    pub slots: Vec<SlotObject>,
    /// The runs of the data region a reference can name, in the order they
    /// lie.
    pub runs: Vec<RunObject>,
}

impl ObjectTable {
    /// Whether the table has no held type and no object.
    pub fn is_empty(&self) -> bool {
        self.held_types.is_empty() && self.slots.is_empty() && self.runs.is_empty()
    }

    /// The bytes the table takes on disk.
    pub fn section_size(&self) -> u32 {
        let types: u32 = self.held_types.iter().map(HeldType::disk_size).sum();
        2 + types
            + 2
            + self.slots.len() as u32 * SLOT_OBJECT_SIZE
            + 4
            + self.runs.len() as u32 * RUN_OBJECT_SIZE
    }

    /// Writes the table: the count of held types and each held type, the
    /// count of slot objects and each one, then the count of run objects
    /// and each one.
    pub fn write_to(&self, w: &mut impl Write) -> Result<(), ContainerError> {
        w.write_all(&(self.held_types.len() as u16).to_le_bytes())?;
        for held in &self.held_types {
            match held {
                HeldType::Scalar(form) => w.write_all(&[KIND_SCALAR, *form as u8])?,
                HeldType::Reference => w.write_all(&[KIND_REFERENCE, 0])?,
                HeldType::String {
                    char_width,
                    max_length,
                } => {
                    w.write_all(&[KIND_STRING, char_width.byte_width()])?;
                    w.write_all(&max_length.to_le_bytes())?;
                }
                HeldType::Array {
                    element,
                    count,
                    stride,
                } => {
                    w.write_all(&[KIND_ARRAY, 0])?;
                    w.write_all(&element.to_le_bytes())?;
                    w.write_all(&count.to_le_bytes())?;
                    w.write_all(&stride.to_le_bytes())?;
                }
                HeldType::Structure { size, fields } => {
                    w.write_all(&[KIND_STRUCTURE, 0])?;
                    w.write_all(&(fields.len() as u16).to_le_bytes())?;
                    w.write_all(&size.to_le_bytes())?;
                    for field in fields {
                        w.write_all(&field.offset.to_le_bytes())?;
                        w.write_all(&field.held_type.to_le_bytes())?;
                    }
                }
            }
        }

        w.write_all(&(self.slots.len() as u16).to_le_bytes())?;
        for slot in &self.slots {
            w.write_all(&slot.var_index.to_le_bytes())?;
            w.write_all(&slot.held_type.to_le_bytes())?;
        }

        w.write_all(&(self.runs.len() as u32).to_le_bytes())?;
        for run in &self.runs {
            w.write_all(&run.data_offset.to_le_bytes())?;
            w.write_all(&run.held_type.to_le_bytes())?;
            w.write_all(&[0u8; 2])?; // reserved
        }
        Ok(())
    }

    /// Reads a table as [`ObjectTable::write_to`] writes it. A kind, a
    /// scalar form or a character width that names nothing is an error;
    /// whether the table describes real storage is for
    /// [`ObjectTable::validate`].
    pub fn read_from(r: &mut impl Read) -> Result<Self, ContainerError> {
        let type_count = read_u16(r)?;
        let mut held_types = Vec::with_capacity(usize::from(type_count));
        for _ in 0..type_count {
            let mut head = [0u8; 2];
            r.read_exact(&mut head)?;
            let held = match head[0] {
                KIND_SCALAR => HeldType::Scalar(ScalarForm::from_u8(head[1])?),
                KIND_REFERENCE => HeldType::Reference,
                KIND_STRING => HeldType::String {
                    char_width: CharWidth::from_u8(head[1])?,
                    max_length: read_u16(r)?,
                },
                KIND_ARRAY => HeldType::Array {
                    element: read_u16(r)?,
                    count: read_u32(r)?,
                    stride: read_u32(r)?,
                },
                KIND_STRUCTURE => {
                    let field_count = read_u16(r)?;
                    let size = read_u32(r)?;
                    let mut fields = Vec::with_capacity(usize::from(field_count));
                    for _ in 0..field_count {
                        fields.push(HeldField {
                            offset: read_u32(r)?,
                            held_type: read_u16(r)?,
                        });
                    }
                    HeldType::Structure { size, fields }
                }
                kind => return Err(ContainerError::InvalidHeldType(kind)),
            };
            held_types.push(held);
        }

        let slot_count = read_u16(r)?;
        let mut slots = Vec::with_capacity(usize::from(slot_count));
        for _ in 0..slot_count {
            slots.push(SlotObject {
                var_index: VarIndex::new(read_u16(r)?),
                held_type: read_u16(r)?,
            });
        }

        let run_count = read_u32(r)?;
        let mut runs = Vec::new();
        for _ in 0..run_count {
            let data_offset = read_u32(r)?;
            let held_type = read_u16(r)?;
            read_u16(r)?; // reserved
            runs.push(RunObject {
                data_offset,
                held_type,
            });
        }

        Ok(ObjectTable {
            held_types,
            slots,
            runs,
        })
    }

    /// Checks that the table describes storage a container with
    /// `num_variables` slots and a data region of `data_region_bytes` bytes
    /// has, and returns the first defect it finds:
    ///
    /// - a held type names only types before it, an array's elements fit in
    ///   its stride, and a structure's fields lie in order inside it;
    /// - the slot objects are in the order of their slots, each in the
    ///   variable table, and no slot has two;
    /// - the run objects are in the order they lie, each inside the data
    ///   region, and no two overlap.
    pub fn validate(
        &self,
        num_variables: u16,
        data_region_bytes: u32,
    ) -> Result<(), ObjectTableDefect> {
        let sizes = self.sizes()?;
        let known = |held_type: u16| {
            sizes
                .get(usize::from(held_type))
                .copied()
                .ok_or(ObjectTableDefect::UnknownType { held_type })
        };

        let mut previous: Option<u16> = None;
        for slot in &self.slots {
            let var_index = slot.var_index;
            if previous.is_some_and(|previous| var_index.raw() <= previous) {
                return Err(ObjectTableDefect::SlotOrder { var_index });
            }
            if var_index.raw() >= num_variables {
                return Err(ObjectTableDefect::SlotOutOfRange { var_index });
            }
            known(slot.held_type)?;
            previous = Some(var_index.raw());
        }

        let mut end = 0u32;
        for run in &self.runs {
            let data_offset = run.data_offset;
            let size = known(run.held_type)?;
            if data_offset < end {
                return Err(ObjectTableDefect::RunOrder { data_offset });
            }
            end = data_offset
                .checked_add(size)
                .filter(|end| *end <= data_region_bytes)
                .ok_or(ObjectTableDefect::RunOutOfRange { data_offset })?;
        }
        Ok(())
    }

    /// The bytes a value of each held type takes, by index; the defect of
    /// the first held type that has none.
    fn sizes(&self) -> Result<Vec<u32>, ObjectTableDefect> {
        let mut sizes: Vec<u32> = Vec::with_capacity(self.held_types.len());
        for (index, held) in self.held_types.iter().enumerate() {
            let held_type = index as u16;
            let before = |named: u16| {
                sizes
                    .get(usize::from(named))
                    .copied()
                    .ok_or(ObjectTableDefect::TypeOrder { held_type })
            };
            let size = match held {
                HeldType::Scalar(_) | HeldType::Reference => SLOT_BYTES,
                HeldType::String {
                    char_width,
                    max_length,
                } => string_region_size(*max_length, *char_width),
                HeldType::Array {
                    element,
                    count,
                    stride,
                } => {
                    let element_size = before(*element)?;
                    if *count == 0 || *stride < element_size {
                        return Err(ObjectTableDefect::ArrayLayout { held_type });
                    }
                    count
                        .checked_mul(*stride)
                        .ok_or(ObjectTableDefect::ArrayLayout { held_type })?
                }
                HeldType::Structure { size, fields } => {
                    let mut end = 0u32;
                    for field in fields {
                        let field_size = before(field.held_type)?;
                        if field.offset < end {
                            return Err(ObjectTableDefect::StructureLayout { held_type });
                        }
                        end = field
                            .offset
                            .checked_add(field_size)
                            .filter(|end| end <= size)
                            .ok_or(ObjectTableDefect::StructureLayout { held_type })?;
                    }
                    *size
                }
            };
            sizes.push(size);
        }
        Ok(sizes)
    }
}

fn read_u16(r: &mut impl Read) -> Result<u16, ContainerError> {
    let mut buf = [0u8; 2];
    r.read_exact(&mut buf)?;
    Ok(u16::from_le_bytes(buf))
}

fn read_u32(r: &mut impl Read) -> Result<u32, ContainerError> {
    let mut buf = [0u8; 4];
    r.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}
