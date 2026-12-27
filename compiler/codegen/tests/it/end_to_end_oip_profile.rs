//! End-to-end tests of the `oip` profile: programs in the language the Open
//! Industry Project (OIP) documents for its own Structured Text engine, run
//! for their values, and the forms OIP refuses by name.
//!
//! The facts are in OIP's `docs/st-conformance.md` at the commit the root
//! `justfile` pins as `oip_commit`. The programs are IronPLC's own.

use ironplc_parser::options::{CompilerOptions, Profile};
use ironplc_problems::Problem;
use rstest::rstest;

use crate::common::{assert_run_with, try_parse_and_compile};

fn oip() -> CompilerOptions {
    CompilerOptions::from_profile(Profile::Oip)
}

/// Forms OIP documents that strict Edition 3 rejects, one for each flag the
/// dialect adds to Edition 3's. `result` is 1 when the form means what OIP
/// says it does.
#[rstest]
#[case::missing_semicolon(
    "PROGRAM main VAR result : INT; END_VAR IF TRUE THEN result := 1; END_IF END_PROGRAM"
)]
#[case::top_level_var_global(
    "VAR_GLOBAL level : INT := 1; END_VAR
     PROGRAM main VAR result : INT; END_VAR result := level; END_PROGRAM"
)]
#[case::constant_array_bound(
    "PROGRAM main VAR CONSTANT Lanes : INT := 3; END_VAR
     VAR gates : ARRAY[0..Lanes - 1] OF INT; result : INT; END_VAR
     gates[2] := 1; result := gates[2]; END_PROGRAM"
)]
#[case::persistent("PROGRAM main VAR PERSISTENT result : INT; END_VAR result := 1; END_PROGRAM")]
#[case::pragma("PROGRAM main VAR {watch} result : INT; END_VAR result := 1; END_PROGRAM")]
#[case::argument_with_no_value(
    "PROGRAM main VAR t : TON; result : INT; END_VAR
     t(IN := FALSE, PT := T#1s, Q => ); IF NOT t.Q THEN result := 1; END_IF; END_PROGRAM"
)]
#[case::call_of_array_element(
    "FUNCTION_BLOCK Tally VAR_OUTPUT n : INT; END_VAR n := n + 1; END_FUNCTION_BLOCK
     PROGRAM main VAR lanes : ARRAY[1..2] OF Tally; result : INT; END_VAR
     lanes[2](); result := lanes[2].n - lanes[1].n; END_PROGRAM"
)]
#[case::enumeration_base_type(
    "TYPE Speed : (Slow := 1, Fast := 5) UINT; END_TYPE
     PROGRAM main VAR s : Speed; result : INT; END_VAR
     s := Fast; IF s = Fast THEN result := 1; END_IF; END_PROGRAM"
)]
#[case::keyword_as_name(
    "PROGRAM main VAR step : INT := 1; result : INT; END_VAR result := step; END_PROGRAM"
)]
#[case::at_as_name(
    "PROGRAM main VAR at : INT; result : INT; END_VAR at := FIND('abc', 'a'); result := at; END_PROGRAM"
)]
#[case::string_length_in_parentheses(
    "PROGRAM main VAR s : STRING(4); result : INT; END_VAR
     s := 'conveyor'; IF s = 'conv' THEN result := 1; END_IF; END_PROGRAM"
)]
#[case::string_length_expression(
    "VAR_GLOBAL CONSTANT Half : INT := 2; END_VAR
     PROGRAM main VAR s : STRING[Half * 2]; result : INT; END_VAR
     s := 'conveyor'; IF s = 'conv' THEN result := 1; END_IF; END_PROGRAM"
)]
#[case::dotted_enumerated_value(
    "TYPE Mode : (Idle, Run); END_TYPE
     PROGRAM main VAR m : Mode; result : INT; END_VAR
     m := Mode.Run; IF m = Mode#Run THEN result := 1; END_IF; END_PROGRAM"
)]
#[case::located_beside_plain(
    "FUNCTION_BLOCK Eye VAR seen AT %I* : BOOL; n : INT := 1; END_VAR VAR_OUTPUT q : INT; END_VAR
     IF NOT seen THEN q := n; END_IF; END_FUNCTION_BLOCK
     PROGRAM main VAR e : Eye; result : INT; END_VAR e(); result := e.q; END_PROGRAM"
)]
#[case::constant_from_expression(
    "PROGRAM main VAR CONSTANT Lanes : INT := 2; Last : INT := Lanes - 1; END_VAR
     VAR result : INT; END_VAR result := Last; END_PROGRAM"
)]
#[case::constant_input(
    "FUNCTION Same : INT VAR_INPUT CONSTANT n : INT; END_VAR Same := n; END_FUNCTION
     PROGRAM main VAR result : INT; END_VAR result := Same(1); END_PROGRAM"
)]
#[case::constant_in_out(
    "FUNCTION Same : INT VAR_IN_OUT CONSTANT n : INT; END_VAR Same := n; END_FUNCTION
     PROGRAM main VAR one : INT := 1; result : INT; END_VAR result := Same(one); END_PROGRAM"
)]
#[case::reference_to_own_input(
    "FUNCTION Next : INT VAR_INPUT n : INT; END_VAR VAR r : REF_TO INT; END_VAR
     r := REF(n); r^ := r^ + 1; Next := n; END_FUNCTION
     PROGRAM main VAR result : INT; END_VAR result := Next(0); END_PROGRAM"
)]
#[case::typed_case_label(
    "PROGRAM main VAR k : ULINT := 7; result : INT; END_VAR
     CASE k OF ULINT#7: result := 1; END_CASE; END_PROGRAM"
)]
#[case::typed_subrange_default(
    "TYPE Lane : INT(1..4) := INT#1; END_TYPE
     PROGRAM main VAR l : Lane; result : INT; END_VAR result := l; END_PROGRAM"
)]
#[case::incomplete_address_of_member(
    "TYPE Io : STRUCT eye AT %I* : BOOL; END_STRUCT; END_TYPE
     PROGRAM main VAR io1 : Io; result : INT; END_VAR
     IF NOT io1.eye THEN result := 1; END_IF; END_PROGRAM"
)]
fn end_to_end_when_oip_form_beyond_edition_3_then_runs(#[case] source: &str) {
    // The helper panics when the form is a syntax error.
    let edition_3 = CompilerOptions::from_profile(Profile::Iec61131_3Ed3);
    assert!(
        std::panic::catch_unwind(|| try_parse_and_compile(source, &edition_3).is_err())
            .unwrap_or(true),
        "Edition 3 accepts the form, so the case does not test the flag"
    );

    assert_run_with(source, &oip(), &[("result", 1)]);
}

/// Edition 3's forms that OIP documents too.
#[rstest]
#[case::method(
    "FUNCTION_BLOCK Belt VAR n : INT; END_VAR
     METHOD Next : INT n := n + 1; Next := n; END_METHOD END_FUNCTION_BLOCK
     PROGRAM main VAR b : Belt; result : INT; END_VAR result := b.Next(); END_PROGRAM"
)]
#[case::reference(
    "PROGRAM main VAR n : INT; r : REF_TO INT; result : INT; END_VAR
     r := REF(n); r^ := 1; result := n; END_PROGRAM"
)]
#[case::continue_statement(
    "PROGRAM main VAR i, result : INT; END_VAR
     FOR i := 1 TO 3 DO IF i <> 2 THEN CONTINUE; END_IF; result := result + 1; END_FOR; END_PROGRAM"
)]
#[case::nanoseconds(
    "PROGRAM main VAR d : LTIME := LTIME#1ns; result : INT; END_VAR
     IF LTIME_TO_LINT(d) = 1 THEN result := 1; END_IF; END_PROGRAM"
)]
fn end_to_end_when_edition_3_form_oip_has_then_runs(#[case] source: &str) {
    assert_run_with(source, &oip(), &[("result", 1)]);
}

/// What OIP documents a standard operation to do where platforms differ.
#[test]
fn end_to_end_when_oip_then_standard_operations_do_what_oip_documents() {
    assert_run_with(
        "PROGRAM main
         VAR
           prefix, nonsense : INT;
           text : STRING := '42 cartons';
           noise : STRING := 'cartons';
           bad_digit : UINT := 7;
           packed : WORD;
           fell : F_TRIG;
           pulse : INT;
           left, middle : STRING;
           long : INT := 50;
           lengths : INT;
         END_VAR
         prefix := STRING_TO_INT(text);
         nonsense := STRING_TO_INT(noise);
         bad_digit := WORD_BCD_TO_UINT(WORD#16#1A);
         packed := UINT_TO_BCD_WORD(UINT#12345);
         fell(CLK := FALSE);
         IF fell.Q THEN pulse := 1; END_IF;
         left := LEFT(noise, long);
         middle := MID(noise, long, 5);
         lengths := LEN(left) * 10 + LEN(middle);
         END_PROGRAM",
        &oip(),
        &[
            ("prefix", 42),
            ("nonsense", 0),
            ("bad_digit", 0),
            ("packed", 0x2345),
            ("pulse", 0),
            ("lengths", 73),
        ],
    );
}

/// The forms OIP refuses by name. The dialect enables none of them.
#[rstest]
#[case::pointer_to("PROGRAM main VAR p : POINTER TO INT; END_VAR END_PROGRAM", None)]
#[case::reference_to("PROGRAM main VAR r : REFERENCE TO INT; END_VAR END_PROGRAM", None)]
#[case::and_then(
    "PROGRAM main VAR a, b : BOOL; END_VAR a := a AND_THEN b; END_PROGRAM",
    None
)]
#[case::or_else(
    "PROGRAM main VAR a, b : BOOL; END_VAR a := a OR_ELSE b; END_PROGRAM",
    None
)]
#[case::var_inst(
    "FUNCTION_BLOCK F METHOD M : INT VAR_INST n : INT; END_VAR M := n; END_METHOD END_FUNCTION_BLOCK
     PROGRAM main END_PROGRAM",
    None
)]
#[case::struct_extends(
    "TYPE A : STRUCT x : INT; END_STRUCT; END_TYPE
     TYPE B EXTENDS A : STRUCT y : INT; END_STRUCT; END_TYPE PROGRAM main END_PROGRAM",
    None
)]
#[case::property(
    "FUNCTION_BLOCK F VAR n : INT; END_VAR PROPERTY P : INT GET P := n; END_GET END_PROPERTY
     END_FUNCTION_BLOCK PROGRAM main END_PROGRAM",
    Some(Problem::PropertyNotAllowed)
)]
#[case::this_pointer(
    "FUNCTION_BLOCK F METHOD A END_METHOD METHOD B THIS^.A(); END_METHOD END_FUNCTION_BLOCK
     PROGRAM main END_PROGRAM",
    Some(Problem::ThisPointerNotAllowed)
)]
#[case::calendar_to_number(
    "PROGRAM main VAR d : DATE; n : DINT; END_VAR n := DATE_TO_DINT(d); END_PROGRAM",
    Some(Problem::FunctionCallUndeclared)
)]
#[case::bit_string_arithmetic("PROGRAM main VAR b : BYTE; END_VAR b := b + 1; END_PROGRAM", None)]
#[case::narrowing_store(
    "PROGRAM main VAR r : REAL; i : INT; END_VAR i := r; END_PROGRAM",
    None
)]
fn compile_when_form_oip_refuses_then_rejected(
    #[case] source: &str,
    #[case] problem: Option<Problem>,
) {
    let codes = ironplc_codes(source);

    assert!(!codes.is_empty(), "the oip profile accepts the program");
    if let Some(problem) = problem {
        assert_eq!(codes, [problem.code()]);
    }
}

/// The codes of the problems the `oip` profile reports for `source`.
fn ironplc_codes(source: &str) -> Vec<String> {
    let options = oip();
    let library = match ironplc_parser::parse_program(
        source,
        &ironplc_dsl::core::FileId::default(),
        &options,
    ) {
        Ok(library) => library,
        Err(diagnostic) => return vec![diagnostic.code],
    };
    let diagnostics = match ironplc_analyzer::stages::analyze(&[&library], &options) {
        Ok((_, context)) => context.diagnostics().to_vec(),
        Err(diagnostics) => diagnostics,
    };
    diagnostics.into_iter().map(|d| d.code).collect()
}
