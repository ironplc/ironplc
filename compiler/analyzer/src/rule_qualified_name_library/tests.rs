//! Tests for `rule_qualified_name_library`. Each program is several
//! source files, some of which belong to a library: `brot.st` to the
//! project `BROTLib`, `math.st` to the library `Tc2_Math`, and `main.st` to
//! none unless a test puts it in one.

use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use rstest::rstest;

use crate::library_files::LibraryFiles;
use crate::stages::resolve_types;
use crate::test_helpers::codes;

/// What `BROTLib` declares.
const BROT: &str = "
TYPE E_Blink : (off, slow); END_TYPE
TYPE T_Count : INT; END_TYPE
FUNCTION_BLOCK FB_Blinker
END_FUNCTION_BLOCK
INTERFACE I_Comm
END_INTERFACE
FUNCTION Blinks : LREAL
VAR_INPUT a : LREAL; END_VAR
Blinks := a;
END_FUNCTION";

/// What `Tc2_Math` declares: no types, as the bundled library.
const MATH: &str = "FUNCTION LMOD : LREAL LMOD := 0.0; END_FUNCTION";

/// What the user's own source, in no library, declares.
const OWN: &str = "TYPE E_Own : (a, b); END_TYPE FUNCTION OwnF : LREAL OwnF := 1.0; END_FUNCTION";

fn options() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// The diagnostics the rule reports for `main`, analyzed with the files
/// above.
fn diagnostics_of(main: &str) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    diagnostics_in(None, main)
}

/// As [`diagnostics_of`], with `main.st` belonging to the library or
/// project `library`.
fn diagnostics_in(library: Option<&str>, main: &str) -> Vec<ironplc_dsl::diagnostic::Diagnostic> {
    let sources: Vec<_> = [
        ("brot.st", BROT),
        ("math.st", MATH),
        ("own.st", OWN),
        ("main.st", main),
    ]
    .iter()
    .map(|(file, text)| parse_program(text, &FileId::from_string(file), &options()).unwrap())
    .collect();
    let mut files = LibraryFiles::new();
    files.insert(FileId::from_string("brot.st"), "BROTLib");
    files.insert(FileId::from_string("math.st"), "Tc2_Math");
    // The project `Renamer` references `Tc2_Math` by the namespace `M`.
    files.insert_reference("Renamer", "Tc2_Math", Some("M"));
    if let Some(library) = library {
        files.insert(FileId::from_string("main.st"), library);
    }

    let inputs: Vec<_> = sources.iter().collect();
    let (library, context) = resolve_types(&inputs, &options()).unwrap();
    let context = context.with_library_files(files);
    super::apply(&library, &context, &options())
        .err()
        .unwrap_or_default()
}

fn codes_of(main: &str) -> Vec<String> {
    diagnostics_of(main)
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

/// A program declaring the variable `declaration`.
fn in_variable(declaration: &str) -> String {
    format!("PROGRAM main VAR {declaration} END_VAR END_PROGRAM")
}

#[rstest]
#[case::variable_type(in_variable("mode : BROTLib.E_Blink;"))]
#[case::prefix_in_other_case(in_variable("mode : brotlib.E_Blink;"))]
#[case::function_block_instance(in_variable("fb : BROTLib.FB_Blinker;"))]
#[case::dotted_initial_value(in_variable("mode : E_Blink := BROTLib.E_Blink.slow;"))]
#[case::dotted_case_label(
    "PROGRAM main VAR mode : E_Blink; END_VAR CASE mode OF BROTLib.E_Blink.off: ; END_CASE; END_PROGRAM".to_string()
)]
#[case::dotted_expression(
    "PROGRAM main VAR mode : E_Blink; END_VAR mode := BROTLib.E_Blink.slow; END_PROGRAM".to_string()
)]
#[case::extends("FUNCTION_BLOCK FB_Mine EXTENDS BROTLib.FB_Blinker END_FUNCTION_BLOCK".to_string())]
#[case::implements("FUNCTION_BLOCK FB_Mine IMPLEMENTS BROTLib.I_Comm END_FUNCTION_BLOCK".to_string())]
#[case::elementary_alias(in_variable("n : BROTLib.T_Count;"))]
#[case::elementary_alias_with_initial_value(in_variable("n : BROTLib.T_Count := 3;"))]
fn apply_when_prefix_names_declaring_library_then_ok(#[case] main: String) {
    assert_eq!(codes_of(&main), codes(&[]));
}

#[rstest]
#[case::unknown_library(in_variable("mode : Nonsense.E_Blink;"))]
// `Tc2_Math` is a library, but `E_Blink` is not one of its types.
#[case::other_library(in_variable("mode : Tc2_Math.E_Blink;"))]
// IronPLC provides `TON` itself; no library declares it.
#[case::type_ironplc_provides(in_variable("t : Tc2_Standard.CTU_DINT;"))]
// `E_Own` is declared by a source in no library.
#[case::type_in_no_library(in_variable("e : Main.E_Own;"))]
#[case::dotted_value_of_other_library(in_variable("mode : E_Blink := Tc2_Math.E_Blink.slow;"))]
#[case::dotted_expression_of_other_library(
    "PROGRAM main VAR mode : E_Blink; END_VAR mode := Tc2_Math.E_Blink.slow; END_PROGRAM".to_string()
)]
#[case::extends_unknown_library(
    "FUNCTION_BLOCK FB_Mine EXTENDS Nonsense.FB_Blinker END_FUNCTION_BLOCK".to_string()
)]
#[case::implements_unknown_library(
    "FUNCTION_BLOCK FB_Mine IMPLEMENTS Nonsense.I_Comm END_FUNCTION_BLOCK".to_string()
)]
// An alias of an elementary type, wherever a declaration names it.
#[case::elementary_alias_unknown_library(in_variable("n : Nonsense.T_Count;"))]
#[case::elementary_alias_other_library(in_variable("n : Tc2_Math.T_Count;"))]
#[case::elementary_alias_with_initial_value(in_variable("n : Nonsense.T_Count := 3;"))]
#[case::elementary_alias_input(
    "FUNCTION_BLOCK FB_Mine VAR_INPUT n : Nonsense.T_Count; END_VAR END_FUNCTION_BLOCK".to_string()
)]
#[case::elementary_alias_structure_member(
    "TYPE S_Mine : STRUCT n : Nonsense.T_Count; END_STRUCT; END_TYPE".to_string()
)]
#[case::elementary_alias_type_declaration("TYPE T_Mine : Nonsense.T_Count; END_TYPE".to_string())]
fn apply_when_prefix_names_other_or_no_library_then_mismatch(#[case] main: String) {
    assert_eq!(
        codes_of(&main),
        codes(&[Problem::QualifiedTypeNameLibraryMismatch])
    );
}

// A type nothing declares is reported by the rules that resolve type names.
#[test]
fn apply_when_prefixed_type_not_declared_then_ok() {
    assert_eq!(codes_of(&in_variable("x : Nonsense.FB_Nope;")), codes(&[]));
}

#[test]
fn apply_when_prefix_names_other_library_then_label_on_prefix_and_names_declaring_library() {
    let diagnostics = diagnostics_of(&in_variable("mode : Tc2_Math.E_Blink;"));

    assert_eq!(diagnostics.len(), 1);
    let main = in_variable("mode : Tc2_Math.E_Blink;");
    let location = &diagnostics[0].primary.location;
    assert_eq!(&main[location.start..location.end], "Tc2_Math");
    assert!(
        format!("{diagnostics:?}").contains("BROTLib"),
        "the diagnostic must name the declaring library: {diagnostics:?}"
    );
}

fn codes_in(library: &str, main: &str) -> Vec<String> {
    diagnostics_in(Some(library), main)
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

#[rstest]
// The project `App` writes its own name before a type it declares.
#[case::own_project(
    "App",
    "TYPE E_App : (a, b); END_TYPE PROGRAM main VAR e : App.E_App; END_VAR END_PROGRAM"
)]
#[case::own_project_in_other_case(
    "App",
    "TYPE E_App : (a, b); END_TYPE PROGRAM main VAR e : app.E_App; END_VAR END_PROGRAM"
)]
// Another file of `BROTLib` writes `BROTLib` before a type `brot.st` declares.
#[case::other_file_of_own_library("BROTLib", &in_variable("mode : BROTLib.E_Blink;"))]
#[case::own_library_dotted_value("BROTLib", &in_variable("mode : E_Blink := BROTLib.E_Blink.slow;"))]
#[case::own_library_elementary_alias("BROTLib", &in_variable("n : BROTLib.T_Count;"))]
fn apply_when_prefix_names_files_own_library_then_own_library(
    #[case] library: &str,
    #[case] main: &str,
) {
    assert_eq!(
        codes_in(library, main),
        codes(&[Problem::QualifiedTypeNameOwnLibrary])
    );
}

// A project may still name another project it uses.
#[test]
fn apply_when_project_prefixes_type_of_other_project_then_ok() {
    assert_eq!(
        codes_in("App", &in_variable("mode : BROTLib.E_Blink;")),
        codes(&[])
    );
}

#[test]
fn apply_when_prefix_names_own_library_then_label_on_prefix() {
    let main = in_variable("mode : BROTLib.E_Blink;");
    let diagnostics = diagnostics_in(Some("BROTLib"), &main);

    assert_eq!(diagnostics.len(), 1);
    let location = &diagnostics[0].primary.location;
    assert_eq!(&main[location.start..location.end], "BROTLib");
}

/// A program assigning the value of `call`.
fn in_call(call: &str) -> String {
    format!("PROGRAM main VAR x : LREAL; END_VAR x := {call}; END_PROGRAM")
}

#[rstest]
#[case::project_function(in_call("BROTLib.Blinks(1.0)"))]
#[case::prefix_in_other_case(in_call("brotlib.Blinks(a := 1.0)"))]
#[case::library_function(in_call("Tc2_Math.LMOD()"))]
#[case::argument_of_prefixed_call(in_call("BROTLib.Blinks(Tc2_Math.LMOD())"))]
#[case::argument_of_unprefixed_call(in_call("Blinks(BROTLib.Blinks(1.0))"))]
fn apply_when_call_prefix_names_declaring_library_then_ok(#[case] main: String) {
    assert_eq!(codes_of(&main), codes(&[]));
}

#[rstest]
#[case::unknown_library(in_call("Nonsense.Blinks(1.0)"))]
// `Tc2_Math` is a library, but `Blinks` is not one of its functions.
#[case::other_library(in_call("Tc2_Math.Blinks(1.0)"))]
// IronPLC provides `ABS` itself; no library declares it.
#[case::function_ironplc_provides(in_call("Tc2_Standard.ABS(1.0)"))]
// `OwnF` is declared by a source in no library.
#[case::function_in_no_library(in_call("Other.OwnF()"))]
#[case::argument_of_prefixed_call(in_call("BROTLib.Blinks(Nonsense.LMOD())"))]
fn apply_when_call_prefix_names_other_or_no_library_then_mismatch(#[case] main: String) {
    assert_eq!(
        codes_of(&main),
        codes(&[Problem::QualifiedFunctionNameLibraryMismatch])
    );
}

// A call of a function nothing declares stays a method call, which the rules
// for method calls report.
#[test]
fn apply_when_prefixed_function_not_declared_then_ok() {
    assert_eq!(codes_of(&in_call("Nonsense.Nope(1.0)")), codes(&[]));
}

// A variable in scope named like a library keeps the call a method call on
// that variable: TwinCAT looks for a variable before a library namespace.
#[test]
fn apply_when_prefix_is_a_variable_in_scope_then_not_checked() {
    let main = "PROGRAM main VAR x : LREAL; Tc2_Math : FB_Blinker; END_VAR x := Tc2_Math.Blinks(1.0); END_PROGRAM";
    assert_eq!(codes_of(main), codes(&[]));
}

#[test]
fn apply_when_call_prefix_names_other_library_then_label_on_prefix_and_names_declaring_library() {
    let main = in_call("Tc2_Math.Blinks(1.0)");
    let diagnostics = diagnostics_of(&main);

    assert_eq!(diagnostics.len(), 1);
    let location = &diagnostics[0].primary.location;
    assert_eq!(&main[location.start..location.end], "Tc2_Math");
    assert!(
        format!("{diagnostics:?}").contains("BROTLib"),
        "the diagnostic must name the declaring library: {diagnostics:?}"
    );
}

#[rstest]
// The project `App` writes its own name before a function it declares.
#[case::own_project(
    "App",
    "FUNCTION AppF : LREAL AppF := 1.0; END_FUNCTION PROGRAM main VAR x : LREAL; END_VAR x := App.AppF(); END_PROGRAM"
)]
// Another file of `BROTLib` writes `BROTLib` before a function `brot.st` declares.
#[case::other_file_of_own_library("BROTLib", &in_call("BROTLib.Blinks(1.0)"))]
fn apply_when_call_prefix_names_files_own_library_then_own_library(
    #[case] library: &str,
    #[case] main: &str,
) {
    assert_eq!(
        codes_in(library, main),
        codes(&[Problem::QualifiedFunctionNameOwnLibrary])
    );
}

// A project may still name another project it uses.
#[test]
fn apply_when_project_prefixes_function_of_other_project_then_ok() {
    assert_eq!(codes_in("App", &in_call("BROTLib.Blinks(1.0)")), codes(&[]));
}

// A project that references `Tc2_Math` as `M` writes `M` before its functions.
#[test]
fn apply_when_call_prefix_is_namespace_of_reference_then_ok() {
    assert_eq!(codes_in("Renamer", &in_call("M.LMOD()")), codes(&[]));
}

#[test]
fn apply_when_call_prefix_is_name_of_library_referenced_by_namespace_then_mismatch() {
    assert_eq!(
        codes_in("Renamer", &in_call("Tc2_Math.LMOD()")),
        codes(&[Problem::QualifiedFunctionNameLibraryMismatch])
    );
}

// The namespace belongs to the project that gives it.
#[test]
fn apply_when_call_prefix_is_namespace_of_another_project_then_mismatch() {
    assert_eq!(
        codes_in("App", &in_call("M.LMOD()")),
        codes(&[Problem::QualifiedFunctionNameLibraryMismatch])
    );
}
