//! Spec conformance tests for TwinCAT `REFERENCE TO` support (analyzer-owned
//! requirements).
//!
//! Each test is annotated with `#[spec_test(REQ_RTO_analyzer_NNN)]`, which adds
//! `#[test]` and references a build-script-generated constant so the test fails
//! to compile if the requirement is removed from the spec. The
//! `all_spec_requirements_have_tests` meta-test asserts every analyzer-owned
//! requirement has a test here.
//!
//! See `specs/design/reference-to-twincat.md`.

use ironplc_dsl::common::{
    ConstantKind, FunctionBlockBodyKind, InitialValueAssignmentKind, Library, LibraryElementKind,
    TypeName,
};
use ironplc_dsl::core::FileId;
use ironplc_dsl::textual::{Assignment, ExprKind, StmtKind};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

use crate::stages::analyze;

#[test]
fn all_spec_requirements_have_tests() {
    assert!(
        crate::spec_requirements::UNTESTED.is_empty(),
        "Requirements in spec with no conformance test: {:?}",
        crate::spec_requirements::UNTESTED
    );
}

fn reference_to_options() -> CompilerOptions {
    CompilerOptions {
        allow_reference_to: true,
        ..CompilerOptions::default()
    }
}

/// Analyze a program and return the set of problem codes it produced.
fn analyze_codes(program: &str, options: &CompilerOptions) -> Vec<String> {
    let library = parse_program(program, &FileId::default(), options).unwrap();
    let (_library, context) = analyze(&[&library], options).unwrap();
    context
        .diagnostics()
        .iter()
        .map(|d| d.code.clone())
        .collect()
}

/// REQ-RTO-analyzer-300: `REFERENCE TO T` resolves to a reference type — a
/// `REFERENCE TO` variable can be bound and dereferenced without any
/// "deref requires a reference type" (P2031) diagnostic, proving it resolved to
/// `SemanticType::Reference` (the same path `REF_TO` uses).
#[spec_test(REQ_RTO_analyzer_300)]
fn analyzer_spec_req_rto_300_reference_to_resolves_to_reference_type() {
    let source = "PROGRAM Main
VAR
    x : INT;
    r : REFERENCE TO INT;
    y : INT;
END_VAR
    r REF= x;
    y := r^;
END_PROGRAM";
    let codes = analyze_codes(source, &reference_to_options());
    assert!(codes.is_empty(), "expected clean analysis, got {codes:?}");
}

/// REQ-RTO-analyzer-301: Binding a `REFERENCE TO` variable to a mismatched
/// target type is rejected with P2032, reusing the `REF_TO` compatibility rule.
#[spec_test(REQ_RTO_analyzer_301)]
fn analyzer_spec_req_rto_301_reference_bind_type_mismatch_is_rejected() {
    let source = "PROGRAM Main
VAR
    x : REAL;
    r : REFERENCE TO INT;
END_VAR
    r REF= x;
END_PROGRAM";
    let codes = analyze_codes(source, &reference_to_options());
    assert!(
        codes
            .iter()
            .any(|c| c.as_str() == Problem::ReferenceTypeMismatch.code()),
        "{codes:?}"
    );
}

/// Returns the statements of the (single) PROGRAM in a library.
fn program_statements(lib: &Library) -> Vec<StmtKind> {
    for element in &lib.elements {
        if let LibraryElementKind::ProgramDeclaration(prog) = element {
            let FunctionBlockBodyKind::Statements(stmts) = &prog.body else {
                panic!("program body is not a statement list");
            };
            return stmts.body.clone();
        }
    }
    panic!("no program declaration found");
}

/// Returns the statements of the body of the function block `name`.
fn function_block_statements(lib: &Library, name: &str) -> Vec<StmtKind> {
    lib.elements
        .iter()
        .find_map(|element| match element {
            LibraryElementKind::FunctionBlockDeclaration(block)
                if block.name == TypeName::from(name) =>
            {
                match &block.body {
                    FunctionBlockBodyKind::Statements(statements) => Some(statements.body.clone()),
                    _ => None,
                }
            }
            _ => None,
        })
        .expect("a function block with a statement list")
}

/// REQ-RTO-analyzer-502: The target of a `REF=` binding is not auto-dereferenced
/// — the implicit-dereference transform leaves the binding assignment untouched
/// (`deref` stays false), while a bare `:=` write to the same variable does get
/// the dereferencing store (`deref` becomes true).
#[spec_test(REQ_RTO_analyzer_502)]
fn analyzer_spec_req_rto_502_ref_assign_target_is_not_dereferenced() {
    let source = "PROGRAM Main
VAR
    x : INT;
    r : REFERENCE TO INT;
END_VAR
    r REF= x;
    r := 5;
END_PROGRAM";
    let (library, _) =
        crate::test_helpers::parse_and_resolve_types_with_options(source, &reference_to_options());
    let statements = program_statements(&library);
    let assignments: Vec<&Assignment> = statements
        .iter()
        .filter_map(|s| match s {
            StmtKind::Assignment(a) => Some(a),
            _ => None,
        })
        .collect();
    assert_eq!(assignments.len(), 2, "expected two assignments");
    // `r REF= x` rebinds the reference itself and must not be auto-dereferenced.
    assert!(
        assignments[0].ref_bind,
        "first assignment is a REF= binding"
    );
    assert!(
        !assignments[0].deref,
        "REF= binding target must not be auto-dereferenced"
    );
    // `r := 5` is a bare write and must store through the reference.
    assert!(!assignments[1].ref_bind);
    assert!(
        assignments[1].deref,
        "bare write to a REFERENCE TO variable must be auto-dereferenced"
    );
}

/// REQ-RTO-analyzer-506: the declaration a bare name resolves to decides
/// whether it is dereferenced: an inherited variable, a global, and a list's
/// variable by either of its names are, and a local that hides the global is
/// not.
#[spec_test(REQ_RTO_analyzer_506)]
fn analyzer_spec_req_rto_506_resolved_declaration_decides_dereference() {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let list = crate::test_helpers::global_variable_list(
        "GVL",
        "VAR_GLOBAL rListed : REFERENCE TO INT; END_VAR",
        &options,
    );
    let program = parse_program(
        "
VAR_GLOBAL
    rGlobal : REFERENCE TO INT;
    rHidden : REFERENCE TO INT;
END_VAR
FUNCTION_BLOCK Base
VAR rInherited : REFERENCE TO INT; END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK Derived EXTENDS Base
VAR y : INT; rHidden : INT; END_VAR
y := rInherited;
y := rGlobal;
y := rListed;
y := GVL.rListed;
y := rHidden;
END_FUNCTION_BLOCK",
        &FileId::default(),
        &options,
    )
    .unwrap();

    let (library, context) = analyze(&[&list, &program], &options).unwrap();

    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );
    let values: Vec<bool> = function_block_statements(&library, "Derived")
        .iter()
        .filter_map(|statement| match statement {
            StmtKind::Assignment(node) => Some(matches!(node.value.kind, ExprKind::Deref(_))),
            _ => None,
        })
        .collect();
    assert_eq!(values, [true, true, true, true, false]);
}

/// REQ-RTO-analyzer-505: `__ISVALIDREF` is recognized (and lowered) only when
/// `allow_reference_to` is set. With the flag off it stays an ordinary
/// identifier and the call is reported as an undeclared function.
#[spec_test(REQ_RTO_analyzer_505)]
fn analyzer_spec_req_rto_505_isvalidref_recognized_only_with_flag() {
    // Flag off: __ISVALIDREF is not a builtin, so the call is undeclared.
    let source_off = "PROGRAM Main
VAR
    x : INT;
    b : BOOL;
END_VAR
    b := __ISVALIDREF(x);
END_PROGRAM";
    let codes = analyze_codes(source_off, &CompilerOptions::default());
    assert!(
        codes
            .iter()
            .any(|c| c.as_str() == Problem::FunctionCallUndeclared.code()),
        "without the flag __ISVALIDREF must be an undeclared function, got {codes:?}"
    );

    // Flag on: __ISVALIDREF is lowered to `r <> NULL`, so it is not undeclared.
    let source_on = "PROGRAM Main
VAR
    x : INT;
    r : REFERENCE TO INT;
    b : BOOL;
END_VAR
    r REF= x;
    b := __ISVALIDREF(r);
END_PROGRAM";
    let codes = analyze_codes(source_on, &reference_to_options());
    assert!(
        !codes
            .iter()
            .any(|c| c.as_str() == Problem::FunctionCallUndeclared.code()),
        "with the flag __ISVALIDREF must be recognized (lowered), got {codes:?}"
    );
}

// ---------------------------------------------------------------------------
// Compatibility libraries (analyzer-owned requirements): an activated library
// is an additional `Library` merged ahead of user source, so its declarations
// resolve exactly like user source under their exact vendor names.
//
// See `specs/design/compatibility-libraries.md`.
// ---------------------------------------------------------------------------

/// Options that let a top-level `VAR_GLOBAL` constant provide `PI` and let a
/// `VAR` initializer be a constant expression (e.g. `PI/180.0`).
fn library_options() -> CompilerOptions {
    CompilerOptions {
        allow_top_level_var_global: true,
        allow_constant_initializer_expressions: true,
        ..CompilerOptions::default()
    }
}

/// The `Tc2_System`-style compatibility library providing the global `PI`.
fn pi_library(options: &CompilerOptions) -> Library {
    parse_program(
        "VAR_GLOBAL CONSTANT PI : LREAL := 3.14159265358979; END_VAR",
        &FileId::default(),
        options,
    )
    .unwrap()
}

/// The folded `LREAL` initializer value of `var_name` in `fb_name`, if it
/// reduced to a real literal.
fn folded_lreal(library: &Library, fb_name: &str, var_name: &str) -> Option<f64> {
    for element in &library.elements {
        let LibraryElementKind::FunctionBlockDeclaration(fb) = element else {
            continue;
        };
        if fb.name.to_string() != fb_name {
            continue;
        }
        for var in &fb.variables {
            let is_match = var
                .identifier
                .symbolic_id()
                .is_some_and(|id| id.original() == var_name);
            if !is_match {
                continue;
            }
            if let InitialValueAssignmentKind::Simple(simple) = &var.initializer {
                if let Some(ConstantKind::RealLiteral(real)) = &simple.initial_value {
                    return Some(real.value);
                }
            }
        }
    }
    None
}

/// REQ-CL-analyzer-001: A compatibility library is dormant by default — its
/// declarations are in scope only when the library is activated.
#[spec_test(REQ_CL_analyzer_001)]
fn analyzer_spec_req_cl_001_library_dormant_until_activated() {
    let options = library_options();
    let user = parse_program(
        "FUNCTION_BLOCK FB_Example VAR d2r : LREAL := PI/180.0; END_VAR END_FUNCTION_BLOCK",
        &FileId::default(),
        &options,
    )
    .unwrap();

    // Not activated: PI is not in scope, so the initializer cannot resolve.
    let (_lib, ctx) = analyze(&[&user], &options).unwrap();
    assert!(
        ctx.has_diagnostics(),
        "PI must be undefined when the library is dormant"
    );

    // Activated: injecting the library makes PI resolve cleanly.
    let library = pi_library(&options);
    let (_lib, ctx) = analyze(&[&library, &user], &options).unwrap();
    assert!(
        !ctx.has_diagnostics(),
        "unexpected diagnostics once activated: {:?}",
        ctx.diagnostics()
    );
}

/// REQ-CL-analyzer-002: An activated library's symbols resolve under their exact
/// vendor names (flat), with no compiler-injected namespace qualifier.
#[spec_test(REQ_CL_analyzer_002)]
fn analyzer_spec_req_cl_002_symbols_resolve_flat() {
    let options = library_options();
    let library = pi_library(&options);
    // The source writes the bare, unqualified name `PI` (not `Tc2_System.PI`).
    let user = parse_program(
        "FUNCTION_BLOCK FB_Example VAR half : LREAL := PI/2.0; END_VAR END_FUNCTION_BLOCK",
        &FileId::default(),
        &options,
    )
    .unwrap();
    let (analyzed, ctx) = analyze(&[&library, &user], &options).unwrap();
    assert!(
        !ctx.has_diagnostics(),
        "bare `PI` must resolve flat: {:?}",
        ctx.diagnostics()
    );
    let value = folded_lreal(&analyzed, "FB_Example", "half").unwrap();
    assert!(
        (value - std::f64::consts::PI / 2.0).abs() < 1e-9,
        "flat `PI` did not resolve to the library value, got {value}"
    );
}

/// REQ-CL-analyzer-003: When a math library is active, `PI` resolves as a
/// constant and folds at compile time, so it is usable in a `VAR` initializer.
#[spec_test(REQ_CL_analyzer_003)]
fn analyzer_spec_req_cl_003_pi_folds_in_initializer() {
    let options = library_options();
    let library = pi_library(&options);
    let user = parse_program(
        "FUNCTION_BLOCK FB_Example VAR d2r : LREAL := PI/180.0; END_VAR END_FUNCTION_BLOCK",
        &FileId::default(),
        &options,
    )
    .unwrap();
    let (analyzed, ctx) = analyze(&[&library, &user], &options).unwrap();
    assert!(
        !ctx.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        ctx.diagnostics()
    );
    let value = folded_lreal(&analyzed, "FB_Example", "d2r").unwrap();
    assert!(
        (value - std::f64::consts::PI / 180.0).abs() < 1e-9,
        "PI/180.0 did not fold to the expected value, got {value}"
    );
}

/// REQ-CL-analyzer-004: A declaration in a function, function block or method
/// hides an activated library global of the same name within that unit, as it
/// hides any global (ADR-0051).
#[spec_test(REQ_CL_analyzer_004)]
fn analyzer_spec_req_cl_004_unit_local_hides_library_global() {
    let options = library_options();
    let library = pi_library(&options); // library global PI = 3.14159...
                                        // The FB declares its own local CONSTANT PI, which must win.
    let user = parse_program(
        "FUNCTION_BLOCK FB_Example \
         VAR CONSTANT PI : LREAL := 2.0; END_VAR \
         VAR d2r : LREAL := PI/180.0; END_VAR \
         END_FUNCTION_BLOCK",
        &FileId::default(),
        &options,
    )
    .unwrap();
    let (analyzed, ctx) = analyze(&[&library, &user], &options).unwrap();
    assert!(
        !ctx.has_diagnostics(),
        "a user declaration shadowing a library one must not error: {:?}",
        ctx.diagnostics()
    );
    let value = folded_lreal(&analyzed, "FB_Example", "d2r").unwrap();
    // The local PI (2.0) shadowed the library global (3.14159...).
    assert!(
        (value - 2.0 / 180.0).abs() < 1e-12,
        "expected the local PI (2.0) to shadow the library global, got {value}"
    );
}

/// REQ-CL-analyzer-007: An activated library's declarations merge as ordinary
/// source: a user declaration of the same name in the same scope is a
/// duplicate and is diagnosed as one.
#[spec_test(REQ_CL_analyzer_007)]
fn analyzer_spec_req_cl_007_same_scope_redeclaration_is_duplicate() {
    let options = library_options();
    let library = parse_program(
        "FUNCTION LTRUNC : LREAL VAR_INPUT IN : LREAL; END_VAR LTRUNC := IN; END_FUNCTION",
        &FileId::default(),
        &options,
    )
    .unwrap();
    // The user redeclares the library's function at the same (global) scope.
    let user = parse_program(
        "FUNCTION LTRUNC : LREAL VAR_INPUT IN : LREAL; END_VAR LTRUNC := 123.0; END_FUNCTION",
        &FileId::default(),
        &options,
    )
    .unwrap();
    let (_lib, ctx) = analyze(&[&library, &user], &options).unwrap();
    let codes: Vec<&String> = ctx.diagnostics().iter().map(|d| &d.code).collect();
    assert!(
        codes
            .iter()
            .any(|c| c.as_str() == Problem::FunctionDeclNameDuplicated.code()),
        "a redeclared library function must be a duplicate, got {codes:?}"
    );

    // The same for a global: the user's own PI repeats the library's.
    let library = pi_library(&options);
    let user = parse_program(
        "VAR_GLOBAL CONSTANT PI : LREAL := 3.0; END_VAR",
        &FileId::default(),
        &options,
    )
    .unwrap();
    let (_lib, ctx) = analyze(&[&library, &user], &options).unwrap();
    let codes: Vec<&String> = ctx.diagnostics().iter().map(|d| &d.code).collect();
    assert_eq!(
        codes,
        [Problem::SymbolDeclDuplicated.code()],
        "a redeclared library global must be one duplicate"
    );
}

/// REQ-CL-analyzer-006: Selecting a dialect does not activate any compatibility
/// library; library activation comes only from the activation channels.
#[spec_test(REQ_CL_analyzer_006)]
fn analyzer_spec_req_cl_006_dialect_does_not_activate_library() {
    // The TwinCAT dialect enables top-level VAR_GLOBAL and more, but it must NOT
    // make `PI` resolve on its own — no library has been activated.
    let mut options = CompilerOptions::from_dialect(Dialect::TwinCat);
    options.allow_constant_initializer_expressions = true;
    let user = parse_program(
        "FUNCTION_BLOCK FB_Example VAR d2r : LREAL := PI/180.0; END_VAR END_FUNCTION_BLOCK",
        &FileId::default(),
        &options,
    )
    .unwrap();
    let (_lib, ctx) = analyze(&[&user], &options).unwrap();
    assert!(
        ctx.has_diagnostics(),
        "selecting a dialect must not activate the library"
    );
}

/// REQ-CL-analyzer-008: A library prefix on a type name is accepted only when
/// it names, ignoring case, the library whose source files declare the type;
/// any other prefix is reported.
#[spec_test(REQ_CL_analyzer_008)]
fn analyzer_spec_req_cl_008_type_prefix_names_declaring_library() {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let library_file = FileId::from_string("BROTLib/POUs.st");
    let library = parse_program(
        "FUNCTION_BLOCK FB_Blinker END_FUNCTION_BLOCK TYPE T_Count : INT; END_TYPE",
        &library_file,
        &options,
    )
    .unwrap();
    let mut files = crate::LibraryFiles::new();
    files.insert(library_file, "BROTLib");
    let codes_for = |prefix: &str, type_name: &str| {
        let user = parse_program(
            &format!("PROGRAM main VAR b : {prefix}.{type_name}; END_VAR END_PROGRAM"),
            &FileId::from_string("main.st"),
            &options,
        )
        .unwrap();
        let (_lib, ctx) =
            crate::stages::analyze_with_library_files(&[&library, &user], &files, &options)
                .unwrap();
        ctx.diagnostics()
            .iter()
            .map(|d| d.code.clone())
            .collect::<Vec<_>>()
    };

    // A function block, and an alias of an elementary type.
    for type_name in ["FB_Blinker", "T_Count"] {
        assert!(codes_for("BROTLib", type_name).is_empty());
        assert!(codes_for("brotlib", type_name).is_empty());
        assert_eq!(
            codes_for("Tc2_System", type_name),
            [Problem::QualifiedTypeNameLibraryMismatch.code()]
        );
    }
}

/// REQ-CL-analyzer-009: A library prefix that names the library the file
/// writing it belongs to is reported, even though that library declares the
/// type.
#[spec_test(REQ_CL_analyzer_009)]
fn analyzer_spec_req_cl_009_type_prefix_naming_own_library_reported() {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let library_file = FileId::from_string("BROTLib/POUs.st");
    let library = parse_program(
        "FUNCTION_BLOCK FB_Blinker END_FUNCTION_BLOCK TYPE T_Count : INT; END_TYPE",
        &library_file,
        &options,
    )
    .unwrap();
    let user_file = FileId::from_string("App/main.st");
    let codes_for = |user_library: &str, type_name: &str| {
        let user = parse_program(
            &format!("PROGRAM main VAR b : BROTLib.{type_name}; END_VAR END_PROGRAM"),
            &user_file,
            &options,
        )
        .unwrap();
        let mut files = crate::LibraryFiles::new();
        files.insert(library_file.clone(), "BROTLib");
        files.insert(user_file.clone(), user_library);
        let (_lib, ctx) =
            crate::stages::analyze_with_library_files(&[&library, &user], &files, &options)
                .unwrap();
        ctx.diagnostics()
            .iter()
            .map(|d| d.code.clone())
            .collect::<Vec<_>>()
    };

    // A function block, and an alias of an elementary type.
    for type_name in ["FB_Blinker", "T_Count"] {
        // Written in another project, the prefix names the declaring library.
        assert!(codes_for("App", type_name).is_empty());
        // Written in a file of `BROTLib` itself, it names the file's own library.
        assert_eq!(
            codes_for("BROTLib", type_name),
            [Problem::QualifiedTypeNameOwnLibrary.code()]
        );
    }
}

/// The project `BROTLib` a prefixed call names: a function, and a function
/// block whose method has the function's name.
const BROT_FUNCTIONS: &str = "
FUNCTION Blinks : LREAL
VAR_INPUT a : LREAL; END_VAR
Blinks := a;
END_FUNCTION
FUNCTION_BLOCK FB_Blinker
METHOD Blinks : LREAL
VAR_INPUT a : LREAL; END_VAR
Blinks := a;
END_METHOD
END_FUNCTION_BLOCK";

/// The codes analyzing `main` reports, with `BROT_FUNCTIONS` in the project
/// `BROTLib` and `main` in the project `user_library`.
fn prefixed_call_codes(user_library: &str, main: &str) -> Vec<String> {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let library_file = FileId::from_string("BROTLib/POUs.st");
    let library = parse_program(BROT_FUNCTIONS, &library_file, &options).unwrap();
    let user_file = FileId::from_string("App/main.st");
    let user = parse_program(main, &user_file, &options).unwrap();
    let mut files = crate::LibraryFiles::new();
    files.insert(library_file, "BROTLib");
    files.insert(user_file, user_library);
    let (_lib, ctx) =
        crate::stages::analyze_with_library_files(&[&library, &user], &files, &options).unwrap();
    ctx.diagnostics()
        .iter()
        .map(|d| d.code.clone())
        .collect::<Vec<_>>()
}

/// REQ-CL-analyzer-010: `Lib.F(args)` is a call of the function `F` when
/// nothing in scope declares `Lib`; a variable, instance, type, function block
/// or program named `Lib` keeps the call a method call.
#[spec_test(REQ_CL_analyzer_010)]
fn analyzer_spec_req_cl_010_prefixed_call_is_function_call_when_prefix_not_in_scope() {
    // Nothing in scope is named `BROTLib`: a call of the function `Blinks`.
    assert!(prefixed_call_codes(
        "App",
        "PROGRAM main VAR x : LREAL; END_VAR x := BROTLib.Blinks(1.0); END_PROGRAM"
    )
    .is_empty());
    // An instance named `BROTLib`: a call of its method `Blinks`, which is
    // also accepted, so its prefix is never checked.
    assert!(prefixed_call_codes(
        "App",
        "PROGRAM main VAR x : LREAL; BROTLib : FB_Blinker; END_VAR x := BROTLib.Blinks(1.0); END_PROGRAM"
    )
    .is_empty());
    // A function block type named like the prefix: no instance, so the call
    // is a method call that names no variable.
    assert_eq!(
        prefixed_call_codes(
            "App",
            "PROGRAM main VAR x : LREAL; END_VAR x := FB_Blinker.Blinks(1.0); END_PROGRAM"
        ),
        [Problem::FunctionBlockNotInScope.code()]
    );
}

/// REQ-CL-analyzer-011: A library prefix on a function call is accepted only
/// when it names, ignoring case, the library that declares the function.
#[spec_test(REQ_CL_analyzer_011)]
fn analyzer_spec_req_cl_011_call_prefix_names_declaring_library() {
    let codes_for = |prefix: &str, function: &str| {
        prefixed_call_codes(
            "App",
            &format!(
                "PROGRAM main VAR x : LREAL; END_VAR x := {prefix}.{function}(1.0); END_PROGRAM"
            ),
        )
    };

    assert!(codes_for("BROTLib", "Blinks").is_empty());
    assert!(codes_for("brotlib", "Blinks").is_empty());
    assert_eq!(
        codes_for("Tc2_Math", "Blinks"),
        [Problem::QualifiedFunctionNameLibraryMismatch.code()]
    );
    // IronPLC provides `ABS` itself; no library declares it.
    assert_eq!(
        codes_for("Tc2_Standard", "ABS"),
        [Problem::QualifiedFunctionNameLibraryMismatch.code()]
    );
}

/// REQ-CL-analyzer-012: A library prefix on a function call that names the
/// library the file writing it belongs to is reported.
#[spec_test(REQ_CL_analyzer_012)]
fn analyzer_spec_req_cl_012_call_prefix_naming_own_library_reported() {
    let main = "PROGRAM main VAR x : LREAL; END_VAR x := BROTLib.Blinks(1.0); END_PROGRAM";

    assert!(prefixed_call_codes("App", main).is_empty());
    assert_eq!(
        prefixed_call_codes("BROTLib", main),
        [Problem::QualifiedFunctionNameOwnLibrary.code()]
    );
}
