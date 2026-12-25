use super::*;

mod gvl_constants;
mod method_constants;
use ironplc_dsl::core::FileId;
use ironplc_parser::parse_program;
use ironplc_test::cast;

use crate::library_files::LibraryFiles;

/// Applies the pass to a library of one project.
pub(super) fn apply(
    lib: Library,
    options: &CompilerOptions,
) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>> {
    let bare_names = BareNames::of_library(
        &lib,
        &LibraryFiles::default(),
        options.policy_library_global_conflict,
    );
    super::apply(lib, &bare_names, options)
}

fn parse(src: &str) -> Library {
    parse_program(
        src,
        &FileId::default(),
        &ironplc_parser::options::CompilerOptions {
            allow_top_level_var_global: true,
            allow_constant_type_params: true,
            ..Default::default()
        },
    )
    .unwrap()
}

/// Options with the constant-type-params extension enabled, so the
/// transform resolves references instead of rejecting them (P4029).
fn enabled() -> CompilerOptions {
    CompilerOptions {
        allow_constant_type_params: true,
        ..CompilerOptions::default()
    }
}

/// Applies the pass and asserts it resolved everything cleanly, returning
/// the folded library.
fn resolved(lib: Library, options: &CompilerOptions) -> Library {
    let (lib, diagnostics) = apply(lib, options).expect("fold produced a library");
    assert!(
        diagnostics.is_empty(),
        "expected no diagnostics, got {diagnostics:?}"
    );
    lib
}

/// Applies the pass and returns the diagnostics it reported. The folded
/// library still comes back -- the pass is best effort -- so this asserts
/// the `Ok` arm rather than an `Err`.
fn diagnostics_of(lib: Library, options: &CompilerOptions) -> Vec<Diagnostic> {
    apply(lib, options).expect("fold produced a library").1
}

/// Find the first VarDecl with the given name from a POU.
fn find_var_decl<'a>(lib: &'a Library, var_name: &str) -> &'a VarDecl {
    for element in &lib.elements {
        let vars = match element {
            LibraryElementKind::FunctionBlockDeclaration(fb) => &fb.variables,
            LibraryElementKind::FunctionDeclaration(f) => &f.variables,
            LibraryElementKind::ProgramDeclaration(p) => &p.variables,
            _ => continue,
        };
        for var in vars {
            if var.identifier.to_string().eq_ignore_ascii_case(var_name) {
                return var;
            }
        }
    }
    panic!("Variable '{}' not found", var_name);
}

/// Extract the string length from a variable's initializer.
fn get_string_length(var: &VarDecl) -> u128 {
    let s = cast!(&var.initializer, InitialValueAssignmentKind::String);
    let lit = cast!(s.length.as_ref().unwrap(), IntegerRef::Literal);
    lit.value
}

/// Extract array subranges from a variable's initializer.
fn get_array_subranges(var: &VarDecl) -> &[Subrange] {
    let arr = cast!(&var.initializer, InitialValueAssignmentKind::Array);
    let sub = cast!(&arr.spec, ArraySpecificationKind::Inline);
    cast!(&sub.bounds, ArrayBounds::Fixed)
}

fn signed_integer_ref_value(r: &SignedIntegerRef) -> (bool, u128) {
    let si = cast!(r, SignedIntegerRef::Literal);
    (si.is_neg, si.value.value)
}

#[test]
fn apply_when_constant_in_string_length_then_resolves_to_value() {
    let lib = parse(
        "
        VAR_GLOBAL CONSTANT
            STRING_LENGTH : INT := 250;
        END_VAR
        FUNCTION_BLOCK fb1
        VAR_INPUT
            STR : STRING[STRING_LENGTH];
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let lib = resolved(lib, &enabled());
    let var = find_var_decl(&lib, "STR");
    assert_eq!(get_string_length(var), 250);
}

#[test]
fn apply_when_constant_in_array_bounds_then_resolves_to_value() {
    let lib = parse(
        "
        VAR_GLOBAL CONSTANT
            ARRAY_SIZE : INT := 10;
        END_VAR
        FUNCTION_BLOCK fb1
        VAR_INPUT
            ARR : ARRAY[1..ARRAY_SIZE] OF INT;
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let lib = resolved(lib, &enabled());
    let var = find_var_decl(&lib, "ARR");
    let subranges = get_array_subranges(var);
    assert_eq!(subranges.len(), 1);
    assert_eq!(signed_integer_ref_value(&subranges[0].start), (false, 1));
    assert_eq!(signed_integer_ref_value(&subranges[0].end), (false, 10));
}

#[test]
fn apply_when_non_integer_type_constant_then_not_collected() {
    let lib = parse(
        "
        VAR_GLOBAL CONSTANT
            MY_REAL : REAL := 3.14;
        END_VAR
        FUNCTION_BLOCK fb1
        VAR_INPUT
            STR : STRING[MY_REAL];
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let diagnostics = diagnostics_of(lib, &enabled());
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        vec![Problem::UndefinedConstantReference.code()]
    );
}

#[test]
fn apply_when_undefined_constant_then_error() {
    let lib = parse(
        "
        FUNCTION_BLOCK fb1
        VAR_INPUT
            STR : STRING[UNDEFINED_CONST];
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let diagnostics = diagnostics_of(lib, &enabled());
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        vec![Problem::UndefinedConstantReference.code()]
    );
}

/// One unresolvable reference must not un-resolve the declarations that
/// did resolve. Reverting the whole library on a per-declaration problem
/// is what made a source that analyzed cleanly alone fail once merged with
/// unrelated code.
#[test]
fn apply_when_one_reference_undefined_then_other_declarations_still_resolved() {
    let lib = parse(
        "
        VAR_GLOBAL CONSTANT
            GOOD_LEN : INT := 42;
        END_VAR
        FUNCTION_BLOCK fb1
        VAR_INPUT
            GOOD : STRING[GOOD_LEN];
        END_VAR
        END_FUNCTION_BLOCK
        FUNCTION_BLOCK fb2
        VAR_INPUT
            BAD : STRING[UNDEFINED_CONST];
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let (lib, diagnostics) = apply(lib, &enabled()).expect("fold produced a library");

    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        vec![Problem::UndefinedConstantReference.code()]
    );
    assert_eq!(get_string_length(find_var_decl(&lib, "GOOD")), 42);
}

#[test]
fn apply_when_multiple_constants_then_all_resolved() {
    let lib = parse(
        "
        VAR_GLOBAL CONSTANT
            LEN : UINT := 100;
            SIZE : DINT := 5;
        END_VAR
        FUNCTION_BLOCK fb1
        VAR_INPUT
            STR : STRING[LEN];
            ARR : ARRAY[1..SIZE] OF INT;
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let lib = resolved(lib, &enabled());
    assert_eq!(get_string_length(find_var_decl(&lib, "STR")), 100);

    let subranges = get_array_subranges(find_var_decl(&lib, "ARR"));
    assert_eq!(signed_integer_ref_value(&subranges[0].end), (false, 5));
}

#[test]
fn apply_when_var_global_not_constant_then_error() {
    let lib = parse(
        "
        VAR_GLOBAL
            NOT_A_CONST : INT := 100;
        END_VAR
        FUNCTION_BLOCK fb1
        VAR_INPUT
            STR : STRING[NOT_A_CONST];
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let diagnostics = diagnostics_of(lib, &enabled());
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        vec![Problem::UndefinedConstantReference.code()]
    );
}

#[test]
fn apply_when_no_constants_referenced_then_unchanged() {
    let lib = parse(
        "
        FUNCTION_BLOCK fb1
        VAR_INPUT
            STR : STRING[50];
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let lib = resolved(lib, &enabled());
    let var = find_var_decl(&lib, "STR");
    assert_eq!(get_string_length(var), 50);
}

#[test]
fn apply_when_fb_local_constant_in_array_bounds_then_resolves() {
    let lib = parse(
        "
        FUNCTION_BLOCK MY_FIFO
        VAR
            fifo : ARRAY[0..n] OF DWORD;
        END_VAR
        VAR CONSTANT
            n : INT := 16;
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let lib = resolved(lib, &enabled());
    let var = find_var_decl(&lib, "fifo");
    let subranges = get_array_subranges(var);
    assert_eq!(subranges.len(), 1);
    assert_eq!(signed_integer_ref_value(&subranges[0].start), (false, 0));
    assert_eq!(signed_integer_ref_value(&subranges[0].end), (false, 16));
}

#[test]
fn apply_when_function_local_constant_in_string_length_then_resolves() {
    let lib = parse(
        "
        FUNCTION my_func : INT
        VAR_INPUT
            STR : STRING[MAX_LEN];
        END_VAR
        VAR CONSTANT
            MAX_LEN : INT := 80;
        END_VAR
        my_func := 0;
        END_FUNCTION
    ",
    );

    let lib = resolved(lib, &enabled());
    let var = find_var_decl(&lib, "STR");
    assert_eq!(get_string_length(var), 80);
}

#[test]
fn apply_when_program_local_constant_in_array_bounds_then_resolves() {
    let lib = parse(
        "
        PROGRAM my_prog
        VAR
            buf : ARRAY[1..SIZE] OF INT;
        END_VAR
        VAR CONSTANT
            SIZE : INT := 32;
        END_VAR
        END_PROGRAM
    ",
    );

    let lib = resolved(lib, &enabled());
    let var = find_var_decl(&lib, "buf");
    let subranges = get_array_subranges(var);
    assert_eq!(subranges.len(), 1);
    assert_eq!(signed_integer_ref_value(&subranges[0].start), (false, 1));
    assert_eq!(signed_integer_ref_value(&subranges[0].end), (false, 32));
}

#[test]
fn apply_when_fb_local_constant_not_visible_in_other_fb_then_error() {
    let lib = parse(
        "
        FUNCTION_BLOCK fb1
        VAR CONSTANT
            LOCAL_SIZE : INT := 10;
        END_VAR
        END_FUNCTION_BLOCK
        FUNCTION_BLOCK fb2
        VAR
            arr : ARRAY[1..LOCAL_SIZE] OF INT;
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let diagnostics = diagnostics_of(lib, &enabled());
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        vec![Problem::UndefinedConstantReference.code()]
    );
}

#[test]
fn apply_when_fb_var_not_constant_then_error() {
    let lib = parse(
        "
        FUNCTION_BLOCK fb1
        VAR
            NOT_CONST : INT := 10;
            arr : ARRAY[1..NOT_CONST] OF INT;
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let diagnostics = diagnostics_of(lib, &enabled());
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        vec![Problem::UndefinedConstantReference.code()]
    );
}

// ---------------------------------------------------------------------
// Enforcement of the `--allow-constant-type-params` extension.
// See ironplc/ironplc#1234.
// ---------------------------------------------------------------------

#[test]
fn apply_when_constant_in_string_length_and_flag_disabled_then_error() {
    let lib = parse(
        "
        VAR_GLOBAL CONSTANT
            STRING_LENGTH : INT := 250;
        END_VAR
        FUNCTION_BLOCK fb1
        VAR_INPUT
            STR : STRING[STRING_LENGTH];
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let diagnostics = diagnostics_of(lib, &CompilerOptions::default());

    assert_eq!(
        diagnostics[0].code,
        Problem::ConstantTypeParamNotAllowed.code()
    );
}

#[test]
fn apply_when_constant_in_array_bounds_and_flag_disabled_then_error() {
    let lib = parse(
        "
        VAR_GLOBAL CONSTANT
            ARRAY_SIZE : INT := 10;
        END_VAR
        FUNCTION_BLOCK fb1
        VAR_INPUT
            ARR : ARRAY[1..ARRAY_SIZE] OF INT;
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let diagnostics = diagnostics_of(lib, &CompilerOptions::default());

    assert_eq!(
        diagnostics[0].code,
        Problem::ConstantTypeParamNotAllowed.code()
    );
}

#[test]
fn apply_when_constant_type_param_rejected_then_diagnostic_has_help() {
    let lib = parse(
        "
        VAR_GLOBAL CONSTANT
            STRING_LENGTH : INT := 250;
        END_VAR
        FUNCTION_BLOCK fb1
        VAR_INPUT
            STR : STRING[STRING_LENGTH];
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let diagnostics = diagnostics_of(lib, &CompilerOptions::default());

    assert!(!diagnostics[0].help().is_empty());
}

#[test]
fn apply_when_flag_disabled_then_undefined_constant_still_reported_as_type_param() {
    // With the flag off, even an *undefined* constant reference is rejected
    // as a type-parameter violation (P4029), not P4030 — the construct is
    // disallowed before resolution is attempted.
    let lib = parse(
        "
        FUNCTION_BLOCK fb1
        VAR_INPUT
            STR : STRING[UNDEFINED_CONST];
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let diagnostics = diagnostics_of(lib, &CompilerOptions::default());

    assert_eq!(
        diagnostics[0].code,
        Problem::ConstantTypeParamNotAllowed.code()
    );
}

#[test]
fn apply_when_literal_type_param_and_flag_disabled_then_ok() {
    // A plain integer literal in a type parameter is standard IEC and must
    // remain accepted regardless of the flag.
    let lib = parse(
        "
        FUNCTION_BLOCK fb1
        VAR_INPUT
            STR : STRING[50];
        END_VAR
        END_FUNCTION_BLOCK
    ",
    );

    let diagnostics = diagnostics_of(lib, &CompilerOptions::default());

    assert!(diagnostics.is_empty());
}
