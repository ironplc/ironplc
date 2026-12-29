//! `VAR_INST` sections in methods (a TwinCAT/CODESYS extension).

use super::common::*;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        allow_var_inst: true,
        ..CompilerOptions::default()
    }
}

fn parse(source: &str) -> Result<Library, Diagnostic> {
    parse_program(source, &FileId::default(), &options())
}

#[test]
fn parse_when_method_has_var_inst_then_variables_of_that_section() {
    let library = parse(
        "FUNCTION_BLOCK FB
METHOD M
VAR a : INT; END_VAR
VAR_INST b : INT := 5; t : TON; END_VAR
a := b;
END_METHOD
END_FUNCTION_BLOCK",
    )
    .unwrap();

    let block = cast!(
        &library.elements[0],
        LibraryElementKind::FunctionBlockDeclaration
    );
    let sections: Vec<_> = block.methods[0]
        .variables
        .iter()
        .map(|decl| (decl.identifier.to_string(), decl.var_type.clone()))
        .collect();
    assert_eq!(
        sections,
        [
            ("a".to_string(), VariableType::Var),
            ("b".to_string(), VariableType::VarInst),
            ("t".to_string(), VariableType::VarInst),
        ]
    );
}

#[rstest]
#[case::function_block("FUNCTION_BLOCK FB VAR_INST k : INT; END_VAR k := 1; END_FUNCTION_BLOCK")]
#[case::program("PROGRAM main VAR_INST k : INT; END_VAR k := 1; END_PROGRAM")]
#[case::function("FUNCTION f : INT VAR_INST k : INT; END_VAR f := 1; END_FUNCTION")]
#[case::property_accessor(
    "FUNCTION_BLOCK FB PROPERTY P : INT GET VAR_INST k : INT; END_VAR P := k; END_GET END_PROPERTY END_FUNCTION_BLOCK"
)]
#[case::constant(
    "FUNCTION_BLOCK FB METHOD M VAR_INST CONSTANT k : INT := 1; END_VAR END_METHOD END_FUNCTION_BLOCK"
)]
#[case::retain(
    "FUNCTION_BLOCK FB METHOD M VAR_INST RETAIN k : INT; END_VAR END_METHOD END_FUNCTION_BLOCK"
)]
#[case::persistent(
    "FUNCTION_BLOCK FB METHOD M VAR_INST PERSISTENT k : INT; END_VAR END_METHOD END_FUNCTION_BLOCK"
)]
fn parse_when_var_inst_not_allowed_there_then_error(#[case] source: &str) {
    assert!(parse(source).is_err());
}

#[test]
fn parse_when_flag_off_then_var_inst_section_is_error() {
    let options = CompilerOptions {
        allow_var_inst: false,
        ..options()
    };
    let source =
        "FUNCTION_BLOCK FB METHOD M VAR_INST k : INT; END_VAR END_METHOD END_FUNCTION_BLOCK";
    assert!(parse_program(source, &FileId::default(), &options).is_err());
}

#[test]
fn parse_when_flag_off_then_var_inst_is_a_name() {
    let source = "PROGRAM main VAR VAR_INST : INT; END_VAR VAR_INST := 1; END_PROGRAM";
    assert!(parse_program(source, &FileId::default(), &CompilerOptions::default()).is_ok());
}
