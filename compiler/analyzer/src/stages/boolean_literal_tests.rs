//! The integer literals 0 and 1 stand for a `BOOL` wherever one is stored,
//! in every dialect, and nowhere else (ADR-0084).
//!
//! Each case analyzes a whole program, so that a literal two rules judge is
//! seen to be reported by one of them.

use crate::test_helpers::analysis_codes;
use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;
use spec_test_macro::spec_test;

const NOT_ZERO_OR_ONE: &str = "P2052";
const ARGUMENT_TYPE: &str = "P4026";
const RETURN_TYPE: &str = "P4027";
const ASSIGNMENT_TYPE: &str = "P4035";
const OPERAND_TYPE: &str = "P4049";
const CASE_LABEL_TYPE: &str = "P4053";
const CONDITION_TYPE: &str = "P4072";

const DECLARATIONS: &str = "
TYPE Flag : BOOL; END_TYPE
TYPE Rec : STRUCT f : BOOL; END_STRUCT; END_TYPE
FUNCTION Echo : BOOL
VAR_INPUT p : BOOL; END_VAR
Echo := p;
END_FUNCTION
FUNCTION_BLOCK Hold
VAR_INPUT p : BOOL; END_VAR
VAR_OUTPUT q : BOOL; END_VAR
q := p;
END_FUNCTION_BLOCK
";

/// The codes analyzing a program with the variables of `DECLARATIONS`'s
/// types, `extra` among them and `body` as its statements, reports.
fn codes(extra: &str, body: &str, dialect: Dialect) -> Vec<String> {
    let program = format!(
        "{DECLARATIONS}
PROGRAM main
VAR
x : BOOL; c : BOOL; i : INT; r : REAL; w : WORD;
a : ARRAY[0..1] OF BOOL; s : Rec; h : Hold; t : TON; g : Flag;
{extra}
END_VAR
{body}
END_PROGRAM"
    );
    analysis_codes(&program, &CompilerOptions::from_dialect(dialect))
}

/// The codes of `body` alone.
fn body_codes(body: &str, dialect: Dialect) -> Vec<String> {
    codes("", body, dialect)
}

#[spec_test(REQ_ETR_analyzer_019)]
#[rstest]
#[case::assignment("x := 1; x := 0;")]
#[case::based("x := 16#1; x := 2#0;")]
#[case::parentheses("x := (1);")]
#[case::alias("g := 1;")]
#[case::array_element("a[0] := 1;")]
#[case::field("s.f := 1;")]
#[case::function_block_field("h.p := 1;")]
#[case::bit_access("w.0 := 1;")]
#[case::argument("x := Echo(1); x := Echo(p := 0);")]
#[case::function_block_input("h(p := 1);")]
#[case::standard_function_block_input("t(IN := 1, PT := T#1s);")]
#[case::selected("x := SEL(c, 0, 1);")]
#[case::selector("i := SEL(1, 2, 3);")]
#[case::copied("x := MOVE(1);")]
#[case::greatest("x := MAX(0, 1);")]
#[case::conversion("i := BOOL_TO_INT(1);")]
fn analyze_when_zero_or_one_stored_in_bool_then_ok(
    #[case] body: &str,
    #[values(
        Dialect::Iec61131_3Ed2,
        Dialect::Iec61131_3Ed3,
        Dialect::Rusty,
        Dialect::Codesys,
        Dialect::TwinCat
    )]
    dialect: Dialect,
) {
    assert_eq!(body_codes(body, dialect), [""; 0]);
}

#[spec_test(REQ_ETR_analyzer_019)]
#[rstest]
fn analyze_when_zero_or_one_is_function_result_then_ok(
    #[values(Dialect::Iec61131_3Ed2, Dialect::Codesys)] dialect: Dialect,
) {
    let program = "FUNCTION Always : BOOL Always := 1; END_FUNCTION";

    let codes = analysis_codes(program, &CompilerOptions::from_dialect(dialect));

    assert_eq!(codes, [""; 0]);
}

/// Methods are a CODESYS and TwinCAT extension.
#[spec_test(REQ_ETR_analyzer_019)]
#[rstest]
#[case::one("1", &[])]
#[case::two("2", &[NOT_ZERO_OR_ONE])]
#[case::negative("-1", &[ARGUMENT_TYPE])]
fn analyze_when_method_argument_then_judged_as_stored(
    #[case] argument: &str,
    #[case] expected: &[&str],
    #[values(Dialect::Codesys, Dialect::TwinCat)] dialect: Dialect,
) {
    let program = format!(
        "FUNCTION_BLOCK Door
METHOD Open
VAR_INPUT p : BOOL; END_VAR
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR d : Door; END_VAR
d.Open(p := {argument});
END_PROGRAM"
    );

    let codes = analysis_codes(&program, &CompilerOptions::from_dialect(dialect));

    assert_eq!(codes, expected);
}

#[spec_test(REQ_ETR_analyzer_020)]
#[rstest]
#[case::assignment("x := 2;")]
#[case::alias("g := 2;")]
#[case::array_element("a[0] := 2;")]
#[case::field("s.f := 2;")]
#[case::function_block_field("h.p := 2;")]
#[case::bit_access("w.0 := 2;")]
#[case::argument("x := Echo(2);")]
#[case::function_block_input("h(p := 2);")]
#[case::standard_function_block_input("t(IN := 2, PT := T#1s);")]
#[case::selected("x := SEL(c, 0, 2);")]
#[case::selector("i := SEL(2, 1, 2);")]
fn analyze_when_other_literal_stored_in_bool_then_not_zero_or_one(
    #[case] body: &str,
    #[values(
        Dialect::Iec61131_3Ed2,
        Dialect::Rusty,
        Dialect::Codesys,
        Dialect::TwinCat
    )]
    dialect: Dialect,
) {
    assert_eq!(body_codes(body, dialect), [NOT_ZERO_OR_ONE]);
}

#[spec_test(REQ_ETR_analyzer_021)]
#[rstest]
#[case::negative("x := -1;", ASSIGNMENT_TYPE)]
#[case::variable("x := i;", ASSIGNMENT_TYPE)]
#[case::prefixed("x := INT#1;", ASSIGNMENT_TYPE)]
#[case::prefixed_other_value("x := INT#2;", ASSIGNMENT_TYPE)]
#[case::real("x := 1.0;", ASSIGNMENT_TYPE)]
#[case::sum("x := 1 + 1;", ASSIGNMENT_TYPE)]
#[case::inverted("x := NOT 1;", ASSIGNMENT_TYPE)]
#[case::conjunction("x := 1 AND 0;", ASSIGNMENT_TYPE)]
#[case::conjunction_function("x := AND(1, 0);", RETURN_TYPE)]
#[case::shifted("x := SHL(1, 0);", RETURN_TYPE)]
#[case::argument_negative("x := Echo(-1);", ARGUMENT_TYPE)]
#[case::argument_prefixed("x := Echo(INT#2);", ARGUMENT_TYPE)]
#[case::argument_inverted("x := Echo(NOT 1);", ARGUMENT_TYPE)]
#[case::input_negative("h(p := -1);", ARGUMENT_TYPE)]
#[case::selected_with_computed("x := SEL(c, 0, TRUNC(r));", RETURN_TYPE)]
#[case::compared("x := c = 1;", OPERAND_TYPE)]
#[case::compared_other_value("x := c = 2;", OPERAND_TYPE)]
#[case::compared_function("x := EQ(c, 2);", OPERAND_TYPE)]
#[case::operand("x := c AND 1;", OPERAND_TYPE)]
#[case::operand_other_value("x := c AND (2);", OPERAND_TYPE)]
#[case::operand_function("x := AND(c, 2);", OPERAND_TYPE)]
#[case::condition("IF 1 THEN x := c; END_IF;", CONDITION_TYPE)]
#[case::loop_condition("WHILE 0 DO x := c; END_WHILE;", CONDITION_TYPE)]
#[case::until("REPEAT x := c; UNTIL 1 END_REPEAT;", CONDITION_TYPE)]
#[case::case_label("CASE c OF 2: x := c; END_CASE;", CASE_LABEL_TYPE)]
fn analyze_when_number_is_not_literal_stored_in_bool_then_type_problem(
    #[case] body: &str,
    #[case] expected: &str,
    #[values(
        Dialect::Iec61131_3Ed2,
        Dialect::Rusty,
        Dialect::Codesys,
        Dialect::TwinCat
    )]
    dialect: Dialect,
) {
    assert_eq!(body_codes(body, dialect), [expected]);
}

#[spec_test(REQ_ETR_analyzer_022)]
#[rstest]
#[case::zero("v : BOOL := 0;", &[])]
#[case::one("v : BOOL := 1;", &[])]
#[case::prefixed("v : BOOL := INT#1;", &[])]
#[case::alias("v : Flag := 1;", &[])]
#[case::array("v : ARRAY[0..1] OF BOOL := [1, INT#0];", &[])]
#[case::structure("v : Rec := (f := 1);", &[])]
#[case::function_block("v : Hold := (p := 1);", &[])]
#[case::two("v : BOOL := 2;", &[NOT_ZERO_OR_ONE])]
#[case::negative("v : BOOL := -1;", &[NOT_ZERO_OR_ONE])]
#[case::prefixed_two("v : BOOL := INT#2;", &[NOT_ZERO_OR_ONE])]
#[case::array_two("v : ARRAY[0..1] OF BOOL := [5, 0];", &[NOT_ZERO_OR_ONE])]
#[case::repeated_two("v : ARRAY[0..1] OF BOOL := [2(5)];", &[NOT_ZERO_OR_ONE])]
#[case::structure_two("v : Rec := (f := 2);", &[NOT_ZERO_OR_ONE])]
#[case::function_block_two("v : Hold := (p := 2);", &[NOT_ZERO_OR_ONE])]
fn analyze_when_bool_initial_value_is_integer_then_judged_by_value(
    #[case] declaration: &str,
    #[case] expected: &[&str],
    #[values(
        Dialect::Iec61131_3Ed2,
        Dialect::Rusty,
        Dialect::Codesys,
        Dialect::TwinCat
    )]
    dialect: Dialect,
) {
    assert_eq!(codes(declaration, "", dialect), expected);
}

#[spec_test(REQ_ETR_analyzer_022)]
#[rstest]
#[case::alias("Lit : BOOL := 1;", &[])]
#[case::array("Row : ARRAY[0..1] OF BOOL := [1, 0];", &[])]
#[case::field("Pair : STRUCT f : BOOL := 1; END_STRUCT;", &[])]
#[case::alias_two("Lit : BOOL := 2;", &[NOT_ZERO_OR_ONE])]
#[case::array_two("Row : ARRAY[0..1] OF BOOL := [5, 0];", &[NOT_ZERO_OR_ONE])]
#[case::field_two("Pair : STRUCT f : BOOL := 2; END_STRUCT;", &[NOT_ZERO_OR_ONE])]
fn analyze_when_bool_type_default_is_integer_then_judged_by_value(
    #[case] declaration: &str,
    #[case] expected: &[&str],
    #[values(Dialect::Iec61131_3Ed2, Dialect::Codesys)] dialect: Dialect,
) {
    let program = format!("TYPE {declaration} END_TYPE");

    let codes = analysis_codes(&program, &CompilerOptions::from_dialect(dialect));

    assert_eq!(codes, expected);
}

/// A `BIT` is not a `BOOL`, but the same literals stand for both.
#[spec_test(REQ_BIT_analyzer_014)]
#[rstest]
#[case::field_initial_value("v : Bits := (b := 1);", "", &[])]
#[case::field("v : Bits;", "v.b := 1; v.b := 0;", &[])]
#[case::input("v : Gate;", "v(p := 1);", &[])]
#[case::field_initial_value_two("v : Bits := (b := 2);", "", &[NOT_ZERO_OR_ONE])]
#[case::field_two("v : Bits;", "v.b := 2;", &[NOT_ZERO_OR_ONE])]
#[case::input_two("v : Gate;", "v(p := 2);", &[NOT_ZERO_OR_ONE])]
#[case::prefixed("v : Bits;", "v.b := INT#1;", &[ASSIGNMENT_TYPE])]
#[case::negative("v : Bits;", "v.b := -1;", &[ASSIGNMENT_TYPE])]
#[case::inverted("v : Bits;", "v.b := NOT 1;", &[ASSIGNMENT_TYPE])]
fn analyze_when_integer_stored_in_bit_then_judged_as_bool(
    #[case] declaration: &str,
    #[case] body: &str,
    #[case] expected: &[&str],
    #[values(Dialect::Codesys, Dialect::TwinCat)] dialect: Dialect,
) {
    let program = format!(
        "TYPE Bits : STRUCT b : BIT; END_STRUCT; END_TYPE
FUNCTION_BLOCK Gate
VAR_INPUT p : BIT; END_VAR
VAR held : BIT := 1; END_VAR
END_FUNCTION_BLOCK
PROGRAM main
VAR {declaration} END_VAR
{body}
END_PROGRAM"
    );

    let codes = analysis_codes(&program, &CompilerOptions::from_dialect(dialect));

    assert_eq!(codes, expected);
}
