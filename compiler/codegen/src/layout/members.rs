//! Where each field of a structure lies in the structure's run of the data
//! region (ADR-0026).
//!
//! Every part of the backend that addresses, initializes or describes a
//! field reads its slot here, so that each agrees on where the field is.

use ironplc_ir::lowered::{Field, TypeId, TypeKind, TypeTable};

use super::region::slots;

/// The fields of the structure of the type `ty`, in declaration order, each
/// with the slot it starts at from the start of the structure: one field
/// after another, each [`slots`] wide. `None` when `ty` is not a structure,
/// or a field's slot does not fit in a `u32`.
pub(crate) fn field_slots(types: &TypeTable, ty: TypeId) -> Option<Vec<(u32, &Field)>> {
    let TypeKind::Structure { fields } = types.kind(ty)? else {
        return None;
    };
    let mut next = 0_u32;
    fields
        .iter()
        .map(|field| {
            let at = next;
            next = next.checked_add(slots(types, field.ty)?)?;
            Some((at, field))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use ironplc_ir::lowered::TypeKind;

    use super::field_slots;
    use crate::layout::shape::tests::field_type;

    #[test]
    fn field_slots_when_scalar_fields_then_one_slot_apart() {
        let (lowering, ty) = field_type(
            "TYPE P : STRUCT a : BOOL; b : DINT; c : LREAL; END_STRUCT; END_TYPE
             PROGRAM main VAR p : P; END_VAR END_PROGRAM",
            "p",
        );

        let slots: Vec<u32> = field_slots(lowering.types(), ty)
            .unwrap()
            .into_iter()
            .map(|(slot, _)| slot)
            .collect();

        assert_eq!(slots, vec![0, 1, 2]);
    }

    #[test]
    fn field_slots_when_aggregate_field_then_next_field_after_its_slots() {
        let (lowering, ty) = field_type(
            "TYPE Inner : STRUCT x : INT; y : INT; END_STRUCT;
                  P : STRUCT a : Inner; b : ARRAY[1..3] OF DINT; c : DINT; END_STRUCT; END_TYPE
             PROGRAM main VAR p : P; END_VAR END_PROGRAM",
            "p",
        );

        let fields = field_slots(lowering.types(), ty).unwrap();

        let named: Vec<(u32, String)> = fields
            .into_iter()
            .map(|(slot, field)| (slot, field.name.to_string()))
            .collect();
        assert_eq!(
            named,
            vec![(0, "a".into()), (2, "b".into()), (5, "c".into())]
        );
    }

    #[test]
    fn field_slots_when_not_structure_then_none() {
        let (lowering, ty) = field_type("PROGRAM main VAR n : DINT; END_VAR END_PROGRAM", "n");

        assert!(!matches!(
            lowering.types().kind(ty),
            Some(TypeKind::Structure { .. })
        ));
        assert!(field_slots(lowering.types(), ty).is_none());
    }
}
