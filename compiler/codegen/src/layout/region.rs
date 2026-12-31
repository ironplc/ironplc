//! The data region the lowered declarations reserve
//! (`specs/design/lowered-program.md`, "`CompileContext`").
//!
//! A variable that does not fit in its slot takes a run of the data region,
//! in the order the layout visits the declarations: a string, a structure,
//! an array, or the run of a function block instance: its fields, then
//! what they hold, to any depth ([`super::instance_run`]).

use std::collections::HashMap;

use ironplc_container::CharWidth;
use ironplc_ir::lowered::Program;
use ironplc_ir::lowered::StandardFunctionBlock;
use ironplc_ir::lowered::{Encoding, PouId, StringShape, TypeId, TypeKind, TypeTable};

use super::instance_run::InstanceRun;
use super::members::field_slots;
use super::shape::ArrayShape;
use crate::compile::{string_region_size, StringVarInfo};
use crate::held_instances::HeldInstance;

/// The run of the data region a variable takes.
pub(super) struct Run {
    /// Where it starts.
    pub(super) start: u32,
    /// How many bytes it takes, with the runs of the strings, structures,
    /// arrays and instances the fields of a function block instance hold,
    /// which follow its own.
    pub(super) bytes: u32,
    /// The strings, structures, arrays and instances the fields of a
    /// function block instance hold, and theirs, in the order they are
    /// reserved.
    pub(super) held: Vec<HeldInstance>,
}

/// The runs of the data region reserved so far.
pub(super) struct Region<'a> {
    lowering: &'a Program,
    /// The reachable user function blocks, which an instance of one is laid
    /// out for.
    blocks: &'a [PouId],
    /// The standard function block each lowered POU without a body is.
    standard_blocks: &'a HashMap<PouId, StandardFunctionBlock>,
    /// Where the next run starts.
    next: u32,
}

impl<'a> Region<'a> {
    /// An empty data region, for the declarations of `lowering`, whose
    /// reachable user function blocks are `blocks`.
    pub(super) fn new(
        lowering: &'a Program,
        blocks: &'a [PouId],
        standard_blocks: &'a HashMap<PouId, StandardFunctionBlock>,
    ) -> Self {
        Self {
            lowering,
            blocks,
            standard_blocks,
            next: 0,
        }
    }

    /// Where the run reserved next would start: the size of the region so
    /// far.
    pub(super) fn end(&self) -> u32 {
        self.next
    }

    /// Reserves the run of a global's or the program's variable of the type
    /// `ty`, and returns it, when it has one; `None` when the region
    /// overflows.
    pub(super) fn variable(&mut self, ty: TypeId) -> Option<Option<Run>> {
        let types = self.types();
        let start = self.next;
        let mut held = Vec::new();
        let reserved = match types.kind(ty)? {
            TypeKind::String(shape) => {
                self.string(*shape)?;
                true
            }
            TypeKind::Structure { .. } => {
                self.structure(ty)?;
                true
            }
            TypeKind::Array { .. } => 'array: {
                let shape = ArrayShape::of(types, ty)?;
                let elements = shape.elements()?;
                if matches!(types.kind(shape.element)?, TypeKind::FunctionBlock { .. }) {
                    break 'array self.instances(shape.element, elements, &mut held)?;
                }
                self.reserve(value_bytes(types, ty)?)?;
                true
            }
            TypeKind::FunctionBlock { .. } => self.instance(ty, &mut held)?.is_some(),
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::Program { .. }
            | TypeKind::Reference { .. } => false,
        };
        Some(reserved.then(|| Run {
            start,
            bytes: self.next - start,
            held,
        }))
    }

    /// Reserves the run of a string of the shape `shape`, and returns where
    /// it is.
    pub(super) fn string(&mut self, shape: StringShape) -> Option<StringVarInfo> {
        let (max_length, char_width) = string_shape(shape)?;
        let data_offset = self.reserve(string_region_size(max_length, char_width))?;
        string_at(data_offset, shape)
    }

    /// Reserves the run of a structure of the type `ty`, and returns where
    /// it starts.
    pub(super) fn structure(&mut self, ty: TypeId) -> Option<u32> {
        let bytes = slots(self.types(), ty)?.checked_mul(8)?;
        self.reserve(bytes)
    }

    /// Reserves the run of an instance of the function block type `ty`: its
    /// fields, then what they hold ([`InstanceRun`]), which it records in
    /// `held`, with the header of each string, and returns where its fields
    /// start.
    /// A block that is neither reachable nor standard has no layout, and
    /// reserves nothing.
    fn instance(&mut self, ty: TypeId, held: &mut Vec<HeldInstance>) -> Option<Option<u32>> {
        let Some(run) = InstanceRun::of(self.lowering, self.blocks, self.standard_blocks, ty)?
        else {
            return Some(None);
        };
        let start = self.reserve(run.bytes())?;
        held.extend(run.held_from(start)?);
        Some(Some(start))
    }

    /// Reserves `elements` instances of the function block type `ty`, the
    /// elements of an array of instances, one after another at the stride
    /// of the block's run ([`InstanceRun::of_array`]), and records what the
    /// fields of each hold in `held`; `false` when the block has no layout,
    /// which reserves nothing.
    fn instances(
        &mut self,
        ty: TypeId,
        elements: u32,
        held: &mut Vec<HeldInstance>,
    ) -> Option<bool> {
        let Some(run) = InstanceRun::of_array(
            self.lowering,
            self.blocks,
            self.standard_blocks,
            ty,
            elements,
        )?
        else {
            return Some(false);
        };
        let start = self.reserve(run.bytes())?;
        held.extend(run.held_from(start)?);
        Some(true)
    }

    /// The stride of an array of instances of the function block type `ty`
    /// ([`InstanceRun::stride`]). `None` when the block has no layout.
    /// Nothing is reserved.
    pub(super) fn instance_stride(&self, ty: TypeId) -> Option<u32> {
        InstanceRun::of(self.lowering, self.blocks, self.standard_blocks, ty)??.stride()
    }

    /// Reserves `bytes` and returns where they start; `None` when the
    /// region overflows.
    fn reserve(&mut self, bytes: u32) -> Option<u32> {
        let start = self.next;
        self.next = self.next.checked_add(bytes)?;
        Some(start)
    }

    /// The declarations the region is reserved for.
    pub(super) fn lowering(&self) -> &'a Program {
        self.lowering
    }

    fn types(&self) -> &'a TypeTable {
        self.lowering.types()
    }
}

/// How many bytes the run of a string, a structure or an array of the type
/// `ty` takes, when its elements are not function block instances: a
/// string's header and characters, a slot for each scalar a structure
/// holds, and an array's elements back to back, a string at its own size
/// and a structure at its slots. `None` for any other type.
pub(super) fn value_bytes(types: &TypeTable, ty: TypeId) -> Option<u32> {
    match types.kind(ty)? {
        TypeKind::String(shape) => {
            let (max_length, char_width) = string_shape(*shape)?;
            Some(string_region_size(max_length, char_width))
        }
        TypeKind::Structure { .. } => slots(types, ty)?.checked_mul(8),
        TypeKind::Array { .. } => {
            let shape = ArrayShape::of(types, ty)?;
            let element_bytes = match types.kind(shape.element)? {
                TypeKind::Structure { .. } => slots(types, shape.element)?.checked_mul(8)?,
                TypeKind::String(shape) => {
                    let (max_length, char_width) = string_shape(*shape)?;
                    string_region_size(max_length, char_width)
                }
                TypeKind::Bool
                | TypeKind::Integer { .. }
                | TypeKind::BitString { .. }
                | TypeKind::Real { .. }
                | TypeKind::Temporal { .. }
                | TypeKind::Enumeration { .. }
                | TypeKind::Subrange { .. }
                | TypeKind::Array { .. }
                | TypeKind::FunctionBlock { .. }
                | TypeKind::Program { .. }
                | TypeKind::Reference { .. } => 8,
            };
            shape.elements()?.checked_mul(element_bytes)
        }
        TypeKind::Bool
        | TypeKind::Integer { .. }
        | TypeKind::BitString { .. }
        | TypeKind::Real { .. }
        | TypeKind::Temporal { .. }
        | TypeKind::Enumeration { .. }
        | TypeKind::Subrange { .. }
        | TypeKind::FunctionBlock { .. }
        | TypeKind::Program { .. }
        | TypeKind::Reference { .. } => None,
    }
}

/// Where a string of the shape `shape` whose run starts at `data_offset`
/// is.
pub(super) fn string_at(data_offset: u32, shape: StringShape) -> Option<StringVarInfo> {
    let (max_length, char_width) = string_shape(shape)?;
    Some(StringVarInfo {
        data_offset,
        max_length,
        char_width,
    })
}

/// The capacity and width of the strings of the shape `shape`.
pub(crate) fn string_shape(shape: StringShape) -> Option<(u16, CharWidth)> {
    let char_width = match shape.encoding {
        Encoding::Narrow => CharWidth::Narrow,
        Encoding::Wide => CharWidth::Wide,
    };
    Some((u16::try_from(shape.capacity).ok()?, char_width))
}

/// How many elements an array of the type `ty` has, across the dimensions
/// of the [shape](ArrayShape) it is laid out as.
pub(crate) fn elements(types: &TypeTable, ty: TypeId) -> Option<u32> {
    ArrayShape::of(types, ty)?.elements()
}

/// Appends to `out` each string a value of the type `ty` that starts at the
/// byte `base` of the data region holds, to any depth, in the order they lie:
/// where it starts, and its shape. A string holds itself, a structure the
/// strings its fields hold, and an array those its elements hold, which lie
/// back to back: a string at its own size, any other element one value of
/// its type apart, which [`slots`] gives.
pub(crate) fn held_strings(
    types: &TypeTable,
    ty: TypeId,
    base: u32,
    out: &mut Vec<(u32, StringShape)>,
) -> Option<()> {
    match types.kind(ty)? {
        TypeKind::String(shape) => out.push((base, *shape)),
        TypeKind::Structure { .. } => {
            for (slot, field) in field_slots(types, ty)? {
                held_strings(
                    types,
                    field.ty,
                    base.checked_add(slot.checked_mul(8)?)?,
                    out,
                )?;
            }
        }
        TypeKind::Array { .. } => {
            let shape = ArrayShape::of(types, ty)?;
            let mut element = Vec::new();
            held_strings(types, shape.element, 0, &mut element)?;
            if element.is_empty() {
                return Some(());
            }
            let stride = match types.kind(shape.element)? {
                TypeKind::String(string) => {
                    let (max_length, char_width) = string_shape(*string)?;
                    string_region_size(max_length, char_width)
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
                | TypeKind::Reference { .. } => slots(types, shape.element)?.checked_mul(8)?,
            };
            let mut start = base;
            for _ in 0..shape.elements()? {
                for (offset, string) in &element {
                    out.push((start.checked_add(*offset)?, *string));
                }
                start = start.checked_add(stride)?;
            }
        }
        TypeKind::Bool
        | TypeKind::Integer { .. }
        | TypeKind::BitString { .. }
        | TypeKind::Real { .. }
        | TypeKind::Temporal { .. }
        | TypeKind::Enumeration { .. }
        | TypeKind::Subrange { .. }
        | TypeKind::FunctionBlock { .. }
        | TypeKind::Program { .. }
        | TypeKind::Reference { .. } => {}
    }
    Some(())
}

/// The shape of `ty` when it is an array of function block instances.
pub(crate) fn instance_array_shape(types: &TypeTable, ty: TypeId) -> Option<ArrayShape> {
    let shape = ArrayShape::of(types, ty)?;
    matches!(types.kind(shape.element)?, TypeKind::FunctionBlock { .. }).then_some(shape)
}

/// Whether a field of a function block instance of the type `ty` has a run
/// of the data region of its own, reserved after the instance's fields,
/// whose offset its slot holds (ADR-0068): a string, or a structure or an
/// array that holds no string and no instance. A structure or array that
/// holds a string has no run yet; a field of any other type is held in its
/// slot.
pub(crate) fn has_field_run(types: &TypeTable, ty: TypeId) -> bool {
    match types.kind(ty) {
        Some(TypeKind::String(shape)) => string_shape(*shape).is_some(),
        Some(TypeKind::Structure { .. } | TypeKind::Array { .. }) => {
            let mut strings = Vec::new();
            slots(types, ty).is_some()
                && held_strings(types, ty, 0, &mut strings).is_some()
                && strings.is_empty()
        }
        Some(
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::FunctionBlock { .. }
            | TypeKind::Program { .. }
            | TypeKind::Reference { .. },
        )
        | None => false,
    }
}

/// How many 8-byte slots a value of the type `ty` takes in the data region,
/// as a structure's field or an array's element (`SemanticType::slot_count`):
/// one for a scalar or a reference, the sum of its fields' for a structure,
/// its elements' for an array, and enough for the header and the
/// characters of a string. A function block or a program has none.
pub(crate) fn slots(types: &TypeTable, ty: TypeId) -> Option<u32> {
    match types.kind(ty)? {
        TypeKind::Bool
        | TypeKind::Integer { .. }
        | TypeKind::BitString { .. }
        | TypeKind::Real { .. }
        | TypeKind::Temporal { .. }
        | TypeKind::Enumeration { .. }
        | TypeKind::Subrange { .. }
        | TypeKind::Reference { .. } => Some(1),
        TypeKind::Structure { fields } => fields.iter().try_fold(0_u32, |total, field| {
            total.checked_add(slots(types, field.ty)?)
        }),
        TypeKind::Array { .. } => {
            let shape = ArrayShape::of(types, ty)?;
            shape.elements()?.checked_mul(slots(types, shape.element)?)
        }
        TypeKind::String(shape) => {
            let (max_length, char_width) = string_shape(*shape)?;
            Some(string_region_size(max_length, char_width).div_ceil(8))
        }
        TypeKind::FunctionBlock { .. } | TypeKind::Program { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ironplc_container::CharWidth;
    use ironplc_ir::lowered::{PouId, TypeKind, TypeTable};
    use rstest::rstest;

    use super::{has_field_run, Region};
    use crate::compile::{string_region_size, StringVarInfo};
    use crate::held_instances::HeldInstance;
    use crate::layout::shape::tests::field_type;

    /// The user function blocks the instances of the type `ty`, and those its
    /// fields hold, are of.
    fn blocks_of(types: &TypeTable, ty: ironplc_ir::lowered::TypeId) -> Vec<PouId> {
        let Some(TypeKind::FunctionBlock { body, .. }) = types.kind(ty) else {
            return Vec::new();
        };
        let mut blocks = vec![*body];
        for field in types.fields(ty).unwrap_or_default() {
            blocks.extend(blocks_of(types, field.ty));
        }
        blocks
    }

    #[test]
    fn variable_when_instance_has_string_field_then_run_after_fields_with_header() {
        let (lowering, ty) = field_type(
            "FUNCTION_BLOCK B VAR_OUTPUT n : DINT; t : STRING[4]; END_VAR END_FUNCTION_BLOCK
             PROGRAM main VAR f : B; END_VAR END_PROGRAM",
            "f",
        );
        let blocks = blocks_of(lowering.types(), ty);
        let standard = HashMap::new();
        let mut region = Region::new(&lowering, &blocks, &standard);

        let run = region.variable(ty).unwrap().unwrap();

        let string = StringVarInfo {
            data_offset: 16,
            max_length: 4,
            char_width: CharWidth::Narrow,
        };
        assert_eq!(
            run.held,
            vec![HeldInstance::new(0, 1, 16).with_header(string)]
        );
        assert_eq!(run.bytes, 16 + string_region_size(4, CharWidth::Narrow));
    }

    #[test]
    fn variable_when_held_instance_has_wide_string_field_then_header_in_its_run() {
        let (lowering, ty) = field_type(
            "FUNCTION_BLOCK INNER VAR_OUTPUT w : WSTRING[3]; END_VAR END_FUNCTION_BLOCK
             FUNCTION_BLOCK OUTER VAR i : INNER; END_VAR END_FUNCTION_BLOCK
             PROGRAM main VAR f : OUTER; END_VAR END_PROGRAM",
            "f",
        );
        let blocks = blocks_of(lowering.types(), ty);
        let standard = HashMap::new();
        let mut region = Region::new(&lowering, &blocks, &standard);

        let run = region.variable(ty).unwrap().unwrap();

        let string = StringVarInfo {
            data_offset: 16,
            max_length: 3,
            char_width: CharWidth::Wide,
        };
        assert_eq!(
            run.held,
            vec![
                HeldInstance::new(0, 0, 8),
                HeldInstance::new(8, 0, 16).with_header(string)
            ]
        );
    }

    #[rstest]
    #[case::structure("p : P;", true)]
    #[case::array("a : ARRAY[1..2] OF DINT;", true)]
    #[case::array_of_structures("a : ARRAY[1..2] OF P;", true)]
    #[case::scalar("n : DINT;", false)]
    #[case::string("s : STRING[4];", true)]
    #[case::wide_string("w : WSTRING[4];", true)]
    #[case::structure_with_string("t : T;", false)]
    #[case::array_of_strings("a : ARRAY[1..2] OF STRING[4];", false)]
    #[case::instance("f : B;", false)]
    fn has_field_run_when_field_of_type_then_whether_it_has_a_run(
        #[case] declaration: &str,
        #[case] expected: bool,
    ) {
        let source = format!(
            "TYPE P : STRUCT a : DINT; END_STRUCT; END_TYPE
             TYPE T : STRUCT s : STRING[4]; END_STRUCT; END_TYPE
             FUNCTION_BLOCK B VAR_INPUT k : DINT; END_VAR END_FUNCTION_BLOCK
             PROGRAM main VAR {declaration} END_VAR END_PROGRAM"
        );
        let name = declaration.split(' ').next().unwrap();
        let (lowering, ty) = field_type(&source, name);

        assert_eq!(has_field_run(lowering.types(), ty), expected);
    }
}
