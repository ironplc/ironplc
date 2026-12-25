//! End-to-end tests for a method's `VAR_INST` variables, which each instance
//! of the block keeps between calls of the method.

use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

use crate::common::{parse_and_compile, Snapshot};

fn opts() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        allow_var_inst: true,
        ..CompilerOptions::default()
    }
}

/// A block whose `Advance` counts in a `VAR_INST` beside a `VAR`, and whose
/// `Other` counts in a `VAR_INST` of the same name.
const SEQUENCE: &str = "
FUNCTION_BLOCK FB_Seq
METHOD Advance : DINT
VAR_INST
    nStage : DINT;
END_VAR
VAR
    nLocal : DINT;
END_VAR
    nStage := nStage + 1;
    nLocal := nLocal + 1;
    Advance := nStage * 10 + nLocal;
END_METHOD
METHOD Other : DINT
VAR_INST
    nStage : DINT := 5;
END_VAR
    nStage := nStage + 1;
    Other := nStage;
END_METHOD
END_FUNCTION_BLOCK
";

#[rstest]
#[case::counts_across_calls_while_var_starts_again(
    "VAR s : FB_Seq; x : DINT; y : DINT; z : DINT; END_VAR
     x := s.Advance(); y := s.Advance(); z := s.Advance();",
    [11, 21, 31]
)]
#[case::each_instance_has_its_own(
    "VAR s : FB_Seq; t : FB_Seq; x : DINT; y : DINT; z : DINT; END_VAR
     x := s.Advance(); y := s.Advance(); z := t.Advance();",
    [11, 21, 11]
)]
#[case::each_method_has_its_own_and_initial_value_is_given_once(
    "VAR s : FB_Seq; x : DINT; y : DINT; z : DINT; END_VAR
     x := s.Other(); y := s.Advance(); z := s.Other();",
    [6, 11, 7]
)]
#[case::copy_of_instance_copies_it(
    "VAR s : FB_Seq; t : FB_Seq; x : DINT; y : DINT; z : DINT; END_VAR
     x := s.Advance(); y := s.Advance(); t := s; z := t.Advance();",
    [11, 21, 31]
)]
fn end_to_end_when_method_has_var_inst_then_keeps_value(
    #[case] program: &str,
    #[case] expected: [i32; 3],
) {
    let source = format!("{SEQUENCE}PROGRAM main\n{program}\nEND_PROGRAM\n");

    let snapshot = Snapshot::run(&source, &opts());

    let actual = ["x", "y", "z"].map(|name| snapshot.read_as::<i32>(name));
    assert_eq!(actual, expected);
}

#[test]
fn end_to_end_when_var_inst_has_name_of_block_variable_then_method_uses_its_own() {
    let source = "
FUNCTION_BLOCK FB_A
VAR
    n : DINT := 100;
END_VAR
METHOD M : DINT
VAR_INST
    n : DINT := 1;
END_VAR
    n := n + 1;
    M := n;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR
    fb : FB_A;
    x : DINT;
    y : DINT;
END_VAR
x := fb.M();
y := fb.n;
END_PROGRAM
";

    let snapshot = Snapshot::run(source, &opts());

    assert_eq!(snapshot.read_as::<i32>("x"), 2);
    assert_eq!(snapshot.read_as::<i32>("y"), 100);
}

#[test]
fn end_to_end_when_var_inst_then_debug_names_field_after_block_and_method() {
    let source = format!(
        "{SEQUENCE}PROGRAM main\nVAR s : FB_Seq; x : DINT; END_VAR\nx := s.Advance();\nEND_PROGRAM\n"
    );

    let container = parse_and_compile(&source, &opts());

    let debug = container.debug_section.as_ref().unwrap();
    assert!(debug
        .var_names
        .iter()
        .any(|entry| entry.name == "FB_Seq.Advance.nStage"));
}
