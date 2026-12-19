//! `VAR_STAT` sections in functions, function blocks and methods (a
//! TwinCAT/CODESYS extension).

use super::common::*;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        allow_var_stat: true,
        ..CompilerOptions::default()
    }
}

fn parse(source: &str) -> Result<Library, Diagnostic> {
    parse_program(source, &FileId::default(), &options())
}

/// The name and section of each variable `variables` declares.
fn sections(variables: &[VarDecl]) -> Vec<(String, VariableType)> {
    variables
        .iter()
        .map(|decl| (decl.identifier.to_string(), decl.var_type.clone()))
        .collect()
}

#[test]
fn parse_when_function_has_var_stat_then_variables_of_that_section() {
    let library = parse(
        "FUNCTION F : INT
VAR a : INT; END_VAR
VAR_STAT b : UINT := 0; c : BOOL; END_VAR
F := a;
END_FUNCTION",
    )
    .unwrap();

    let function = cast!(
        &library.elements[0],
        LibraryElementKind::FunctionDeclaration
    );
    assert_eq!(
        sections(&function.variables),
        [
            ("a".to_string(), VariableType::Var),
            ("b".to_string(), VariableType::VarStat),
            ("c".to_string(), VariableType::VarStat),
        ]
    );
}

#[test]
fn parse_when_function_block_and_method_have_var_stat_then_variables_of_that_section() {
    let library = parse(
        "FUNCTION_BLOCK FB
VAR_STAT shared : INT; END_VAR
METHOD M
VAR_STAT calls : INT := 1; END_VAR
calls := calls + 1;
END_METHOD
shared := shared + 1;
END_FUNCTION_BLOCK",
    )
    .unwrap();

    let block = cast!(
        &library.elements[0],
        LibraryElementKind::FunctionBlockDeclaration
    );
    assert_eq!(
        sections(&block.variables),
        [("shared".to_string(), VariableType::VarStat)]
    );
    assert_eq!(
        sections(&block.methods[0].variables),
        [("calls".to_string(), VariableType::VarStat)]
    );
}

#[rstest]
#[case::program("PROGRAM main VAR_STAT k : INT; END_VAR k := 1; END_PROGRAM")]
#[case::property_accessor(
    "FUNCTION_BLOCK FB PROPERTY P : INT GET VAR_STAT k : INT; END_VAR P := k; END_GET END_PROPERTY END_FUNCTION_BLOCK"
)]
#[case::constant("FUNCTION F : INT VAR_STAT CONSTANT k : INT := 1; END_VAR F := k; END_FUNCTION")]
#[case::retain("FUNCTION F : INT VAR_STAT RETAIN k : INT; END_VAR F := k; END_FUNCTION")]
#[case::persistent("FUNCTION F : INT VAR_STAT PERSISTENT k : INT; END_VAR F := k; END_FUNCTION")]
#[case::located("FUNCTION F : INT VAR_STAT k AT %MW0 : INT; END_VAR F := k; END_FUNCTION")]
fn parse_when_var_stat_not_allowed_there_then_error(#[case] source: &str) {
    assert!(parse(source).is_err());
}

#[test]
fn parse_when_flag_off_then_var_stat_section_is_error() {
    let options = CompilerOptions {
        allow_var_stat: false,
        ..options()
    };
    let source = "FUNCTION F : INT VAR_STAT k : INT; END_VAR F := k; END_FUNCTION";
    assert!(parse_program(source, &FileId::default(), &options).is_err());
}

#[test]
fn parse_when_flag_off_then_var_stat_is_a_name() {
    let source = "PROGRAM main VAR VAR_STAT : INT; END_VAR VAR_STAT := 1; END_PROGRAM";
    assert!(parse_program(source, &FileId::default(), &CompilerOptions::default()).is_ok());
}
