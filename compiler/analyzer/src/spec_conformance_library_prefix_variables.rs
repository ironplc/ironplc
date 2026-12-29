//! Spec conformance tests for a library prefix on a global variable
//! (analyzer-owned requirements).
//!
//! The fixture project `BROTLib` declares a constant and a variable, as
//! `Tc2_System` declares `MAX_STRING_LENGTH`.
//!
//! See *A prefix on a global variable* in
//! `specs/design/compatibility-libraries.md`.

use ironplc_dsl::common::*;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

use crate::library_files::LibraryFiles;
use crate::stages::analyze_with_library_files;

/// What the project `BROTLib` declares.
const BROT_GLOBALS: &str = "
VAR_GLOBAL CONSTANT
    MAX_LEN : UDINT := 255;
END_VAR
VAR_GLOBAL
    blinks : DINT;
END_VAR";

/// The library and the problem codes of analyzing `main`, with
/// `BROT_GLOBALS` in the project `BROTLib` and `main` in the project
/// `user_library`.
fn analyze_main(
    user_library: &str,
    main: &str,
    options: &CompilerOptions,
) -> (Option<Library>, Vec<String>) {
    let library_file = FileId::from_string("BROTLib/GVL.st");
    let library = parse_program(BROT_GLOBALS, &library_file, options).unwrap();
    let user_file = FileId::from_string("App/main.st");
    let user = parse_program(main, &user_file, options).unwrap();
    let mut files = LibraryFiles::new();
    files.insert(library_file, "BROTLib");
    files.insert(user_file, user_library);
    match analyze_with_library_files(&[&library, &user], &files, options) {
        Ok((library, context)) => {
            let codes = context.diagnostics().iter().map(|d| d.code.clone());
            (Some(library), codes.collect())
        }
        Err(diagnostics) => (None, diagnostics.into_iter().map(|d| d.code).collect()),
    }
}

/// The problem codes of analyzing `main` in the project `App` under the
/// TwinCAT dialect.
fn codes_of(main: &str) -> Vec<String> {
    analyze_main(
        "App",
        main,
        &CompilerOptions::from_dialect(Dialect::TwinCat),
    )
    .1
}

/// The length the string variable `name` of the program `main` has.
fn string_length(library: &Library, name: &str) -> Option<u128> {
    library.elements.iter().find_map(|element| {
        let LibraryElementKind::ProgramDeclaration(program) = element else {
            return None;
        };
        let decl = program.variables.iter().find(|decl| {
            decl.identifier
                .symbolic_id()
                .map(|id| id.original().as_str())
                == Some(name)
        })?;
        let InitialValueAssignmentKind::String(string) = &decl.initializer else {
            return None;
        };
        string
            .length
            .as_ref()?
            .as_integer()
            .map(|length| length.value)
    })
}

/// REQ-CL-analyzer-019: `Lib.C` is the global variable `C` with a library
/// prefix wherever a global variable may be written, when nothing in scope
/// declares `Lib`; otherwise it keeps its meaning.
#[spec_test(REQ_CL_analyzer_019)]
fn analyzer_spec_req_cl_019_prefixed_global_resolves_where_a_global_may_be_written() {
    for main in [
        // The length of a string.
        "PROGRAM main VAR s : STRING(BROTLib.MAX_LEN); END_VAR END_PROGRAM",
        // A bound of an array.
        "PROGRAM main VAR a : ARRAY[0..BROTLib.MAX_LEN] OF INT; END_VAR END_PROGRAM",
        // An initializer.
        "PROGRAM main VAR n : UDINT := BROTLib.MAX_LEN; END_VAR END_PROGRAM",
        // An expression, and the target of an assignment.
        "PROGRAM main VAR n : UDINT; END_VAR n := BROTLib.MAX_LEN; BROTLib.blinks := 2; END_PROGRAM",
    ] {
        assert!(codes_of(main).is_empty(), "{main}: {:?}", codes_of(main));
    }

    // A variable named `BROTLib` keeps `BROTLib.MAX_LEN` a field of it.
    assert!(codes_of(
        "TYPE T_Brot : STRUCT MAX_LEN : UDINT; END_STRUCT; END_TYPE
         PROGRAM main VAR BROTLib : T_Brot; n : UDINT; END_VAR n := BROTLib.MAX_LEN; END_PROGRAM"
    )
    .is_empty());
    // Before a name that no global variable has, `BROTLib` is a variable
    // that is not declared.
    assert_eq!(
        codes_of("PROGRAM main VAR n : UDINT; END_VAR n := BROTLib.nothing; END_PROGRAM"),
        [Problem::VariableUndefined.code()]
    );
}

/// REQ-CL-analyzer-020: A prefixed constant has its value where the
/// unprefixed constant has it; as the length of a string it is a constant and
/// needs `--allow-constant-type-params` alone.
#[spec_test(REQ_CL_analyzer_020)]
fn analyzer_spec_req_cl_020_prefixed_constant_as_string_length_is_a_constant() {
    let options = CompilerOptions {
        allow_qualified_names: true,
        allow_constant_type_params: true,
        allow_top_level_var_global: true,
        allow_string_length_expression: false,
        ..CompilerOptions::default()
    };
    let (library, codes) = analyze_main(
        "App",
        "PROGRAM main VAR s : STRING[BROTLib.MAX_LEN]; END_VAR END_PROGRAM",
        &options,
    );

    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(string_length(&library.unwrap(), "s"), Some(255));
}

/// REQ-CL-analyzer-021: A library prefix on a global variable is accepted
/// only when it names, ignoring case, the library that declares the variable.
#[spec_test(REQ_CL_analyzer_021)]
fn analyzer_spec_req_cl_021_variable_prefix_names_declaring_library() {
    let codes_for = |prefix: &str| {
        codes_of(&format!(
            "PROGRAM main VAR s : STRING({prefix}.MAX_LEN); END_VAR END_PROGRAM"
        ))
    };

    assert!(codes_for("BROTLib").is_empty());
    assert!(codes_for("brotlib").is_empty());
    assert_eq!(
        codes_for("Tc2_System"),
        [Problem::QualifiedVariableNameLibraryMismatch.code()]
    );
    // A global variable that the program's own file declares is in no
    // library.
    assert_eq!(
        codes_of(
            "VAR_GLOBAL CONSTANT LOCAL_LEN : UDINT := 8; END_VAR
             PROGRAM main VAR n : UDINT := BROTLib.LOCAL_LEN; END_VAR END_PROGRAM"
        ),
        [Problem::QualifiedVariableNameLibraryMismatch.code()]
    );
}

/// REQ-CL-analyzer-022: A library prefix on a global variable that names the
/// library the file writing it belongs to is reported.
#[spec_test(REQ_CL_analyzer_022)]
fn analyzer_spec_req_cl_022_variable_prefix_naming_own_library_reported() {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let main = "PROGRAM main VAR n : UDINT; END_VAR n := BROTLib.MAX_LEN; END_PROGRAM";

    assert!(analyze_main("App", main, &options).1.is_empty());
    assert_eq!(
        analyze_main("BROTLib", main, &options).1,
        [Problem::QualifiedVariableNameOwnLibrary.code()]
    );
}

/// REQ-CL-analyzer-023: A library prefix on a global variable without
/// `--allow-qualified-names` is reported.
#[spec_test(REQ_CL_analyzer_023)]
fn analyzer_spec_req_cl_023_variable_prefix_without_flag_reported() {
    let mut options = CompilerOptions::from_dialect(Dialect::TwinCat);
    options.allow_qualified_names = false;
    let main = "PROGRAM main VAR n : UDINT; END_VAR n := BROTLib.MAX_LEN; END_PROGRAM";

    assert_eq!(
        analyze_main("App", main, &options).1,
        [Problem::QualifiedVariableNameNotAllowed.code()]
    );
}
