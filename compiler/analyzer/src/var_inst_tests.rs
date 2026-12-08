//! What analysis says about a method's `VAR_INST` variables. The expected
//! outcomes are those of TwinCAT XAE 3.1.4024.66.

use ironplc_dsl::common::TypeName;
use ironplc_dsl::core::{FileId, Id};
use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::stages::analyze;
use crate::test_helpers::diagnostic_codes;

/// A block whose method `Advance` counts in the `VAR_INST` `nStage`, with
/// `block` as the block's own declarations, `members` after `Advance` and
/// `body` in the program that calls it.
fn source(block: &str, members: &str, body: &str) -> String {
    format!(
        "FUNCTION_BLOCK FB
{block}
METHOD Advance : INT
VAR_INST nStage : INT := 5; tonTimeout : TON; END_VAR
nStage := nStage + 1;
tonTimeout(IN := TRUE);
Advance := nStage;
END_METHOD
{members}
END_FUNCTION_BLOCK
PROGRAM main
VAR fb : FB; r : INT; END_VAR
r := fb.Advance();
{body}
END_PROGRAM"
    )
}

fn assert_codes(source: &str, expected: &[&str]) {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let library =
        ironplc_parser::parse_program(source, &FileId::default(), &options).expect("parses");
    let (_, context) = analyze(&[&library], &options).expect("analyzes");
    assert_eq!(diagnostic_codes(context.diagnostics()), expected);
}

#[rstest]
#[case::counter_and_function_block("", "", "")]
#[case::same_name_as_block_variable("VAR nStage : INT; END_VAR", "", "")]
#[case::same_name_in_two_methods(
    "",
    "METHOD Other VAR_INST nStage : INT; END_VAR nStage := 1; END_METHOD",
    ""
)]
fn analyze_when_var_inst_used_in_its_method_then_no_diagnostics(
    #[case] block: &str,
    #[case] members: &str,
    #[case] body: &str,
) {
    assert_codes(&source(block, members, body), &[]);
}

#[rstest]
#[case::from_another_method("", "METHOD Other nStage := 0; END_METHOD", "", "P4007")]
#[case::through_an_instance("", "", "r := fb.nStage;", "P4084")]
fn analyze_when_var_inst_named_outside_its_method_then_diagnostic(
    #[case] block: &str,
    #[case] members: &str,
    #[case] body: &str,
    #[case] code: &str,
) {
    assert_codes(&source(block, members, body), &[code]);
}

/// The block's instance holds the variable under a name no program can
/// spell, apart from the fields member access searches.
#[test]
fn analyze_when_var_inst_then_recorded_as_method_field() {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let library = ironplc_parser::parse_program(&source("", "", ""), &FileId::default(), &options)
        .expect("parses");
    let (_, context) = analyze(&[&library], &options).expect("analyzes");
    let types = context.types();
    let block = types.id_of(&TypeName::from("FB")).expect("block");

    let names: Vec<String> = types
        .method_fields(block)
        .iter()
        .map(|held| held.field.name.to_string())
        .collect();

    assert_eq!(names, ["FB.Advance.nStage", "FB.Advance.tonTimeout"]);
    assert!(types.block_field(block, &Id::from("nStage")).is_none());
}

#[test]
fn analyze_when_instance_initializer_names_var_inst_then_diagnostic() {
    let source = source("", "", "").replace("fb : FB;", "fb : FB := (nStage := 3);");

    assert_codes(&source, &["P4109"]);
}
