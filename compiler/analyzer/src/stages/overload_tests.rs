//! A call of a base set's overload is a call of the implementation its
//! argument's type selects (ADR-0094,
//! `specs/design/base-sets-and-library-definitions.md`, *Overloads*).

use ironplc_dsl::core::FileId;
use ironplc_dsl::textual::Function;
use ironplc_dsl::visitor::Visitor;
use ironplc_parser::options::{CompilerOptions, Dialect, Profile};
use ironplc_problems::Problem;

use crate::test_helpers::analysis_codes;

fn code(problem: Problem) -> String {
    problem.code().to_string()
}

fn twincat() -> CompilerOptions {
    CompilerOptions::from_profile(Profile::TwinCat)
}

/// A program that converts each of `operands` with `TO_STRING`, after the
/// declarations `vars`.
fn to_string_program(vars: &str, operands: &[&str]) -> String {
    let body: String = operands
        .iter()
        .map(|operand| format!("s := TO_STRING({operand});\n"))
        .collect();
    format!(
        "TYPE Count : UINT(0..100); END_TYPE
TYPE Alias : WORD; END_TYPE
PROGRAM main
VAR s : STRING; {vars} END_VAR
{body}END_PROGRAM"
    )
}

/// The name of every function call of `program`, after analysis under
/// `options`, in the order the program writes them.
fn called_functions(program: &str, options: &CompilerOptions) -> Vec<String> {
    struct Calls(Vec<String>);
    impl Visitor<()> for Calls {
        type Value = ();
        fn visit_function(&mut self, node: &Function) -> Result<(), ()> {
            self.0.push(node.name.original().to_string());
            node.recurse_visit(self)
        }
    }
    let library = ironplc_parser::parse_program(program, &FileId::default(), options).unwrap();
    let (analyzed, context) = crate::stages::analyze(&[&library], options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );
    let mut calls = Calls(Vec::new());
    calls.walk(&analyzed).unwrap();
    calls.0
}

/// With `twincat` selected, `TO_STRING` binds under every dialect; with an
/// IEC base set it is undeclared.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_030)]
fn analyze_when_twincat_base_set_then_to_string_binds_under_every_dialect() {
    let program = to_string_program("n : INT;", &["n"]);
    for dialect in [
        None,
        Some(Dialect::Iec61131_3Ed2),
        Some(Dialect::Iec61131_3Ed3),
    ] {
        let options = CompilerOptions::from_selection(Profile::TwinCat, dialect);
        let codes = analysis_codes(&program, &options);
        assert!(codes.is_empty(), "{dialect:?}: {codes:?}");
    }
    for profile in [Profile::Iec61131_3Ed2, Profile::Iec61131_3Ed3] {
        assert_eq!(
            analysis_codes(&program, &CompilerOptions::from_profile(profile)),
            [code(Problem::FunctionCallUndeclared)],
            "{profile}"
        );
    }
}

/// The argument's type selects the implementation: a subrange by its base
/// type, a declared elementary type by that type, an untyped integer literal
/// as a `DINT` or, beyond `DINT`'s range, a `LINT`, and an untyped real
/// literal as an `LREAL`.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_031)]
fn analyze_when_to_string_then_argument_type_selects_implementation() {
    let program = to_string_program(
        "u : UINT; c : Count; a : Alias; b : BOOL; t : TIME; d : DT;",
        &[
            "u",
            "c",
            "a",
            "b",
            "t",
            "d",
            "342",
            "-5",
            "3000000000",
            "1.5",
            "REAL#1.5",
        ],
    );
    assert_eq!(
        called_functions(&program, &twincat()),
        [
            "UINT_TO_STRING",
            "UINT_TO_STRING",
            "WORD_TO_STRING",
            "BOOL_TO_STRING",
            "TIME_TO_STRING",
            "DT_TO_STRING",
            "DINT_TO_STRING",
            "DINT_TO_STRING",
            "LINT_TO_STRING",
            "LREAL_TO_STRING",
            "REAL_TO_STRING",
        ]
    );
}

/// An argument never converts to find a match: no implementation takes a
/// `STRING` or an enumeration, so the call is the overload's problem.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_032)]
fn analyze_when_to_string_of_type_with_no_implementation_then_p4144() {
    let program = "TYPE Color : (Red, Green); END_TYPE
PROGRAM main
VAR s, text : STRING; c : Color; END_VAR
s := TO_STRING(text);
s := TO_STRING(c);
END_PROGRAM";
    assert_eq!(
        analysis_codes(program, &twincat()),
        [
            code(Problem::OverloadNoImplementation),
            code(Problem::OverloadNoImplementation)
        ]
    );
}

/// A program's own function with an overload's name is a duplicate.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_033)]
fn analyze_when_program_declares_to_string_then_p4016() {
    let program =
        "FUNCTION TO_STRING : STRING VAR_INPUT IN : INT; END_VAR TO_STRING := ''; END_FUNCTION";
    assert_eq!(
        analysis_codes(program, &twincat()),
        [code(Problem::FunctionDeclNameDuplicated)]
    );
    // An IEC base set has no such overload, so the program may declare it.
    assert!(analysis_codes(program, &CompilerOptions::default()).is_empty());
}

/// A call of an overload takes its input by position.
#[spec_test_macro::spec_test(REQ_BSD_analyzer_034)]
fn analyze_when_to_string_names_its_input_then_p4023() {
    let program = to_string_program("n : INT;", &["IN := n"]);
    assert_eq!(
        analysis_codes(&program, &twincat()),
        [code(Problem::FunctionCallNamedArgUndeclared)]
    );
}

/// An argument that has no type because a declaration it reads did not
/// resolve is that declaration's problem, not the overload's.
#[test]
fn analyze_when_to_string_of_member_of_unresolved_type_then_no_p4144() {
    let program = "TYPE Result : STRUCT text : Missing; n : UINT; END_STRUCT; END_TYPE
PROGRAM main
VAR s : STRING; r : Result; END_VAR
s := TO_STRING(r.n);
END_PROGRAM";
    let codes = analysis_codes(program, &twincat());
    assert!(
        !codes.contains(&code(Problem::OverloadNoImplementation)),
        "{codes:?}"
    );
    assert!(!codes.is_empty());
}

/// A call written as a statement selects its implementation as one in an
/// expression does.
#[test]
fn analyze_when_to_string_called_as_statement_then_implementation_selected() {
    let program = "PROGRAM main VAR n : INT; END_VAR TO_STRING(n); END_PROGRAM";
    assert_eq!(called_functions(program, &twincat()), ["INT_TO_STRING"]);
}
