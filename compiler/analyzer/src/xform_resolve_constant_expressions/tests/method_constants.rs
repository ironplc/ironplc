//! A method's own `VAR CONSTANT` in a type parameter or an array bound.

use super::*;
use crate::test_helpers::global_variable_list;
use rstest::rstest;

/// Parses `src` with methods and constant type parameters enabled.
fn parse_with_methods(src: &str) -> Library {
    parse_program(
        src,
        &FileId::default(),
        &CompilerOptions {
            allow_fb_inheritance: true,
            allow_constant_type_params: true,
            ..Default::default()
        },
    )
    .unwrap()
}

/// The variable `name` that the method `method` of the first function
/// block declares.
fn find_method_var_decl<'a>(lib: &'a Library, method: &str, name: &str) -> &'a VarDecl {
    let fb = lib
        .elements
        .iter()
        .find_map(|element| match element {
            LibraryElementKind::FunctionBlockDeclaration(fb) => Some(fb),
            _ => None,
        })
        .expect("a function block");
    fb.methods
        .iter()
        .find(|m| m.name.to_string().eq_ignore_ascii_case(method))
        .expect("the method")
        .variables
        .iter()
        .find(|v| v.identifier.to_string().eq_ignore_ascii_case(name))
        .expect("the variable")
}

fn codes(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics.iter().map(|d| d.code.as_str()).collect()
}

#[rstest]
#[case::constant_declared_after_use(
    "FUNCTION_BLOCK fb1
METHOD Test
VAR
    buf : ARRAY[0..SIZE - 1] OF BYTE;
END_VAR
VAR CONSTANT
    SIZE : UDINT := 10;
END_VAR
END_METHOD
END_FUNCTION_BLOCK"
)]
#[case::constant_declared_before_use(
    "FUNCTION_BLOCK fb1
METHOD Test
VAR CONSTANT
    SIZE : UDINT := 10;
END_VAR
VAR
    buf : ARRAY[0..SIZE - 1] OF BYTE;
END_VAR
END_METHOD
END_FUNCTION_BLOCK"
)]
fn apply_when_method_array_bound_names_own_constant_then_resolves_to_value(#[case] src: &str) {
    let lib = resolved(parse_with_methods(src), &enabled());

    let var = find_method_var_decl(&lib, "Test", "buf");
    let subranges = get_array_subranges(var);
    assert_eq!(signed_integer_ref_value(&subranges[0].end), (false, 9));
}

#[test]
fn apply_when_method_array_bound_names_bare_own_constant_then_resolves_to_value() {
    let lib = resolved(
        parse_with_methods(
            "FUNCTION_BLOCK fb1
METHOD Test
VAR
    buf : ARRAY[1..SIZE] OF DWORD;
END_VAR
VAR CONSTANT
    SIZE : UINT := 5;
END_VAR
END_METHOD
END_FUNCTION_BLOCK",
        ),
        &enabled(),
    );

    let var = find_method_var_decl(&lib, "Test", "buf");
    let subranges = get_array_subranges(var);
    assert_eq!(signed_integer_ref_value(&subranges[0].end), (false, 5));
}

#[test]
fn apply_when_method_string_length_names_own_constant_then_resolves_to_value() {
    let lib = resolved(
        parse_with_methods(
            "FUNCTION_BLOCK fb1
METHOD Test
VAR
    s : STRING[LEN];
END_VAR
VAR CONSTANT
    LEN : INT := 40;
END_VAR
END_METHOD
END_FUNCTION_BLOCK",
        ),
        &enabled(),
    );

    let var = find_method_var_decl(&lib, "Test", "s");
    assert_eq!(get_string_length(var), 40);
}

#[test]
fn apply_when_method_array_bound_names_function_block_constant_then_resolves_to_value() {
    let lib = resolved(
        parse_with_methods(
            "FUNCTION_BLOCK fb1
VAR CONSTANT
    SIZE : UDINT := 3;
END_VAR
METHOD Test
VAR
    buf : ARRAY[0..SIZE] OF BYTE;
END_VAR
END_METHOD
END_FUNCTION_BLOCK",
        ),
        &enabled(),
    );

    let var = find_method_var_decl(&lib, "Test", "buf");
    let subranges = get_array_subranges(var);
    assert_eq!(signed_integer_ref_value(&subranges[0].end), (false, 3));
}

/// A method's constant is its own: a sibling method does not see it.
#[test]
fn apply_when_array_bound_names_other_method_constant_then_p4030() {
    let diagnostics = diagnostics_of(
        parse_with_methods(
            "FUNCTION_BLOCK fb1
METHOD First
VAR CONSTANT
    SIZE : UDINT := 10;
END_VAR
END_METHOD
METHOD Second
VAR
    buf : ARRAY[0..SIZE] OF BYTE;
END_VAR
END_METHOD
END_FUNCTION_BLOCK",
        ),
        &enabled(),
    );

    assert_eq!(
        codes(&diagnostics),
        vec![Problem::UndefinedConstantReference.code()]
    );
}

/// Nor does the function block that declares the method.
#[test]
fn apply_when_function_block_array_bound_names_method_constant_then_p4030() {
    let diagnostics = diagnostics_of(
        parse_with_methods(
            "FUNCTION_BLOCK fb1
VAR
    buf : ARRAY[0..SIZE] OF BYTE;
END_VAR
METHOD Test
VAR CONSTANT
    SIZE : UDINT := 10;
END_VAR
END_METHOD
END_FUNCTION_BLOCK",
        ),
        &enabled(),
    );

    assert_eq!(
        codes(&diagnostics),
        vec![Problem::UndefinedConstantReference.code()]
    );
}

/// A variable that the method declares with a GVL's name hides the GVL
/// inside the method, as a POU's variable does.
#[test]
fn apply_when_method_variable_named_like_gvl_then_gvl_constant_is_hidden() {
    let mut lib = parse_with_methods(
        "FUNCTION_BLOCK fb1
METHOD Test
VAR
    GVL : INT;
    buf : ARRAY[0..GVL.cLimit] OF BYTE;
END_VAR
END_METHOD
END_FUNCTION_BLOCK",
    );
    lib.elements.extend(
        global_variable_list(
            "GVL",
            "VAR_GLOBAL CONSTANT cLimit : INT := 5; END_VAR",
            &enabled(),
        )
        .elements,
    );

    let diagnostics = diagnostics_of(lib, &enabled());

    assert_eq!(
        codes(&diagnostics),
        vec![Problem::UndefinedConstantReference.code()]
    );
}
