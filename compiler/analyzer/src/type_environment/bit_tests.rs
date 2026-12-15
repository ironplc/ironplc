//! Tests of how the type environment registers the CODESYS/TwinCAT `BIT`
//! type (`allow_bit_type`).

use ironplc_dsl::common::{ElementaryTypeName, TypeName};

use super::TypeEnvironmentBuilder;
use crate::semantic_type::SemanticType;
use crate::type_id;
use spec_test_macro::spec_test;

#[spec_test(REQ_BIT_analyzer_001)]
#[test]
fn build_when_bit_type_enabled_then_bit_is_own_type_stored_as_bool() {
    let env = TypeEnvironmentBuilder::new()
        .with_elementary_types()
        .with_bit_type(true)
        .build()
        .unwrap();

    let bit = env.id_of(&TypeName::from("BIT")).unwrap();

    assert_eq!(bit, type_id::elementary(&ElementaryTypeName::BIT));
    assert_ne!(Some(bit), env.id_of(&TypeName::from("BOOL")));
    assert_eq!(
        env.get_by_id(bit).unwrap().representation,
        SemanticType::Bool
    );
    assert_eq!(
        env.resolve_elementary_type_name(&TypeName::from("BIT")),
        Some(TypeName::from("bit"))
    );
}

#[test]
fn build_when_bit_type_disabled_then_bit_is_not_a_type() {
    let env = TypeEnvironmentBuilder::new()
        .with_elementary_types()
        .with_bit_type(false)
        .build()
        .unwrap();

    assert_eq!(env.id_of(&TypeName::from("BIT")), None);
}
