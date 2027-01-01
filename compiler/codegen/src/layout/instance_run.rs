//! The run of the data region an instance of a function block takes: how
//! large it is, and where in it each field and what each field holds is.
//!
//! An instance is one run: an 8-byte slot for each field, in the order of
//! the block's copy slots, then what its fields hold, each in a run of its
//! own ([`crate::held_instances`]):
//!
//! 1. the string, structure or array of each field that has a run
//!    ([`has_field_run`]), in field order;
//! 2. the instance each field of a function block type holds, in field
//!    order, each followed by what its own fields hold, to any depth;
//! 3. the array of instances each field holds, in field order, its elements
//!    one after another at a fixed stride, each followed by what its own
//!    fields hold.
//!
//! The slot of a field that holds one of these holds its offset. A standard
//! block's run is the fields of the VM's block, which hold nothing.
//!
//! Everything in the backend that needs the size of a block's run, the
//! stride of an array of instances, or the offset of a field or of what it
//! holds, asks [`InstanceRun`] and the functions here, so that the numbers
//! are decided in one place.

use std::collections::HashMap;

use ironplc_container::SLOT_BYTES;
use ironplc_ir::lowered::{PouId, Program, StandardFunctionBlock, TypeId, TypeKind};

use super::pous::copy_slots;
use super::region::{has_field_run, instance_array_shape, string_at, value_bytes};
use crate::compile::FbFieldIndex;
use crate::compile_call::standard_fb_layout;
use crate::held_instances::{DataOffset, HeldInstance};

/// The run of an instance of a function block, or of the elements of an
/// array of instances, from the offset 0: where it is placed is added to
/// each offset ([`InstanceRun::held_from`]).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct InstanceRun {
    /// How many bytes the run takes: the fields, then what they hold.
    bytes: u32,
    /// What the fields hold, and what the fields of the instances among
    /// those hold, in the order they lie in the run.
    held: Vec<HeldInstance>,
}

impl InstanceRun {
    /// The run of an instance of the function block type `ty` of
    /// `lowering`, whose reachable user function blocks are `blocks` and
    /// whose standard ones `standard_blocks` holds. `None` within when `ty`
    /// is no function block type, or its block is neither reachable nor
    /// standard, which has no layout; `None` when a size overflows.
    pub(super) fn of(
        lowering: &Program,
        blocks: &[PouId],
        standard_blocks: &HashMap<PouId, StandardFunctionBlock>,
        ty: TypeId,
    ) -> Option<Option<Self>> {
        let types = lowering.types();
        let TypeKind::FunctionBlock { body, .. } = types.kind(ty)? else {
            return Some(None);
        };
        if !blocks.contains(body) {
            let Some(block) = standard_blocks.get(body) else {
                return Some(None);
            };
            let (_, fields, _) = standard_fb_layout(*block);
            return Some(Some(Self {
                bytes: fields_bytes(fields)?,
                held: Vec::new(),
            }));
        }
        let fields: Vec<_> = copy_slots(lowering, *body)?
            .into_iter()
            .map(|(_, field)| field)
            .collect();
        let mut run = Self {
            bytes: fields_bytes(fields.len())?,
            held: Vec::new(),
        };
        for (index, field) in fields.iter().enumerate() {
            if !has_field_run(types, field.ty) {
                continue;
            }
            let index = FbFieldIndex::try_from(index).ok()?;
            let mut held = HeldInstance::new(0, index, run.bytes);
            // A string's header is written where its run starts.
            if let TypeKind::String(shape) = types.kind(field.ty)? {
                held = held.with_header(string_at(run.bytes, *shape)?);
            }
            run.held.push(held);
            run.bytes = run.bytes.checked_add(value_bytes(types, field.ty)?)?;
        }
        let holders: Vec<(FbFieldIndex, TypeId)> = fields
            .iter()
            .enumerate()
            .filter(|(_, field)| {
                matches!(types.kind(field.ty), Some(TypeKind::FunctionBlock { .. }))
            })
            .map(|(index, field)| Some((FbFieldIndex::try_from(index).ok()?, field.ty)))
            .collect::<Option<_>>()?;
        for (index, field) in holders {
            if let Some(held) = Self::of(lowering, blocks, standard_blocks, field)? {
                // An instance precedes those its own fields hold.
                run.append(index, &held)?;
            }
        }
        for (index, field) in fields.iter().enumerate() {
            let Some(shape) = instance_array_shape(types, field.ty) else {
                continue;
            };
            let index = FbFieldIndex::try_from(index).ok()?;
            let elements = shape.elements()?;
            if let Some(held) =
                Self::of_array(lowering, blocks, standard_blocks, shape.element, elements)?
            {
                // The array, its elements one after another as an array
                // variable's are (REQ-LOW-codegen-232), precedes what its
                // elements hold.
                run.append(index, &held)?;
            }
        }
        Some(Some(run))
    }

    /// The run of the `elements` elements of an array of instances of the
    /// function block type `ty`, one after another at the stride of the
    /// block's run ([`Self::stride`]), with what the fields of each hold.
    /// `None` within when the block has no layout.
    pub(super) fn of_array(
        lowering: &Program,
        blocks: &[PouId],
        standard_blocks: &HashMap<PouId, StandardFunctionBlock>,
        ty: TypeId,
        elements: u32,
    ) -> Option<Option<Self>> {
        let mut run = Self {
            bytes: 0,
            held: Vec::new(),
        };
        if elements == 0 {
            return Some(Some(run));
        }
        let Some(element) = Self::of(lowering, blocks, standard_blocks, ty)? else {
            return Some(None);
        };
        let stride = element.stride()?;
        for _ in 0..elements {
            run.held.extend(element.held_from(run.bytes)?);
            run.bytes = run.bytes.checked_add(stride)?;
        }
        Some(Some(run))
    }

    /// How many bytes the run takes: the fields, then what they hold.
    pub(super) fn bytes(&self) -> u32 {
        self.bytes
    }

    /// The stride of an array of instances whose elements take this run:
    /// its bytes, as a whole number of slots and at least one. The array's
    /// run then holds a slot for each element, which the check of a
    /// subscript against the array loads (REQ-LOW-codegen-099).
    pub(super) fn stride(&self) -> Option<u32> {
        self.bytes
            .max(SLOT_BYTES)
            .checked_next_multiple_of(SLOT_BYTES)
    }

    /// What the fields hold, and what the fields of the instances among
    /// those hold, in the order they lie, when the run starts at `start`.
    pub(super) fn held_from(&self, start: DataOffset) -> Option<Vec<HeldInstance>> {
        self.held.iter().map(|held| held.shifted(start)).collect()
    }

    /// Puts `held`, the run of what the field `index` holds, after the run
    /// so far: the field holds its offset, and what its own fields hold
    /// follows.
    fn append(&mut self, index: FbFieldIndex, held: &Self) -> Option<()> {
        self.held.push(HeldInstance::new(0, index, self.bytes));
        self.held.extend(held.held_from(self.bytes)?);
        self.bytes = self.bytes.checked_add(held.bytes)?;
        Some(())
    }
}

/// How many bytes `fields` fields take, a slot each.
fn fields_bytes(fields: usize) -> Option<u32> {
    u32::try_from(fields).ok()?.checked_mul(SLOT_BYTES)
}

/// The data offset of the slot of the field `index` of the instance whose
/// run starts at `instance`.
pub(crate) fn field_offset(instance: DataOffset, index: FbFieldIndex) -> Option<DataOffset> {
    instance.checked_add(u32::from(index).checked_mul(SLOT_BYTES)?)
}

/// The data offset of the element at `position`, counted from 0, of an
/// array of instances whose first element starts at `first` and whose
/// elements are `stride` bytes apart.
pub(crate) fn element_offset(first: DataOffset, stride: u32, position: u32) -> Option<DataOffset> {
    first.checked_add(position.checked_mul(stride)?)
}

/// How many slots a run of `bytes` bytes takes, one after another.
pub(crate) fn run_slots(bytes: u32) -> u32 {
    bytes / SLOT_BYTES
}

/// How many slots the run of an array of `elements` instances `stride`
/// bytes apart takes.
pub(crate) fn array_slots(stride: u32, elements: u32) -> Option<u32> {
    elements.checked_mul(stride).map(run_slots)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ironplc_container::CharWidth;
    use ironplc_ir::lowered::{PouId, Program, StandardFunctionBlock, TypeId, TypeKind};

    use super::{array_slots, element_offset, field_offset, run_slots, InstanceRun};
    use crate::compile::{string_region_size, StringVarInfo};
    use crate::held_instances::HeldInstance;
    use crate::layout::shape::tests::field_type;
    use crate::layout::ArrayShape;

    /// Every function block of `lowering` with a body, as the reachable
    /// user blocks, and each of its standard blocks.
    fn blocks_of(lowering: &Program) -> (Vec<PouId>, HashMap<PouId, StandardFunctionBlock>) {
        let standard = crate::compile_call::standard_blocks(lowering);
        let user = lowering
            .types()
            .iter()
            .filter_map(|(_, entry)| {
                let TypeKind::FunctionBlock { body, .. } = &entry.kind else {
                    return None;
                };
                (!standard.contains_key(body)).then_some(*body)
            })
            .collect();
        (user, standard)
    }

    /// The run of an instance of the type `ty` of `lowering`.
    fn run_of(lowering: &Program, ty: TypeId) -> InstanceRun {
        let (user, standard) = blocks_of(lowering);
        InstanceRun::of(lowering, &user, &standard, ty)
            .unwrap()
            .unwrap()
    }

    #[test]
    fn of_when_fields_are_elementary_then_slot_for_each_and_holds_nothing() {
        let (lowering, ty) = field_type(
            "FUNCTION_BLOCK B VAR_INPUT a : DINT; END_VAR VAR b : BOOL; c : LREAL; END_VAR
             END_FUNCTION_BLOCK
             PROGRAM main VAR f : B; END_VAR END_PROGRAM",
            "f",
        );

        let run = run_of(&lowering, ty);

        assert_eq!(run.bytes(), 24);
        assert_eq!(run.held_from(0), Some(Vec::new()));
    }

    #[test]
    fn of_when_field_holds_structure_and_string_then_runs_after_fields_in_field_order() {
        let (lowering, ty) = field_type(
            "TYPE P : STRUCT x : DINT; y : DINT; END_STRUCT; END_TYPE
             FUNCTION_BLOCK B VAR t : STRING[4]; n : DINT; p : P; END_VAR END_FUNCTION_BLOCK
             PROGRAM main VAR f : B; END_VAR END_PROGRAM",
            "f",
        );

        let run = run_of(&lowering, ty);

        let string = StringVarInfo {
            data_offset: 24,
            max_length: 4,
            char_width: CharWidth::Narrow,
        };
        let string_bytes = string_region_size(4, CharWidth::Narrow);
        assert_eq!(
            run.held_from(0).unwrap(),
            vec![
                HeldInstance::new(0, 0, 24).with_header(string),
                HeldInstance::new(0, 2, 24 + string_bytes),
            ]
        );
        assert_eq!(run.bytes(), 24 + string_bytes + 16);
    }

    #[test]
    fn of_when_field_holds_instance_then_its_run_after_field_runs_then_what_it_holds() {
        let (lowering, ty) = field_type(
            "FUNCTION_BLOCK INNER VAR a : ARRAY[0..1] OF DINT; k : DINT; END_VAR
             END_FUNCTION_BLOCK
             FUNCTION_BLOCK OUTER VAR i : INNER; a : ARRAY[0..2] OF DINT; END_VAR
             END_FUNCTION_BLOCK
             PROGRAM main VAR f : OUTER; END_VAR END_PROGRAM",
            "f",
        );

        let run = run_of(&lowering, ty);

        // OUTER's two fields, its array, then INNER's two fields and array.
        assert_eq!(
            run.held_from(0).unwrap(),
            vec![
                HeldInstance::new(0, 1, 16),
                HeldInstance::new(0, 0, 40),
                HeldInstance::new(40, 0, 56),
            ]
        );
        assert_eq!(run.bytes(), 72);
    }

    #[test]
    fn of_when_field_holds_array_of_instances_then_elements_at_stride_each_with_what_it_holds() {
        let (lowering, ty) = field_type(
            "FUNCTION_BLOCK INNER VAR a : ARRAY[0..1] OF DINT; END_VAR END_FUNCTION_BLOCK
             FUNCTION_BLOCK OUTER VAR n : DINT; arr : ARRAY[1..2] OF INNER; END_VAR
             END_FUNCTION_BLOCK
             PROGRAM main VAR f : OUTER; END_VAR END_PROGRAM",
            "f",
        );

        let run = run_of(&lowering, ty);

        assert_eq!(
            run.held_from(0).unwrap(),
            vec![
                HeldInstance::new(0, 1, 16),
                HeldInstance::new(16, 0, 24),
                HeldInstance::new(40, 0, 48),
            ]
        );
        assert_eq!(run.bytes(), 64);
    }

    #[test]
    fn of_when_standard_block_then_slot_for_each_field_of_the_vm_block() {
        let (lowering, ty) = field_type("PROGRAM main VAR t : TON; END_VAR END_PROGRAM", "t");
        let (user, standard) = blocks_of(&lowering);
        let TypeKind::FunctionBlock { body, .. } = lowering.types().kind(ty).unwrap() else {
            panic!("not a function block");
        };
        let (_, fields, _) = crate::compile_call::standard_fb_layout(standard[body]);

        let run = InstanceRun::of(&lowering, &user, &standard, ty)
            .unwrap()
            .unwrap();

        assert_eq!(run.bytes(), u32::try_from(fields).unwrap() * 8);
        assert_eq!(run.held_from(0), Some(Vec::new()));
    }

    #[test]
    fn of_when_block_is_not_reachable_then_no_layout() {
        let (lowering, ty) = field_type(
            "FUNCTION_BLOCK B VAR n : DINT; END_VAR END_FUNCTION_BLOCK
             PROGRAM main VAR f : B; END_VAR END_PROGRAM",
            "f",
        );

        let run = InstanceRun::of(&lowering, &[], &HashMap::new(), ty);

        assert_eq!(run, Some(None));
    }

    #[test]
    fn of_when_not_a_function_block_then_no_layout() {
        let (lowering, ty) = field_type("PROGRAM main VAR x : DINT; END_VAR END_PROGRAM", "x");

        let run = InstanceRun::of(&lowering, &[], &HashMap::new(), ty);

        assert_eq!(run, Some(None));
    }

    #[test]
    fn of_array_when_elements_then_each_at_stride_with_what_it_holds() {
        let (lowering, ty) = field_type(
            "FUNCTION_BLOCK B VAR n : DINT; t : STRING[3]; END_VAR END_FUNCTION_BLOCK
             PROGRAM main VAR arr : ARRAY[1..3] OF B; END_VAR END_PROGRAM",
            "arr",
        );
        let (user, standard) = blocks_of(&lowering);
        let shape = ArrayShape::of(lowering.types(), ty).unwrap();
        let stride = run_of(&lowering, shape.element).stride().unwrap();

        let run = InstanceRun::of_array(&lowering, &user, &standard, shape.element, 3)
            .unwrap()
            .unwrap();

        // The string's run is not a whole number of slots; the stride is.
        assert_eq!(stride % 8, 0);
        assert!(stride > run_of(&lowering, shape.element).bytes());
        assert_eq!(run.bytes(), 3 * stride);
        let holders: Vec<_> = (0..3)
            .map(|element| {
                let start = element * stride;
                let string = StringVarInfo {
                    data_offset: start + 16,
                    max_length: 3,
                    char_width: CharWidth::Narrow,
                };
                HeldInstance::new(start, 1, start + 16).with_header(string)
            })
            .collect();
        assert_eq!(run.held_from(0).unwrap(), holders);
    }

    #[test]
    fn of_array_when_no_elements_then_empty_run() {
        let (lowering, ty) = field_type(
            "FUNCTION_BLOCK B VAR n : DINT; END_VAR END_FUNCTION_BLOCK
             PROGRAM main VAR f : B; END_VAR END_PROGRAM",
            "f",
        );
        let (user, standard) = blocks_of(&lowering);

        let run = InstanceRun::of_array(&lowering, &user, &standard, ty, 0)
            .unwrap()
            .unwrap();

        assert_eq!(run.bytes(), 0);
    }

    #[test]
    fn stride_when_block_has_no_fields_then_one_slot() {
        let (lowering, ty) = field_type(
            "FUNCTION_BLOCK B END_FUNCTION_BLOCK
             PROGRAM main VAR f : B; END_VAR END_PROGRAM",
            "f",
        );

        let run = run_of(&lowering, ty);

        assert_eq!(run.bytes(), 0);
        assert_eq!(run.stride(), Some(8));
    }

    #[test]
    fn held_from_when_run_starts_later_then_every_offset_moves_with_it() {
        let (lowering, ty) = field_type(
            "FUNCTION_BLOCK INNER VAR w : WSTRING[3]; END_VAR END_FUNCTION_BLOCK
             FUNCTION_BLOCK OUTER VAR i : INNER; END_VAR END_FUNCTION_BLOCK
             PROGRAM main VAR f : OUTER; END_VAR END_PROGRAM",
            "f",
        );

        let held = run_of(&lowering, ty).held_from(100).unwrap();

        let string = StringVarInfo {
            data_offset: 116,
            max_length: 3,
            char_width: CharWidth::Wide,
        };
        assert_eq!(
            held,
            vec![
                HeldInstance::new(100, 0, 108),
                HeldInstance::new(108, 0, 116).with_header(string)
            ]
        );
    }

    #[test]
    fn held_from_when_offset_overflows_then_none() {
        let (lowering, ty) = field_type(
            "FUNCTION_BLOCK B VAR a : ARRAY[0..1] OF DINT; END_VAR END_FUNCTION_BLOCK
             PROGRAM main VAR f : B; END_VAR END_PROGRAM",
            "f",
        );

        assert_eq!(run_of(&lowering, ty).held_from(u32::MAX), None);
    }

    #[test]
    fn field_offset_when_index_then_that_many_slots_after_the_instance() {
        assert_eq!(field_offset(64, 3), Some(88));
        assert_eq!(field_offset(u32::MAX - 7, 1), None);
    }

    #[test]
    fn element_offset_when_position_then_that_many_strides_after_the_first() {
        assert_eq!(element_offset(64, 24, 2), Some(112));
        assert_eq!(element_offset(64, u32::MAX, 2), None);
    }

    #[test]
    fn run_slots_when_bytes_then_whole_slots() {
        assert_eq!(run_slots(40), 5);
        assert_eq!(run_slots(21), 2);
    }

    #[test]
    fn array_slots_when_elements_then_slots_of_every_stride() {
        assert_eq!(array_slots(24, 3), Some(9));
        assert_eq!(array_slots(u32::MAX, 2), None);
    }
}
