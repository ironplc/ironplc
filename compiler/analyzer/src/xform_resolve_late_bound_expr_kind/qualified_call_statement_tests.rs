//! Tests of what a call statement written with a library prefix,
//! `Lib.F(args);`, is: the call of the function `F`, or a method call on
//! an instance named `Lib` (REQ-CL-analyzer-014), and of the flags that
//! gate the call (REQ-CL-analyzer-015).
//!
//! The project `BROTLib` declares the functions, and `main` is in the
//! project `App` unless a test puts it in `BROTLib`.

use ironplc_dsl::common::*;
use ironplc_dsl::core::{FileId, Id};
use ironplc_dsl::textual::*;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

use crate::stages::analyze_with_library_files;
use crate::LibraryFiles;

/// The functions `BROTLib` declares: one a program calls, and one called by
/// nothing. Standard syntax, so it parses under every dialect.
const BROT_FUNCTIONS: &str = "
FUNCTION Blinks : BOOL
VAR_INPUT a : LREAL; END_VAR
Blinks := a > 0.0;
END_FUNCTION
FUNCTION Unused : BOOL
Unused := TRUE;
END_FUNCTION";

/// A function block of `BROTLib` whose method has the function's name.
const BROT_BLINKER: &str = "
FUNCTION_BLOCK FB_Blinker
METHOD Blinks : BOOL
VAR_INPUT a : LREAL; END_VAR
Blinks := TRUE;
END_METHOD
END_FUNCTION_BLOCK";

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// Analyzes what `BROTLib` declares and `main` in `project` under
/// `options`. `BROT_BLINKER` is left out where `options` do not allow
/// methods (`--allow-fb-inheritance` enables the OOP keywords).
fn analyze(
    project: &str,
    main: &str,
    options: &CompilerOptions,
) -> Result<(Library, crate::semantic_context::SemanticContext), Vec<String>> {
    let brot_file = FileId::from_string("BROTLib/POUs.st");
    let brot = if options.allow_fb_inheritance {
        format!("{BROT_FUNCTIONS}\n{BROT_BLINKER}")
    } else {
        BROT_FUNCTIONS.to_string()
    };
    let brot = parse_program(&brot, &brot_file, options).unwrap();
    let main_file = FileId::from_string("App/main.st");
    let main = parse_program(main, &main_file, options).unwrap();
    let mut files = LibraryFiles::new();
    files.insert(brot_file, "BROTLib");
    files.insert(main_file, project);
    analyze_with_library_files(&[&brot, &main], &files, options)
        .map_err(|diagnostics| diagnostics.into_iter().map(|d| d.code).collect())
}

/// The problem codes analyzing `main` in `project` under `options` reports.
fn codes_in(project: &str, main: &str, options: &CompilerOptions) -> Vec<String> {
    match analyze(project, main, options) {
        Ok((_, context)) => context
            .diagnostics()
            .iter()
            .map(|d| d.code.clone())
            .collect(),
        Err(codes) => codes,
    }
}

/// The problem codes analyzing `main` in `App` under TwinCAT reports.
fn codes(main: &str) -> Vec<String> {
    codes_in("App", main, &twincat())
}

/// Each statement of the program `main`, analyzed in `App` under TwinCAT:
/// the function a statement calls with its prefix, or the method it calls.
fn statements(main: &str) -> Vec<String> {
    let (library, _) = analyze("App", main, &twincat()).unwrap();
    let program = library
        .elements
        .iter()
        .find_map(|element| match element {
            LibraryElementKind::ProgramDeclaration(program) if program.name == Id::from("main") => {
                Some(program)
            }
            _ => None,
        })
        .unwrap();
    let FunctionBlockBodyKind::Statements(body) = &program.body else {
        panic!("main has statements");
    };
    body.body
        .iter()
        .map(|stmt| match stmt {
            StmtKind::FunctionCall(stmt) => match &stmt.call.qualifier {
                Some(prefix) => format!("function {prefix}.{}", stmt.call.name),
                None => format!("function {}", stmt.call.name),
            },
            StmtKind::MethodCall(call) => format!("method {}", call.method),
            other => format!("{other:?}"),
        })
        .collect()
}

#[spec_test(REQ_CL_analyzer_014)]
fn apply_when_statement_prefix_not_in_scope_then_prefixed_function_call() {
    let statements = statements(
        "PROGRAM main
BROTLib.Blinks(1.0);
brotlib.Blinks(a := 1.0);
END_PROGRAM",
    );

    assert_eq!(
        statements,
        ["function BROTLib.Blinks", "function brotlib.Blinks"]
    );
}

#[spec_test(REQ_CL_analyzer_014)]
fn apply_when_statement_prefix_is_instance_then_method_call() {
    let main = "PROGRAM main
VAR BROTLib : FB_Blinker; END_VAR
BROTLib.Blinks(1.0);
END_PROGRAM";

    assert_eq!(statements(main), ["method Blinks"]);
    assert!(codes(main).is_empty());
}

// A variable that is not an instance still hides the library: the statement
// stays a method call, which names no function block instance.
#[spec_test(REQ_CL_analyzer_014)]
fn apply_when_statement_prefix_is_other_variable_then_p4012() {
    let main = "PROGRAM main
VAR BROTLib : BOOL; END_VAR
BROTLib.Blinks(1.0);
END_PROGRAM";

    assert_eq!(codes(main), [Problem::FunctionBlockNotInScope.code()]);
}

// A name that is no function is not a library function call either.
#[spec_test(REQ_CL_analyzer_014)]
fn apply_when_statement_names_no_function_then_p4012() {
    let main = "PROGRAM main
BROTLib.Nope(1.0);
END_PROGRAM";

    assert_eq!(codes(main), [Problem::FunctionBlockNotInScope.code()]);
}

#[spec_test(REQ_CL_analyzer_014)]
fn analyze_when_statement_prefix_names_other_library_then_p2048() {
    for main in [
        "PROGRAM main Nonsense.Blinks(1.0); END_PROGRAM",
        // IronPLC provides `ABS` itself; no library declares it.
        "PROGRAM main Tc2_Standard.ABS(1.0); END_PROGRAM",
    ] {
        assert_eq!(
            codes(main),
            [Problem::QualifiedFunctionNameLibraryMismatch.code()],
            "{main}"
        );
    }
}

#[spec_test(REQ_CL_analyzer_014)]
fn analyze_when_statement_prefix_names_own_project_then_p2049() {
    let main = "PROGRAM main BROTLib.Blinks(1.0); END_PROGRAM";

    assert_eq!(
        codes_in("BROTLib", main, &twincat()),
        [Problem::QualifiedFunctionNameOwnLibrary.code()]
    );
}

#[spec_test(REQ_CL_analyzer_014)]
fn analyze_when_function_called_only_by_prefixed_statement_then_reachable() {
    let (_, context) = analyze(
        "App",
        "PROGRAM main BROTLib.Blinks(1.0); END_PROGRAM",
        &twincat(),
    )
    .unwrap();

    assert!(context.reachable().contains(&Id::from("Blinks")));
    assert!(!context.reachable().contains(&Id::from("Unused")));
}

#[spec_test(REQ_CL_analyzer_015)]
fn analyze_when_neither_flag_then_p4113_and_p4111() {
    let main = "PROGRAM main BROTLib.Blinks(1.0); END_PROGRAM";

    let mut codes = codes_in("App", main, &CompilerOptions::default());
    codes.sort();

    assert_eq!(
        codes,
        [
            Problem::QualifiedFunctionNameNotAllowed.code(),
            Problem::FunctionCallStatementNotAllowed.code(),
        ]
    );
}

#[spec_test(REQ_CL_analyzer_015)]
fn analyze_when_only_qualified_names_flag_then_p4113() {
    let options = CompilerOptions {
        allow_qualified_names: true,
        ..CompilerOptions::default()
    };
    let main = "PROGRAM main BROTLib.Blinks(1.0); END_PROGRAM";

    assert_eq!(
        codes_in("App", main, &options),
        [Problem::FunctionCallStatementNotAllowed.code()]
    );
}

#[spec_test(REQ_CL_analyzer_015)]
fn analyze_when_only_function_call_statement_flag_then_p4111() {
    let options = CompilerOptions {
        allow_function_call_statement: true,
        ..CompilerOptions::default()
    };
    let main = "PROGRAM main BROTLib.Blinks(1.0); END_PROGRAM";

    assert_eq!(
        codes_in("App", main, &options),
        [Problem::QualifiedFunctionNameNotAllowed.code()]
    );
}
