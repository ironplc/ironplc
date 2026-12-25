use ironplc_dsl::common::TypeName;
use ironplc_dsl::core::Id;
use ironplc_problems::Problem;

use super::*;
use crate::function_environment::{FunctionEnvironment, FunctionEnvironmentBuilder};
use crate::semantic_type::ParameterType;
use crate::standard_function_block::{CounterWidth, StandardFunctionBlock};
use crate::type_environment::{TypeEnvironment, TypeEnvironmentBuilder};

/// Environments with the elementary types and no standard names, as a base
/// set that keeps none gives.
fn empty_environments() -> (TypeEnvironment, FunctionEnvironment) {
    let types = TypeEnvironmentBuilder::new()
        .with_elementary_types()
        .build()
        .unwrap();
    (types, FunctionEnvironmentBuilder::new().build())
}

fn tc2_standard() -> LibraryDefinition {
    LibraryDefinition::bundled("Tc2_Standard").unwrap().unwrap()
}

/// A definition of one entry, `entry`, written as its file writes it.
fn definition_of(entry: &str) -> String {
    format!("name = \"Test\"\nvendor = \"Test\"\nreferences = [\"https://example.com\"]\n{entry}")
}

/// The error declaring the definition of one entry, `entry`, fails with.
fn declare_error(entry: &str) -> String {
    let definition = LibraryDefinition::from_toml(&definition_of(entry), "Test").unwrap();
    let (mut types, mut functions) = empty_environments();
    let err = declare(&definition, &mut types, &mut functions).unwrap_err();
    assert_eq!(err.code, "P9998");
    err.primary.message
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_009)]
fn bundled_when_each_name_then_loads_with_references() {
    for name in BUNDLED {
        let definition = LibraryDefinition::bundled(name).unwrap().unwrap();

        assert_eq!(definition.name, *name);
        assert!(!definition.references.is_empty());
    }
}

#[test]
fn bundled_when_case_differs_then_none() {
    assert!(LibraryDefinition::bundled("tc2_standard").is_none());
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_008)]
fn declare_when_each_bundled_definition_then_every_entry_fits_its_operation() {
    for name in BUNDLED {
        let definition = LibraryDefinition::bundled(name).unwrap().unwrap();
        let (mut types, mut functions) = empty_environments();

        let duplicates = declare(&definition, &mut types, &mut functions).unwrap();

        assert!(duplicates.is_empty());
    }
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_012)]
fn declare_when_tc2_standard_then_len_takes_str_of_255_characters() {
    let (mut types, mut functions) = empty_environments();
    declare(&tc2_standard(), &mut types, &mut functions).unwrap();

    let len = functions.get(&Id::from("LEN")).unwrap();

    assert_eq!(len.parameters.len(), 1);
    assert_eq!(len.parameters[0].name, Id::from("STR"));
    let ParameterType::Type(id) = len.parameters[0].param_type else {
        panic!("STR has no type");
    };
    assert!(matches!(
        types.get_by_id(id).unwrap().representation,
        crate::semantic_type::SemanticType::String {
            max_len: Some(255),
            ..
        }
    ));
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_012)]
fn declare_when_tc2_standard_then_counters_count_in_word() {
    let (mut types, mut functions) = empty_environments();
    declare(&tc2_standard(), &mut types, &mut functions).unwrap();

    for (name, block) in [
        ("CTU", StandardFunctionBlock::Ctu(CounterWidth::Word)),
        ("CTD", StandardFunctionBlock::Ctd(CounterWidth::Word)),
        ("CTUD", StandardFunctionBlock::Ctud(CounterWidth::Word)),
    ] {
        let attributes = types.get(&TypeName::from(name)).unwrap();
        assert_eq!(attributes.standard_block, Some(block));
    }
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_012)]
fn declare_when_tc2_standard_then_w_functions_run_the_string_operations() {
    let (mut types, mut functions) = empty_environments();
    declare(&tc2_standard(), &mut types, &mut functions).unwrap();

    let len = functions.get(&Id::from("LEN")).unwrap();
    let wlen = functions.get(&Id::from("WLEN")).unwrap();

    assert_eq!(len.builtin_function, wlen.builtin_function);
    assert!(len.builtin_function.is_some());
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_016)]
fn declare_when_name_already_declared_then_duplicate_and_first_kept() {
    let (mut types, mut functions) = empty_environments();
    declare(&tc2_standard(), &mut types, &mut functions).unwrap();

    let duplicates = declare(&tc2_standard(), &mut types, &mut functions).unwrap();

    let codes: Vec<&str> = duplicates.iter().map(|d| d.code.as_str()).collect();
    assert!(codes.contains(&Problem::FunctionDeclNameDuplicated.code()));
    assert!(codes.contains(&Problem::StdlibTypeRedefinition.code()));
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_008)]
fn declare_when_input_type_not_taken_then_error_names_entry() {
    let message = declare_error(
        "[[function]]\nname = \"MY_LEN\"\noperation = \"LEN\"\nreturns = \"INT\"\ninputs = [{ name = \"X\", type = \"BOOL\" }]\n",
    );

    assert!(message.contains("MY_LEN"), "{message}");
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_008)]
fn declare_when_inputs_not_the_operands_then_error_names_entry() {
    let message = declare_error(
        "[[function]]\nname = \"MY_LEN\"\noperation = \"LEN\"\nreturns = \"INT\"\ninputs = [{ name = \"A\", type = \"STRING\" }, { name = \"B\", type = \"STRING\" }]\n",
    );

    assert!(message.contains("MY_LEN"), "{message}");
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_008)]
fn declare_when_return_type_not_returned_then_error_names_entry() {
    let message = declare_error(
        "[[function]]\nname = \"MY_LEN\"\noperation = \"LEN\"\nreturns = \"STRING\"\ninputs = [{ name = \"S\", type = \"STRING\" }]\n",
    );

    assert!(message.contains("MY_LEN"), "{message}");
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_008)]
fn declare_when_unknown_operation_then_error_names_entry() {
    let message = declare_error(
        "[[function]]\nname = \"MY_FN\"\noperation = \"NO_SUCH\"\nreturns = \"INT\"\ninputs = []\n",
    );

    assert!(message.contains("MY_FN"), "{message}");
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_008)]
fn declare_when_block_field_type_differs_then_error_names_entry() {
    let message = declare_error(
        "[[function_block]]\nname = \"MY_TON\"\noperation = \"TON\"\ninputs = [{ name = \"IN\", type = \"BOOL\" }, { name = \"PT\", type = \"DINT\" }]\noutputs = [{ name = \"Q\", type = \"BOOL\" }, { name = \"ET\", type = \"TIME\" }]\n",
    );

    assert!(message.contains("MY_TON"), "{message}");
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_008)]
fn declare_when_block_misses_a_field_then_error_names_entry() {
    let message = declare_error(
        "[[function_block]]\nname = \"MY_TRIG\"\noperation = \"R_TRIG\"\ninputs = [{ name = \"CLK\", type = \"BOOL\" }]\noutputs = [{ name = \"Q\", type = \"BOOL\" }]\n",
    );

    assert!(message.contains("MY_TRIG"), "{message}");
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_008)]
fn declare_when_counter_width_unknown_then_error_names_entry() {
    let message = declare_error(
        "[[function_block]]\nname = \"MY_CTU\"\noperation = \"CTU\"\nwidth = \"BYTE\"\ninputs = [{ name = \"CU\", type = \"BOOL\" }, { name = \"R\", type = \"BOOL\" }, { name = \"PV\", type = \"BYTE\" }]\noutputs = [{ name = \"Q\", type = \"BOOL\" }, { name = \"CV\", type = \"BYTE\" }]\n",
    );

    assert!(message.contains("MY_CTU"), "{message}");
}

#[test]
fn from_toml_when_unknown_key_then_error_names_key() {
    let err =
        LibraryDefinition::from_toml(&definition_of("colour = \"red\"\n"), "Test").unwrap_err();

    assert_eq!(err.definition, "Test");
    assert!(err.message.contains("colour"), "{}", err.message);
}

#[test]
fn from_toml_when_unknown_key_in_entry_then_error_names_entry() {
    let err = LibraryDefinition::from_toml(
        &definition_of(
            "[[function]]\nname = \"F\"\noperation = \"LEN\"\nreturns = \"INT\"\ninputs = []\noperand = 2\n",
        ),
        "Test",
    )
    .unwrap_err();

    assert!(err.message.contains("function F"), "{}", err.message);
}

#[test]
fn from_toml_when_references_empty_then_error() {
    let err = LibraryDefinition::from_toml(
        "name = \"Test\"\nvendor = \"Test\"\nreferences = []\n",
        "Test",
    )
    .unwrap_err();

    assert!(err.message.contains("references"), "{}", err.message);
}

#[test]
fn from_toml_when_sized_string_has_no_length_then_error() {
    let err = LibraryDefinition::from_toml(
        &definition_of(
            "[[function]]\nname = \"F\"\noperation = \"LEN\"\nreturns = \"INT\"\ninputs = [{ name = \"S\", type = \"STRING()\" }]\n",
        ),
        "Test",
    )
    .unwrap_err();

    assert!(err.message.contains("STRING()"), "{}", err.message);
}

fn test_definition() -> LibraryDefinition {
    LibraryDefinition::bundled("IronPLC_Test").unwrap().unwrap()
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_010)]
fn declare_when_inputs_give_operand_numbers_then_parameters_in_operation_order() {
    let (mut types, mut functions) = empty_environments();
    declare(&test_definition(), &mut types, &mut functions).unwrap();

    let signature = functions.get(&Id::from("MID_AT")).unwrap();
    let names: Vec<String> = signature
        .parameters
        .iter()
        .map(|parameter| parameter.name.original().to_string())
        .collect();
    assert_eq!(names, vec!["STR", "COUNT", "START"]);
    assert_eq!(signature.positional_order, Some(vec![2, 0, 1]));
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_010)]
fn declare_when_inputs_give_no_operand_numbers_then_no_positional_order() {
    let (mut types, mut functions) = empty_environments();
    declare(&tc2_standard(), &mut types, &mut functions).unwrap();

    let signature = functions.get(&Id::from("MID")).unwrap();
    assert_eq!(signature.positional_order, None);
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_010)]
fn declare_when_operand_numbers_wrong_then_error_names_entry() {
    let entry = |inputs: &str| {
        format!("[[function]]\nname = \"MY_MID\"\noperation = \"MID\"\nreturns = \"STRING\"\ninputs = [{inputs}]\n")
    };
    let cases = [
        // the length gives none, so is operand 2, which the string is
        "{ name = \"S\", type = \"STRING\", operand = 2 }, { name = \"L\", type = \"INT\" }, { name = \"P\", type = \"INT\", operand = 3 }",
        // operand 2 twice
        "{ name = \"S\", type = \"STRING\", operand = 1 }, { name = \"L\", type = \"INT\", operand = 2 }, { name = \"P\", type = \"INT\", operand = 2 }",
        // past the operation's operands
        "{ name = \"S\", type = \"STRING\", operand = 1 }, { name = \"L\", type = \"INT\", operand = 2 }, { name = \"P\", type = \"INT\", operand = 4 }",
        // the string at the length's operand
        "{ name = \"L\", type = \"INT\", operand = 1 }, { name = \"S\", type = \"STRING\", operand = 2 }, { name = \"P\", type = \"INT\", operand = 3 }",
    ];
    for inputs in cases {
        let message = declare_error(&entry(inputs));

        assert!(message.contains("MY_MID"), "{inputs}: {message}");
    }
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_010)]
fn from_toml_when_block_field_gives_operand_then_error_names_entry() {
    let err = LibraryDefinition::from_toml(
        &definition_of(
            "[[function_block]]\nname = \"MY_RS\"\noperation = \"RS\"\ninputs = [{ name = \"S\", type = \"BOOL\", operand = 1 }]\noutputs = []\n",
        ),
        "Test",
    )
    .unwrap_err();

    assert!(err.message.contains("MY_RS"), "{}", err.message);
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_011)]
fn declare_when_entry_names_no_operation_then_declared_and_not_checked() {
    let (mut types, mut functions) = empty_environments();
    declare(&test_definition(), &mut types, &mut functions).unwrap();

    let function = functions.get(&Id::from("NOT_YET")).unwrap();
    assert!(function.is_declared_only());
    assert_eq!(function.parameters.len(), 1);
    let block = types.get(&TypeName::from("NOT_YET_FB")).unwrap();
    assert!(block.declared_only);
    assert_eq!(block.standard_block, None);
}

#[spec_test_macro::spec_test(REQ_BSD_analyzer_011)]
fn declare_when_entry_names_no_operation_and_gives_operand_then_error_names_entry() {
    let message = declare_error(
        "[[function]]\nname = \"MY_FN\"\nreturns = \"INT\"\ninputs = [{ name = \"X\", type = \"INT\", operand = 1 }]\n",
    );

    assert!(message.contains("MY_FN"), "{message}");
}
