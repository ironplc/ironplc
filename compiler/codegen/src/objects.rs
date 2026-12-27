//! The object table codegen writes: each variable a reference can name.
//!
//! The VM checks every access through a reference against the variable the
//! reference names (`specs/design/pointer-memory-model.md`, "The check"),
//! and the object table is its record of those variables. A variable is
//! listed where codegen makes a reference to it, so the table holds the
//! variables whose address the program takes and those codegen refers to by
//! a reference of its own, and no others.
//!
//! A variable in a slot of its own is listed as a slot. So is a string, an
//! array or a structure that a reference names by the slot that holds its
//! offset. A run of the data region is listed when a reference names a
//! byte of it: the header of a string variable, and an element or a field
//! of an array or a structure.
//!
//! How a value is held follows the layout (`layout/region.rs`): one 8-byte
//! slot for a scalar or a reference, a string at its own size, an array's
//! elements one after another, and a structure's fields each from the slot
//! it starts at.

use std::collections::{BTreeMap, HashMap};

use ironplc_container::{
    string_region_size, HeldField, HeldType, ObjectTable, RunObject, ScalarForm, SlotObject,
    ValueForm, VarIndex, SLOT_BYTES,
};
use ironplc_ir::lowered::{TypeId, TypeKind, TypeTable};

use crate::body::slot_type;
use crate::compile::{Signedness, VarTypeInfo};
use crate::layout::{field_slots, slots, string_shape, ArrayShape};

/// How a value of the type `ty` is held when it is one value in a slot: a
/// scalar of the form its slot type gives, or a reference. `None` for a
/// string, an array, a structure, a function block and a program.
pub(crate) fn value_form(types: &TypeTable, ty: TypeId) -> Option<ValueForm> {
    match types.kind(ty)? {
        TypeKind::Reference { .. } => Some(ValueForm::Reference),
        TypeKind::Bool
        | TypeKind::Integer { .. }
        | TypeKind::BitString { .. }
        | TypeKind::Real { .. }
        | TypeKind::Temporal { .. }
        | TypeKind::Enumeration { .. }
        | TypeKind::Subrange { .. } => scalar_form(slot_type(types, ty)?).map(ValueForm::Scalar),
        TypeKind::String(_)
        | TypeKind::Array { .. }
        | TypeKind::Structure { .. }
        | TypeKind::FunctionBlock { .. }
        | TypeKind::Program { .. } => None,
    }
}

/// The form a scalar a slot holds as `held` has: a value narrower than 32
/// bits is extended by its own sign, so its sign is part of its form, and a
/// wider one is held one way.
pub(crate) fn scalar_form(held: VarTypeInfo) -> Option<ScalarForm> {
    match (held.storage_bits, held.signedness) {
        (1, _) => Some(ScalarForm::Bool),
        (8, Signedness::Signed) => Some(ScalarForm::S8),
        (8, Signedness::Unsigned) => Some(ScalarForm::U8),
        (16, Signedness::Signed) => Some(ScalarForm::S16),
        (16, Signedness::Unsigned) => Some(ScalarForm::U16),
        (32, _) => Some(ScalarForm::B32),
        (64, _) => Some(ScalarForm::B64),
        _ => None,
    }
}

/// The variables a reference can name, as codegen lists them while it
/// compiles the bodies that make the references.
#[derive(Debug, Default)]
pub(crate) struct Objects {
    held_types: Vec<HeldType>,
    /// The index of each held type, so that a type is listed once.
    indexes: HashMap<HeldType, u16>,
    /// The held type of each slot listed, by the slot's index.
    slots: BTreeMap<u16, u16>,
    /// The held type of each run listed, by the byte it starts at.
    runs: BTreeMap<u32, u16>,
}

impl Objects {
    /// Lists the slot `var_index`, whose variable is of the type `ty`.
    /// `None` when the table has no way to say how a value of that type is
    /// held, or no room for it.
    pub(crate) fn list_slot(
        &mut self,
        types: &TypeTable,
        var_index: VarIndex,
        ty: TypeId,
    ) -> Option<()> {
        let held_type = self.held_type(types, ty)?;
        self.slots.insert(var_index.raw(), held_type);
        Some(())
    }

    /// Lists the run of the data region that starts at the byte
    /// `data_offset` and holds a value of the type `ty`. `None` as for
    /// [`Self::list_slot`].
    pub(crate) fn list_run(
        &mut self,
        types: &TypeTable,
        data_offset: u32,
        ty: TypeId,
    ) -> Option<()> {
        let held_type = self.held_type(types, ty)?;
        // Of two runs that start at one byte, the longer describes both.
        let longer = self
            .runs
            .get(&data_offset)
            .is_none_or(|listed| self.size_of(*listed) <= self.size_of(held_type));
        if longer {
            self.runs.insert(data_offset, held_type);
        }
        Some(())
    }

    /// The bytes a value of the held type `held_type` takes.
    fn size_of(&self, held_type: u16) -> u32 {
        match self.held_types.get(usize::from(held_type)) {
            Some(HeldType::Scalar(_) | HeldType::Reference) => SLOT_BYTES,
            Some(HeldType::String {
                char_width,
                max_length,
            }) => string_region_size(*max_length, *char_width),
            Some(HeldType::Array { count, stride, .. }) => count.saturating_mul(*stride),
            Some(HeldType::Structure { size, .. }) => *size,
            None => 0,
        }
    }

    /// The index of the held type of a value of the type `ty`, which is
    /// added with those it names when the table does not have it yet.
    fn held_type(&mut self, types: &TypeTable, ty: TypeId) -> Option<u16> {
        let held = match types.kind(ty)? {
            TypeKind::String(shape) => {
                let (max_length, char_width) = string_shape(*shape)?;
                HeldType::String {
                    char_width,
                    max_length,
                }
            }
            TypeKind::Array { .. } => {
                let shape = ArrayShape::of(types, ty)?;
                let element = self.held_type(types, shape.element)?;
                // A string element takes its own size, and any other a
                // whole number of slots (`layout/region.rs`).
                let stride = match types.kind(shape.element)? {
                    TypeKind::String(string) => {
                        let (max_length, char_width) = string_shape(*string)?;
                        string_region_size(max_length, char_width)
                    }
                    _ => slots(types, shape.element)?.checked_mul(SLOT_BYTES)?,
                };
                HeldType::Array {
                    element,
                    count: shape.elements()?,
                    stride,
                }
            }
            TypeKind::Structure { .. } => {
                let fields = field_slots(types, ty)?
                    .into_iter()
                    .map(|(slot, field)| {
                        Some(HeldField {
                            offset: slot.checked_mul(SLOT_BYTES)?,
                            held_type: self.held_type(types, field.ty)?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                HeldType::Structure {
                    size: slots(types, ty)?.checked_mul(SLOT_BYTES)?,
                    fields,
                }
            }
            TypeKind::Bool
            | TypeKind::Integer { .. }
            | TypeKind::BitString { .. }
            | TypeKind::Real { .. }
            | TypeKind::Temporal { .. }
            | TypeKind::Enumeration { .. }
            | TypeKind::Subrange { .. }
            | TypeKind::Reference { .. } => match value_form(types, ty)? {
                ValueForm::Scalar(form) => HeldType::Scalar(form),
                ValueForm::Reference => HeldType::Reference,
            },
            TypeKind::FunctionBlock { .. } | TypeKind::Program { .. } => return None,
        };
        if let Some(index) = self.indexes.get(&held) {
            return Some(*index);
        }
        let index = u16::try_from(self.held_types.len()).ok()?;
        self.held_types.push(held.clone());
        self.indexes.insert(held, index);
        Some(index)
    }

    /// The table of the variables listed: the slots in the order of their
    /// indexes, and the runs in the order they lie. A run that lies inside
    /// another is described by the one that holds it, and is left out, so
    /// that no two runs of the table overlap.
    pub(crate) fn into_table(self) -> ObjectTable {
        let slots = self
            .slots
            .iter()
            .map(|(var_index, held_type)| SlotObject {
                var_index: VarIndex::new(*var_index),
                held_type: *held_type,
            })
            .collect();
        let mut runs: Vec<RunObject> = Vec::with_capacity(self.runs.len());
        let mut end = 0u32;
        for (&data_offset, &held_type) in &self.runs {
            let run_end = data_offset.saturating_add(self.size_of(held_type));
            if !runs.is_empty() && run_end <= end {
                continue;
            }
            end = run_end;
            runs.push(RunObject {
                data_offset,
                held_type,
            });
        }
        ObjectTable {
            held_types: self.held_types,
            slots,
            runs,
        }
    }
}

#[cfg(test)]
mod tests {
    use ironplc_container::{
        string_region_size, CharWidth, HeldField, HeldType, ObjectTable, RunObject, ScalarForm,
        SlotObject, ValueForm, VarIndex,
    };
    use rstest::rstest;

    use super::{scalar_form, value_form, Objects};
    use crate::compile::{OpWidth, Signedness, VarTypeInfo};
    use crate::layout::field_type;

    /// The types the tests name.
    const TYPES: &str = "TYPE
           Level : (LOW, HIGH);
           Small : INT (0..10);
           Pair : STRUCT a : DINT; name : STRING[5]; b : ARRAY[1..2] OF INT; END_STRUCT;
         END_TYPE
         FUNCTION_BLOCK FB VAR n : INT; END_VAR END_FUNCTION_BLOCK";

    /// The lowered program that declares `x` as `ty`, and the type of `x`.
    fn variable(ty: &str) -> (ironplc_ir::lowered::Program, ironplc_ir::lowered::TypeId) {
        field_type(
            &format!("{TYPES} PROGRAM main VAR x : {ty}; END_VAR END_PROGRAM"),
            "x",
        )
    }

    #[rstest]
    #[case::bool("BOOL", ScalarForm::Bool)]
    #[case::sint("SINT", ScalarForm::S8)]
    #[case::usint("USINT", ScalarForm::U8)]
    #[case::int("INT", ScalarForm::S16)]
    #[case::word("WORD", ScalarForm::U16)]
    #[case::dint("DINT", ScalarForm::B32)]
    #[case::real("REAL", ScalarForm::B32)]
    #[case::lword("LWORD", ScalarForm::B64)]
    #[case::lreal("LREAL", ScalarForm::B64)]
    #[case::subrange("Small", ScalarForm::S16)]
    fn value_form_when_scalar_then_form_of_its_slot(#[case] ty: &str, #[case] form: ScalarForm) {
        let (lowering, ty) = variable(ty);

        assert_eq!(
            value_form(lowering.types(), ty),
            Some(ValueForm::Scalar(form))
        );
    }

    #[test]
    fn value_form_when_enumeration_then_a_scalar() {
        let (lowering, ty) = variable("Level");

        assert!(matches!(
            value_form(lowering.types(), ty),
            Some(ValueForm::Scalar(_))
        ));
    }

    #[rstest]
    #[case::string("STRING[5]")]
    #[case::array("ARRAY[1..2] OF INT")]
    #[case::structure("Pair")]
    #[case::instance("FB")]
    fn value_form_when_not_one_value_in_a_slot_then_none(#[case] ty: &str) {
        let (lowering, ty) = variable(ty);

        assert_eq!(value_form(lowering.types(), ty), None);
    }

    #[test]
    fn scalar_form_when_width_is_no_slot_width_then_none() {
        let held = VarTypeInfo {
            op_width: OpWidth::W32,
            signedness: Signedness::Signed,
            storage_bits: 12,
        };

        assert_eq!(scalar_form(held), None);
    }

    #[test]
    fn list_slot_when_listed_out_of_order_then_table_in_order_with_one_held_type() {
        let (lowering, ty) = variable("INT");
        let mut objects = Objects::default();

        objects.list_slot(lowering.types(), VarIndex::new(7), ty);
        objects.list_slot(lowering.types(), VarIndex::new(3), ty);

        let int = HeldType::Scalar(ScalarForm::S16);
        assert_eq!(
            objects.into_table(),
            ObjectTable {
                held_types: vec![int],
                slots: vec![
                    SlotObject {
                        var_index: VarIndex::new(3),
                        held_type: 0,
                    },
                    SlotObject {
                        var_index: VarIndex::new(7),
                        held_type: 0,
                    },
                ],
                runs: vec![],
            }
        );
    }

    #[test]
    fn list_slot_when_function_block_then_not_listed() {
        let (lowering, ty) = variable("FB");
        let mut objects = Objects::default();

        let listed = objects.list_slot(lowering.types(), VarIndex::new(0), ty);

        assert_eq!(listed, None);
        assert_eq!(objects.into_table(), ObjectTable::default());
    }

    #[test]
    fn list_run_when_array_of_strings_then_stride_is_size_of_a_string() {
        let (lowering, ty) = variable("ARRAY[1..3] OF STRING[5]");
        let mut objects = Objects::default();

        objects.list_run(lowering.types(), 16, ty);

        let table = objects.into_table();
        assert_eq!(
            table.held_types,
            vec![
                HeldType::String {
                    char_width: CharWidth::Narrow,
                    max_length: 5,
                },
                HeldType::Array {
                    element: 0,
                    count: 3,
                    stride: string_region_size(5, CharWidth::Narrow),
                },
            ]
        );
        assert_eq!(
            table.runs,
            vec![RunObject {
                data_offset: 16,
                held_type: 1,
            }]
        );
    }

    /// A field starts at the slot the layout gives it: a string takes
    /// whole slots, so the field after `STRING[5]`, of 11 bytes, starts
    /// two slots on.
    #[test]
    fn list_run_when_structure_then_fields_at_their_slots() {
        let (lowering, ty) = variable("Pair");
        let mut objects = Objects::default();

        objects.list_run(lowering.types(), 0, ty);

        let table = objects.into_table();
        let index = |held: &HeldType| {
            table
                .held_types
                .iter()
                .position(|listed| listed == held)
                .unwrap() as u16
        };
        let int = index(&HeldType::Scalar(ScalarForm::S16));
        let structure = table.held_types.last().unwrap();
        assert_eq!(
            structure,
            &HeldType::Structure {
                size: 40,
                fields: vec![
                    HeldField {
                        offset: 0,
                        held_type: index(&HeldType::Scalar(ScalarForm::B32)),
                    },
                    HeldField {
                        offset: 8,
                        held_type: index(&HeldType::String {
                            char_width: CharWidth::Narrow,
                            max_length: 5,
                        }),
                    },
                    HeldField {
                        offset: 24,
                        held_type: index(&HeldType::Array {
                            element: int,
                            count: 2,
                            stride: 8,
                        }),
                    },
                ],
            }
        );
        assert_eq!(table.validate(0, 40), Ok(()));
    }

    /// A run inside another is described by the one that holds it, and of
    /// two runs that start at one byte the longer describes both, in
    /// whichever order they are listed.
    #[rstest]
    #[case::whole_first(true)]
    #[case::whole_last(false)]
    fn into_table_when_runs_overlap_then_only_the_one_that_holds_the_others(
        #[case] whole_first: bool,
    ) {
        let (lowering, whole) = variable("ARRAY[1..4] OF INT");
        let (other, part) = variable("ARRAY[1..2] OF INT");
        let mut objects = Objects::default();

        if whole_first {
            objects.list_run(lowering.types(), 8, whole);
        }
        objects.list_run(other.types(), 8, part);
        objects.list_run(other.types(), 24, part);
        if !whole_first {
            objects.list_run(lowering.types(), 8, whole);
        }
        objects.list_run(other.types(), 40, part);

        let table = objects.into_table();
        let held = |run: &RunObject| table.held_types[usize::from(run.held_type)].clone();
        let counts: Vec<(u32, HeldType)> = table
            .runs
            .iter()
            .map(|run| (run.data_offset, held(run)))
            .collect();
        let int = table
            .held_types
            .iter()
            .position(|listed| listed == &HeldType::Scalar(ScalarForm::S16))
            .unwrap() as u16;
        let array = |count| HeldType::Array {
            element: int,
            count,
            stride: 8,
        };
        assert_eq!(counts, vec![(8, array(4)), (40, array(2))]);
        assert_eq!(table.validate(0, 56), Ok(()));
    }
}
