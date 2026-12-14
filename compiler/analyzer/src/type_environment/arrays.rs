//! The element types of array types.
//!
//! An array type's element type is recorded where the array type is
//! declared, or found from its representation for an elementary element
//! type. An array initializer lists the values of the innermost elements
//! flat, whatever the array's shape, or, for an array of arrays, an array
//! initializer for each element, which lists them so in turn. A rule that
//! checks the values walks to them with
//! [`TypeEnvironment::innermost_element_type`].

use ironplc_dsl::common::{ArrayElementType, ArraySubranges, SpecificationKind, TypeName};
use ironplc_dsl::type_id::TypeId;

use super::TypeEnvironment;
use crate::intermediates::{string, subrange};
use crate::semantic_type::SemanticType;

impl TypeEnvironment {
    /// Records that the array type `array` has the element type
    /// `elements` spells: the element's own type, a type of its own for a
    /// sized string, which records its capacity as a sized string
    /// variable's does (REQ-LOW-analyzer-053), an anonymous subrange type
    /// for a subrange spelled in place, or the reference type to the
    /// element for `ARRAY[..] OF REF_TO T`. Nothing is recorded when the
    /// element type is not known.
    pub(crate) fn record_array_element(&mut self, array: TypeId, elements: &ArraySubranges) {
        if let ArrayElementType::Subrange(spec) = &elements.type_name {
            // The grammar gives a reference element no subrange.
            let name = self
                .name_of(array)
                .cloned()
                .unwrap_or_else(|| TypeName::from(""));
            if let Ok(attributes) = subrange::from_inline(&name, spec, self) {
                let element = self.insert_anonymous(attributes);
                self.array_elements.insert(array, element);
            }
            return;
        }
        let Some(element) = elements
            .type_name
            .named_type()
            .and_then(|name| self.id_of(&name))
        else {
            return;
        };
        let element = if elements.ref_to.is_some() {
            match self.reference_to(element) {
                Some(reference) => reference,
                None => return,
            }
        } else {
            let sized = match &elements.type_name {
                ArrayElementType::String(spec) | ArrayElementType::WString(spec) => {
                    spec.length.as_ref().map(|_| string::from_spec(spec))
                }
                ArrayElementType::Named(_) | ArrayElementType::Subrange(_) => None,
            };
            match sized {
                Some(attributes) => self.insert_sized_string(element, attributes),
                None => element,
            }
        };
        self.array_elements.insert(array, element);
    }

    /// Records the element type of the array type named `array`, declared
    /// with `spec`. An array declared as an alias of another
    /// (`TYPE A : B; END_TYPE`) takes its element through
    /// [`Self::insert_alias`] instead.
    pub(crate) fn record_declared_array_element(
        &mut self,
        array: &TypeName,
        spec: &SpecificationKind<ArraySubranges>,
    ) {
        if let (Some(id), SpecificationKind::Inline(elements)) = (self.id_of(array), spec) {
            self.record_array_element(id, elements);
        }
    }

    /// The id of the element type of the array type `array`, or `None` when
    /// `array` is not an array type or its element type is not known.
    ///
    /// An element of elementary type is found from the array's
    /// representation; any other is the one recorded where the array type
    /// was declared.
    pub fn element_type(&self, array: TypeId) -> Option<TypeId> {
        if let Some(element) = self.array_elements.get(&array) {
            return Some(*element);
        }
        let SemanticType::Array { element_type, .. } = &self.get_by_id(array)?.representation
        else {
            return None;
        };
        self.id_of(&self.elementary_type_name_for(element_type)?)
    }

    /// The type of the values an array initializer lists for a place of the
    /// type `id`: `id` itself when it is not an array, else the type of its
    /// innermost elements, which an initializer lists flat whatever the
    /// array's shape, or in an array initializer for each element of an
    /// array of arrays. `None` when an element type is not known.
    ///
    /// The walk follows the array's representation, which is finite, and the
    /// id of each element type alongside it.
    pub fn innermost_element_type(&self, id: TypeId) -> Option<TypeId> {
        let mut id = id;
        let mut representation = &self.get_by_id(id)?.representation;
        while let SemanticType::Array { element_type, .. } = representation {
            id = self.element_type(id)?;
            representation = element_type;
        }
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use crate::test_helpers::parse_and_resolve_types_with_context;
    use ironplc_dsl::common::TypeName;

    const TYPES: &str = "
TYPE
    S : STRUCT a : INT; END_STRUCT;
    ROW : ARRAY[1..2] OF S;
    GRID : ARRAY[1..2] OF ROW;
    NUMBERS : ARRAY[1..2] OF INT;
END_TYPE";

    #[test]
    fn innermost_element_type_when_array_of_arrays_then_innermost_element() {
        let (_, context) = parse_and_resolve_types_with_context(TYPES);
        let types = context.types();
        let grid = types.id_of(&TypeName::from("GRID")).unwrap();

        assert_eq!(
            types.innermost_element_type(grid),
            types.id_of(&TypeName::from("S"))
        );
    }

    #[test]
    fn innermost_element_type_when_elementary_elements_then_elementary_type() {
        let (_, context) = parse_and_resolve_types_with_context(TYPES);
        let types = context.types();
        let numbers = types.id_of(&TypeName::from("NUMBERS")).unwrap();

        assert_eq!(
            types.innermost_element_type(numbers),
            types.id_of(&TypeName::from("INT"))
        );
    }

    #[test]
    fn innermost_element_type_when_not_array_then_same_type() {
        let (_, context) = parse_and_resolve_types_with_context(TYPES);
        let types = context.types();
        let structure = types.id_of(&TypeName::from("S")).unwrap();

        assert_eq!(types.innermost_element_type(structure), Some(structure));
    }
}
