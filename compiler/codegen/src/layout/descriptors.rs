//! The array descriptors the lowered declarations add to the container
//! (`specs/design/lowered-program.md`, "`CompileContext`").
//!
//! The container keeps each shape of array once, and numbers the shapes in
//! the order the layout first adds them: an array's own, then, for an array
//! of arrays, one that sizes each inner array, which a copy into or out of
//! one is sized by; a structure's, as a flat array of slots, then one for
//! each field that is an array of strings, then, for each array of
//! structures it holds, one for each string field of the elements and one for
//! each string the elements hold, to any depth, strided by the element, then
//! one that sizes each structure or array it holds, as a field or as an
//! element of an array of structures, which a copy into or out of it is sized
//! by; an array of structures', as a flat array of slots, then the strided
//! ones of its elements' strings the same way, then one that sizes each
//! structure or array it holds the same way; the ones a reference reaches
//! its target through (`compile_reference.rs`); and the one-element array of
//! strings each string field of a function block is reached as
//! (`held_instances.rs`).

use std::collections::HashMap;

use ironplc_container::{ArrayDescriptor, CharWidth, FieldType, VarIndex};
use ironplc_ir::lowered::{FieldIdx, StringShape, TypeId, TypeKind, TypeTable};
use ironplc_ir::SourceSpan;

use super::members::field_slots;
use super::region::{elements, held_strings, slots, string_shape};
use super::shape::ArrayShape;
use crate::compile::{OpWidth, Signedness, VarTypeInfo};
use crate::compile_array::{compute_dimensions, var_type_info_to_type_byte, ArrayVarInfo};
use crate::compile_reference::StringRefInfo;
use crate::held_instances::StringField;

/// A reference's 64-bit slot, and an element of an array of references.
const REFERENCE_TYPE: VarTypeInfo = VarTypeInfo {
    op_width: OpWidth::W64,
    signedness: Signedness::Unsigned,
    storage_bits: 64,
};

/// What a variable is reached through, of the descriptors it adds.
#[derive(Default)]
pub(super) struct Reached {
    /// How it is reached as an array, when it is one or refers to one.
    pub(super) array: Option<ArrayVarInfo>,
    /// The flat array of slots it is, when it is a structure or an array of
    /// structures.
    pub(super) slots: Option<Slots>,
    /// The strings it refers to, when it is a reference to a string or to
    /// an array of strings.
    pub(super) string_ref: Option<StringRefInfo>,
    /// The descriptor that sizes the whole of what it refers to, when it is
    /// a reference to an array or a structure.
    pub(super) region_ref: Option<u16>,
}

/// A structure, or an array of structures, reached as a flat array of
/// slots.
pub(super) struct Slots {
    /// The descriptor of the flat array.
    pub(super) desc_index: u16,
    /// Each field of a structure that is an array of strings: its
    /// descriptor, how many strings it holds, and how many code units each
    /// holds.
    pub(super) string_arrays: Vec<(FieldIdx, (u16, u32, u16))>,
    /// The strings of the elements of the arrays of structures it holds,
    /// or is.
    pub(super) element_strings: ElementStrings,
    /// The type of each structure or array a structure or an array of
    /// structures holds, to any depth: a structure or array field, or an
    /// element of an array of structures; and the descriptor that sizes a
    /// whole value of it.
    pub(super) regions: Vec<(TypeId, u16)>,
}

/// The strings the elements of the arrays of structures a value holds, or
/// is, hold, each reached through a descriptor strided by the element.
#[derive(Default)]
pub(super) struct ElementStrings {
    /// Each STRING field of the elements, which an access reaches: the slot
    /// of the field in the first element, from the start of the flat array,
    /// and its strided descriptor.
    pub(super) fields: Vec<(u32, u16)>,
    /// Each string the elements hold, to any depth, whose header the setup
    /// writes: the byte it starts at in the first element, from the start
    /// of the flat array, and its strided descriptor.
    pub(super) headers: Vec<(u32, u16)>,
}

/// The array descriptors added so far, by index.
pub(super) struct Descriptors<'a> {
    types: &'a TypeTable,
    added: Vec<ArrayDescriptor>,
}

impl<'a> Descriptors<'a> {
    /// No descriptors yet, for the types `types`.
    pub(super) fn new(types: &'a TypeTable) -> Self {
        Self {
            types,
            added: Vec::new(),
        }
    }

    /// The descriptors added, by index.
    pub(super) fn into_added(self) -> Vec<ArrayDescriptor> {
        self.added
    }

    /// Adds the descriptors of a global's or the program's variable of the
    /// type `ty`, whose slot is `var_index` and whose run of the data region
    /// starts at `data_offset`, and returns what it is reached through.
    pub(super) fn variable(
        &mut self,
        ty: TypeId,
        var_index: VarIndex,
        data_offset: Option<u32>,
    ) -> Option<Reached> {
        let types = self.types;
        match types.kind(ty)? {
            TypeKind::Structure { .. } => {
                return Some(Reached {
                    slots: Some(self.structure(ty)?),
                    ..Reached::default()
                })
            }
            TypeKind::Array { .. } => {
                let element = ArrayShape::of(types, ty)?.element;
                // An array of instances is reached as its elements are
                // ([`Self::instance_array`]), never as an array of values.
                if matches!(types.kind(element)?, TypeKind::FunctionBlock { .. }) {
                    return Some(Reached::default());
                }
                if matches!(types.kind(element)?, TypeKind::Structure { .. }) {
                    let total = elements(types, ty)?.checked_mul(slots(types, element)?)?;
                    let desc_index = self.add(slot_array(total));
                    let mut element_strings = ElementStrings::default();
                    self.element_strings(ty, 0, &mut element_strings)?;
                    let mut regions = Vec::new();
                    self.regions(ty, &mut regions)?;
                    return Some(Reached {
                        slots: Some(Slots {
                            desc_index,
                            string_arrays: Vec::new(),
                            element_strings,
                            regions,
                        }),
                        ..Reached::default()
                    });
                }
                return Some(Reached {
                    array: Some(self.array(ty, var_index, data_offset)?),
                    ..Reached::default()
                });
            }
            TypeKind::Reference { target, .. } => return self.reference(*target, var_index),
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::String(_)
            | TypeKind::FunctionBlock { .. }
            | TypeKind::Program { .. } => {}
        }
        Some(Reached::default())
    }

    /// Adds the descriptors of a structure of the type `ty`, and returns
    /// what it is reached through.
    pub(super) fn structure(&mut self, ty: TypeId) -> Option<Slots> {
        let types = self.types;
        let desc_index = self.add(slot_array(slots(types, ty)?));
        let fields = types.fields(ty)?;
        let mut string_arrays = Vec::new();
        for (position, field) in fields.iter().enumerate() {
            let Some(array) = ArrayShape::of(types, field.ty) else {
                continue;
            };
            if let TypeKind::String(shape) = types.kind(array.element)? {
                let (max_length, char_width) = string_shape(*shape)?;
                let total = elements(types, field.ty)?;
                let desc = self.add(string_array(char_width, total, max_length));
                let idx = types.field_idx(ty, position)?;
                string_arrays.push((idx, (desc, total, max_length)));
            }
        }
        let mut element_strings = ElementStrings::default();
        self.held_element_strings(ty, 0, &mut element_strings)?;
        let mut regions = Vec::new();
        self.regions(ty, &mut regions)?;
        Some(Slots {
            desc_index,
            string_arrays,
            element_strings,
            regions,
        })
    }

    /// Adds the descriptor that sizes a whole value of each structure or
    /// array that a value of the type `ty` holds, to any depth: each
    /// structure or array field of a structure, each element of an array of
    /// structures, and each inner array of an array of arrays; and records
    /// each in `out` by its type. A value is sized
    /// as a variable of its type is: a structure, or an array of structures,
    /// as a flat array of slots, an array of strings by its strings, and any
    /// other array by its one-slot elements, which a flat array of slots
    /// sizes the same.
    fn regions(&mut self, ty: TypeId, out: &mut Vec<(TypeId, u16)>) -> Option<()> {
        let types = self.types;
        let held: Vec<TypeId> = match types.kind(ty)? {
            TypeKind::Structure { fields } => fields.iter().map(|field| field.ty).collect(),
            TypeKind::Array { element, .. } => {
                match types.kind(*element)? {
                    // An element of an array of structures, and an inner
                    // array of an array of arrays.
                    TypeKind::Structure { .. } | TypeKind::Array { .. } => vec![*element],
                    // An element of any other array is no region of its own.
                    TypeKind::Bool
                    | TypeKind::Integer { .. }
                    | TypeKind::BitString { .. }
                    | TypeKind::Real { .. }
                    | TypeKind::Temporal { .. }
                    | TypeKind::Enumeration { .. }
                    | TypeKind::Subrange { .. }
                    | TypeKind::String(_)
                    | TypeKind::FunctionBlock { .. }
                    | TypeKind::Program { .. }
                    | TypeKind::Reference { .. } => Vec::new(),
                }
            }
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::String(_)
            | TypeKind::FunctionBlock { .. }
            | TypeKind::Program { .. }
            | TypeKind::Reference { .. } => Vec::new(),
        };
        for held in held {
            let size = slots(types, held)?;
            let descriptor = match types.kind(held)? {
                TypeKind::Structure { .. } => slot_array(size),
                TypeKind::Array { .. } => match types.kind(ArrayShape::of(types, held)?.element)? {
                    TypeKind::String(shape) => {
                        let (max_length, char_width) = string_shape(*shape)?;
                        string_array(char_width, elements(types, held)?, max_length)
                    }
                    TypeKind::Bool
                    | TypeKind::Integer { .. }
                    | TypeKind::BitString { .. }
                    | TypeKind::Real { .. }
                    | TypeKind::Temporal { .. }
                    | TypeKind::Enumeration { .. }
                    | TypeKind::Subrange { .. }
                    | TypeKind::Array { .. }
                    | TypeKind::Structure { .. }
                    | TypeKind::FunctionBlock { .. }
                    | TypeKind::Program { .. }
                    | TypeKind::Reference { .. } => slot_array(size),
                },
                TypeKind::Bool
                | TypeKind::Integer { .. }
                | TypeKind::BitString { .. }
                | TypeKind::Real { .. }
                | TypeKind::Temporal { .. }
                | TypeKind::Enumeration { .. }
                | TypeKind::Subrange { .. }
                | TypeKind::String(_)
                | TypeKind::FunctionBlock { .. }
                | TypeKind::Program { .. }
                | TypeKind::Reference { .. } => continue,
            };
            out.push((held, self.add(descriptor)));
            self.regions(held, out)?;
        }
        Some(())
    }

    /// Adds the descriptors a reference to a `target` reaches it through,
    /// for the reference whose slot is `var_index`, and returns what the
    /// reference is reached through.
    pub(super) fn reference(&mut self, target: TypeId, var_index: VarIndex) -> Option<Reached> {
        let types = self.types;
        match types.kind(target)? {
            TypeKind::Array { .. } => {
                let shape = ArrayShape::of(types, target)?;
                let element = shape.element;
                let total = shape.elements()?;
                let (dimensions, _) = compute_dimensions(&shape.dimensions, &no_span()).ok()?;
                let element_type = if matches!(types.kind(element)?, TypeKind::Reference { .. }) {
                    REFERENCE_TYPE
                } else {
                    // An element that is not operated on as a value is a
                    // 32-bit unsigned element.
                    crate::body::slot_type(types, element).unwrap_or(VarTypeInfo {
                        op_width: OpWidth::W32,
                        signedness: Signedness::Unsigned,
                        storage_bits: 32,
                    })
                };
                let desc_index = self.add(ArrayDescriptor::new(
                    var_type_info_to_type_byte(&element_type),
                    total,
                    0,
                ));
                // An array of strings, not of references to them, is sized
                // by its string descriptor.
                let string_ref = if let TypeKind::String(shape) = types.kind(element)? {
                    Some(self.string_ref(*shape, total)?)
                } else {
                    None
                };
                // The whole array is sized as a variable of its type is. An
                // array of structures is a flat array of the slots its
                // structures take, never `desc_index`, which counts one
                // slot for each structure; one whose size is not known has
                // no descriptor. Any other array is its one-slot elements.
                let region_ref = if let Some(string) = &string_ref {
                    Some(string.desc_index)
                } else if matches!(types.kind(element)?, TypeKind::Structure { .. }) {
                    slots(types, target).map(|total| self.add(slot_array(total)))
                } else {
                    Some(desc_index)
                };
                let array = ArrayVarInfo {
                    var_index,
                    desc_index,
                    data_offset: None,
                    element_var_type_info: element_type,
                    total_elements: total,
                    dimensions,
                    is_string_element: false,
                    string_max_len: 0,
                    string_char_width: CharWidth::Narrow,
                    is_ref: true,
                    element,
                    scratch_var_index: None,
                    regions: HashMap::new(),
                };
                Some(Reached {
                    array: Some(array),
                    string_ref,
                    region_ref,
                    ..Reached::default()
                })
            }
            TypeKind::Structure { .. } => Some(Reached {
                // A structure whose size is not known has no descriptor.
                region_ref: slots(types, target).map(|total| self.add(slot_array(total))),
                ..Reached::default()
            }),
            TypeKind::String(shape) => Some(Reached {
                string_ref: Some(self.string_ref(*shape, 1)?),
                ..Reached::default()
            }),
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::FunctionBlock { .. }
            | TypeKind::Program { .. }
            | TypeKind::Reference { .. } => Some(Reached::default()),
        }
    }

    /// Adds the descriptor of the one-element array of strings that a string
    /// field of the shape `shape` of a function block is reached as, and
    /// returns how the field is reached.
    pub(super) fn string_field(&mut self, shape: StringShape) -> Option<StringField> {
        let (max_length, char_width) = string_shape(shape)?;
        Some(StringField {
            desc_index: self.add(string_array(char_width, 1, max_length)),
            max_length,
            char_width,
        })
    }

    /// Adds the descriptor of the `total` strings of the shape `shape` a
    /// reference refers to, and returns how it reaches them.
    fn string_ref(&mut self, shape: StringShape, total: u32) -> Option<StringRefInfo> {
        let (max_length, char_width) = string_shape(shape)?;
        Some(StringRefInfo {
            desc_index: self.add(string_array(char_width, total, max_length)),
            char_width,
        })
    }

    /// Adds the descriptor of an array of the type `ty`, whose elements are
    /// not structures, and returns how the array whose slot is `var_index`
    /// and whose run starts at `data_offset`, if at one offset, is reached.
    fn array(
        &mut self,
        ty: TypeId,
        var_index: VarIndex,
        data_offset: Option<u32>,
    ) -> Option<ArrayVarInfo> {
        let types = self.types;
        let ArrayShape {
            element,
            dimensions,
        } = ArrayShape::of(types, ty)?;
        let (dimensions, total) = compute_dimensions(&dimensions, &no_span()).ok()?;
        let string = if let TypeKind::String(shape) = types.kind(element)? {
            Some(string_shape(*shape)?)
        } else {
            None
        };
        let (element_type, descriptor) = if let Some((max_length, char_width)) = string {
            (
                // String elements are operated through the string
                // instructions, which take no type.
                VarTypeInfo {
                    op_width: OpWidth::W32,
                    signedness: Signedness::Unsigned,
                    storage_bits: 0,
                },
                string_array(char_width, total, max_length),
            )
        } else {
            let element_type = if matches!(types.kind(element)?, TypeKind::Reference { .. }) {
                REFERENCE_TYPE
            } else {
                crate::body::slot_type(types, element)?
            };
            let byte = var_type_info_to_type_byte(&element_type);
            (element_type, ArrayDescriptor::new(byte, total, 0))
        };
        let desc_index = self.add(descriptor);
        let (string_max_len, string_char_width) = string.unwrap_or((0, CharWidth::Narrow));
        let mut regions = Vec::new();
        self.regions(ty, &mut regions)?;
        Some(ArrayVarInfo {
            var_index,
            desc_index,
            data_offset,
            element_var_type_info: element_type,
            total_elements: total,
            dimensions,
            is_string_element: string.is_some(),
            string_max_len,
            string_char_width,
            is_ref: false,
            element,
            // The layout gives an array of arrays its scratch slot.
            scratch_var_index: None,
            regions: regions.into_iter().collect(),
        })
    }

    /// Adds the strided descriptors of the strings of the elements of each
    /// array of structures that the fields of the structure of the type
    /// `ty`, from the slot `base`, hold, to any depth of structures, as
    /// [`Self::element_strings`] does one array's, and records each in `out`.
    fn held_element_strings(
        &mut self,
        ty: TypeId,
        base: u32,
        out: &mut ElementStrings,
    ) -> Option<()> {
        let types = self.types;
        for (offset, field) in field_slots(types, ty)? {
            let slot = base.checked_add(offset)?;
            match types.kind(field.ty)? {
                TypeKind::Structure { .. } => self.held_element_strings(field.ty, slot, out)?,
                TypeKind::Array { .. } => self.element_strings(field.ty, slot, out)?,
                TypeKind::Bool
                | TypeKind::Integer { .. }
                | TypeKind::BitString { .. }
                | TypeKind::Real { .. }
                | TypeKind::Temporal { .. }
                | TypeKind::Enumeration { .. }
                | TypeKind::Subrange { .. }
                | TypeKind::String(_)
                | TypeKind::FunctionBlock { .. }
                | TypeKind::Program { .. }
                | TypeKind::Reference { .. } => {}
            }
        }
        Some(())
    }

    /// Adds a strided descriptor for each string the elements of the array
    /// of the type `ty`, from the slot `base`, hold, when its elements are
    /// structures, and records each in `out`: each string an element holds,
    /// to any depth, in [`ElementStrings::headers`], and of those, each
    /// STRING field of the element in [`ElementStrings::fields`]. Every
    /// element's copy of a string is one element further on, so one
    /// descriptor reaches them all (ADR-0054), and strings of the same shape
    /// share one.
    fn element_strings(&mut self, ty: TypeId, base: u32, out: &mut ElementStrings) -> Option<()> {
        let types = self.types;
        let shape = ArrayShape::of(types, ty)?;
        if !matches!(types.kind(shape.element)?, TypeKind::Structure { .. }) {
            return Some(());
        }
        let stride = slots(types, shape.element)?.checked_mul(8)?;
        let total = shape.elements()?;
        for (offset, field) in field_slots(types, shape.element)? {
            if let TypeKind::String(string) = types.kind(field.ty)? {
                out.fields.push((
                    base.checked_add(offset)?,
                    self.element_string(*string, total, stride)?,
                ));
            }
        }
        let mut held = Vec::new();
        held_strings(types, shape.element, base.checked_mul(8)?, &mut held)?;
        for (byte, string) in held {
            out.headers
                .push((byte, self.element_string(string, total, stride)?));
        }
        Some(())
    }

    /// Adds the descriptor of the `total` copies of a string of the shape
    /// `shape`, `stride` bytes apart, and returns its index.
    fn element_string(&mut self, shape: StringShape, total: u32, stride: u32) -> Option<u16> {
        let (max_length, char_width) = string_shape(shape)?;
        Some(self.add(ArrayDescriptor {
            element_stride: stride,
            ..string_array(char_width, total, max_length)
        }))
    }

    /// Adds `descriptor`, unless one equal to it was added before, and
    /// returns its index (`ContainerBuilder::add_array_descriptor`).
    /// Adds the descriptor that checks a subscript of an array of `elements`
    /// function block instances: a slot for each element, which its run
    /// holds (`Region::instances`).
    pub(super) fn instance_array(&mut self, elements: u32) -> u16 {
        self.add(slot_array(elements))
    }

    fn add(&mut self, descriptor: ArrayDescriptor) -> u16 {
        if let Some(index) = self.added.iter().position(|added| *added == descriptor) {
            return index as u16;
        }
        self.added.push(descriptor);
        (self.added.len() - 1) as u16
    }
}

/// The descriptor of a structure, or an array of structures, as a flat
/// array of `total` slots.
fn slot_array(total: u32) -> ArrayDescriptor {
    ArrayDescriptor::new(FieldType::Slot as u8, total, 0)
}

/// The descriptor of `total` strings of `max_length` code units
/// `char_width` wide each, back to back.
fn string_array(char_width: CharWidth, total: u32, max_length: u16) -> ArrayDescriptor {
    ArrayDescriptor::new(FieldType::string(char_width) as u8, total, max_length)
}

/// The span a limit of an array would be reported at: none, since an
/// array over a limit fails the limits check before the layout is built
/// ([`super::limits`]).
fn no_span() -> SourceSpan {
    SourceSpan::default()
}
