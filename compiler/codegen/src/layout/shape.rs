//! The shape this backend lays an array out as: the type of its elements and
//! the bounds of each of its dimensions, outermost first (ADR-0023).
//!
//! An array of arrays is laid out as one array: `ARRAY[1..3] OF ARRAY[1..4]
//! OF INT` as `ARRAY[1..3, 1..4] OF INT`, its dimensions the outer array's
//! followed by the inner array's, and its element the inner array's
//! element, to any depth. An element of the inner array is then the element
//! the subscripts of every `Index`, outermost first, select together, and a
//! whole inner array the run of elements the outer subscripts select.
//!
//! Every part of the layout that sizes, describes or addresses an array
//! reads its shape here rather than from its type, so that each agrees on
//! where an element is.

use ironplc_ir::lowered::{TypeId, TypeKind, TypeTable};

/// The shape an array is laid out as.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ArrayShape {
    /// The type of each element.
    pub(crate) element: TypeId,
    /// The bounds of each dimension, `(lower, upper)`, outermost first.
    pub(crate) dimensions: Vec<(i32, i32)>,
}

impl ArrayShape {
    /// The shape of an array of the type `ty`: its element type and its
    /// dimensions, and those of each array it is an array of. `None` when
    /// `ty` is not an array.
    pub(crate) fn of(types: &TypeTable, ty: TypeId) -> Option<Self> {
        let TypeKind::Array {
            element,
            dimensions,
        } = types.kind(ty)?
        else {
            return None;
        };
        let mut shape = Self {
            element: *element,
            dimensions: dimensions.clone(),
        };
        while let Some(TypeKind::Array {
            element,
            dimensions,
        }) = types.kind(shape.element)
        {
            shape.element = *element;
            shape.dimensions.extend_from_slice(dimensions);
        }
        Some(shape)
    }

    /// How many elements the array has, across its dimensions; `None` when
    /// the count overflows.
    pub(crate) fn elements(&self) -> Option<u32> {
        self.dimensions
            .iter()
            .try_fold(1_u32, |total, (lower, upper)| {
                let size = (i64::from(*upper) - i64::from(*lower) + 1).max(0);
                total.checked_mul(u32::try_from(size).ok()?)
            })
    }
}

#[cfg(test)]
pub(super) mod tests {
    use ironplc_ir::lowered::{Program, TypeId, TypeKind};

    use super::ArrayShape;

    /// The lowered program of `source`, and the type of the field `name` of
    /// its program.
    pub(in crate::layout) fn field_type(source: &str, name: &str) -> (Program, TypeId) {
        let options = ironplc_parser::options::CompilerOptions::default();
        let library =
            ironplc_parser::parse_program(source, &ironplc_ir::FileId::default(), &options)
                .unwrap();
        let (library, context) = ironplc_analyzer::stages::analyze(&[&library], &options).unwrap();
        let completed = ironplc_analyzer::xform_resolve_initial_values::apply(library, &context);
        let analysis = ironplc_analyzer::CleanAnalysis::new(&completed, &context).unwrap();
        let lowering = ironplc_lowering::lower(&analysis).unwrap();
        let ty = lowering
            .types()
            .iter()
            .find_map(|(_, entry)| {
                let TypeKind::Program { fields, .. } = &entry.kind else {
                    return None;
                };
                fields
                    .iter()
                    .find(|field| field.name.to_string() == name)
                    .map(|field| field.ty)
            })
            .unwrap();
        (lowering, ty)
    }

    #[test]
    fn of_when_not_array_then_none() {
        let (lowering, ty) = field_type("PROGRAM main VAR x : DINT; END_VAR END_PROGRAM", "x");

        assert_eq!(ArrayShape::of(lowering.types(), ty), None);
    }

    #[test]
    fn of_when_two_dimensions_then_element_and_bounds_of_each() {
        let (lowering, ty) = field_type(
            "PROGRAM main VAR grid : ARRAY[1..2, 0..2] OF DINT; END_VAR END_PROGRAM",
            "grid",
        );

        let shape = ArrayShape::of(lowering.types(), ty).unwrap();

        assert!(matches!(
            lowering.types().kind(shape.element),
            Some(TypeKind::Integer { .. })
        ));
        assert_eq!(shape.dimensions, vec![(1, 2), (0, 2)]);
        assert_eq!(shape.elements(), Some(6));
    }

    #[test]
    fn of_when_array_of_arrays_then_dimensions_of_each_and_innermost_element() {
        let (lowering, ty) = field_type(
            "TYPE Row : ARRAY[1..3] OF DINT; Plane : ARRAY[0..1, 1..2] OF Row; END_TYPE
             PROGRAM main VAR cube : ARRAY[1..4] OF Plane; END_VAR END_PROGRAM",
            "cube",
        );

        let shape = ArrayShape::of(lowering.types(), ty).unwrap();

        assert!(matches!(
            lowering.types().kind(shape.element),
            Some(TypeKind::Integer { .. })
        ));
        assert_eq!(shape.dimensions, vec![(1, 4), (0, 1), (1, 2), (1, 3)]);
        assert_eq!(shape.elements(), Some(48));
    }
}
