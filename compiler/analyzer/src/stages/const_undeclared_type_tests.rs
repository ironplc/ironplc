//! A variable whose type is undeclared is reported once, as an undeclared
//! type (P2008), and not also as an internal error, whether it is a
//! top-level global or a POU's variable, a constant or not.

use crate::stages::analyze;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use ironplc_parser::parse_program;
use ironplc_problems::Problem;

/// The problem codes `analyze` reports for `program`, in order.
fn codes(program: &str, options: &CompilerOptions) -> Vec<String> {
    let lib = parse_program(program, &FileId::default(), options).unwrap();
    match analyze(&[&lib], options) {
        Ok((_library, context)) => context
            .diagnostics()
            .iter()
            .map(|d| d.code.clone())
            .collect(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.code).collect(),
    }
}

#[test]
fn analyze_when_global_const_undeclared_type_with_initializer_then_only_undeclared_type() {
    let codes = codes(
        "
VAR_GLOBAL CONSTANT
  v : UnknownT := (a := 1);
END_VAR",
        &top_level_globals(),
    );

    assert_eq!(codes, [Problem::UndeclaredUnknownType.code()]);
}

#[test]
fn analyze_when_function_const_undeclared_type_with_initializer_then_only_undeclared_type() {
    let codes = codes(
        "
FUNCTION F : INT
VAR CONSTANT
  v : UnknownT := (a := 1);
END_VAR
F := 1;
END_FUNCTION",
        &CompilerOptions::default(),
    );

    assert_eq!(codes, [Problem::UndeclaredUnknownType.code()]);
}

#[test]
fn analyze_when_function_const_undeclared_type_without_initializer_then_only_undeclared_type() {
    let codes = codes(
        "
FUNCTION F : INT
VAR CONSTANT
  v : UnknownT;
END_VAR
F := 1;
END_FUNCTION",
        &CompilerOptions::default(),
    );

    assert_eq!(codes, [Problem::UndeclaredUnknownType.code()]);
}

fn top_level_globals() -> CompilerOptions {
    CompilerOptions {
        allow_top_level_var_global: true,
        ..CompilerOptions::default()
    }
}

#[test]
fn analyze_when_global_const_undeclared_type_without_initializer_then_only_undeclared_type() {
    let codes = codes(
        "
VAR_GLOBAL CONSTANT
  v : UnknownT;
END_VAR",
        &top_level_globals(),
    );

    assert_eq!(codes, [Problem::UndeclaredUnknownType.code()]);
}

#[test]
fn analyze_when_global_undeclared_type_without_initializer_then_only_undeclared_type() {
    let codes = codes(
        "
VAR_GLOBAL
  v : UnknownT;
END_VAR",
        &top_level_globals(),
    );

    assert_eq!(codes, [Problem::UndeclaredUnknownType.code()]);
}

// A global is classified by its type as a POU's variable is, so a constant
// function block instance is reported as one.
#[test]
fn analyze_when_global_const_function_block_instance_then_constant_not_permitted() {
    let codes = codes(
        "
VAR_GLOBAL CONSTANT
  t : TON;
END_VAR",
        &top_level_globals(),
    );

    assert_eq!(codes, [Problem::FunctionBlockNotConstant.code()]);
}
