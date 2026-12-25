//! What analysis says about a call of the function block instance a pointer
//! or reference refers to (`p^(...)`): the instance it refers to is checked
//! as the instance of a named call is, so it must be a function block and
//! the arguments are checked against that block.

use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Profile};
use rstest::rstest;

use crate::test_helpers::{analyze_with_tc2_standard, diagnostic_codes};

/// A block `CNT` with an `INT` input and output, a structure `S` and a
/// function `F`, and a program with pointers to each, whose body is `body`.
fn source(body: &str) -> String {
    format!(
        "TYPE S : STRUCT a : INT; END_STRUCT; END_TYPE
FUNCTION F : INT
F := 1;
END_FUNCTION
FUNCTION_BLOCK CNT
VAR_INPUT inc : INT; END_VAR
VAR_OUTPUT q : INT; END_VAR
q := q + inc;
END_FUNCTION_BLOCK
PROGRAM main
VAR
p : POINTER TO CNT;
pp : POINTER TO POINTER TO CNT;
ps : ARRAY[1..2] OF POINTER TO CNT;
pt : POINTER TO TON;
pi : POINTER TO INT;
pstruct : POINTER TO S;
i : INT;
b : BOOL;
total : INT;
END_VAR
{body}
END_PROGRAM"
    )
}

fn assert_codes(body: &str, expected: &[&str]) {
    let options = CompilerOptions::from_profile(Profile::TwinCat);
    let source = source(body);
    let library =
        ironplc_parser::parse_program(&source, &FileId::default(), &options).expect("parses");
    let (_, context) = analyze_with_tc2_standard(&[&library], &options).expect("analyzes");
    assert_eq!(diagnostic_codes(context.diagnostics()), expected);
}

#[rstest]
#[case::no_arguments("p^();")]
#[case::input_and_output("p^(inc := i, q => total);")]
#[case::two_dereferences("pp^^(inc := 1);")]
#[case::element_dereferenced("ps[i]^(inc := 1);")]
#[case::standard_block("pt^(IN := b, PT := T#1S);")]
fn analyze_when_called_through_dereference_then_no_diagnostics(#[case] body: &str) {
    assert_codes(body, &[]);
}

#[rstest]
// What the pointer refers to must be a function block instance.
#[case::pointer_to_elementary("pi^();", "P4012")]
#[case::pointer_to_structure("pstruct^();", "P4012")]
// The arguments are checked against the block the pointer refers to.
#[case::unknown_input("p^(missing := 1);", "P4002")]
#[case::input_of_wrong_type("p^(inc := TRUE);", "P4026")]
fn analyze_when_call_through_dereference_invalid_then_diagnostic(
    #[case] body: &str,
    #[case] code: &str,
) {
    assert_codes(body, &[code]);
}
