//! The arguments of the calls of one function in an analyzed program, each
//! as the type it is passed at.

use super::*;

/// The inputs of every call to `name` in `source`, which must be free of
/// diagnostics, each as [`describe`] shows it.
pub(super) fn call_arguments(source: &str, name: &str) -> Vec<String> {
    call_arguments_with(source, name, &CompilerOptions::default())
}

/// [`call_arguments`] under `options`.
pub(super) fn call_arguments_with(
    source: &str,
    name: &str,
    options: &CompilerOptions,
) -> Vec<String> {
    struct Arguments<'a> {
        types: &'a TypeEnvironment,
        name: &'a str,
        arguments: Vec<String>,
    }
    impl Visitor<Infallible> for Arguments<'_> {
        type Value = ();
        fn visit_function(&mut self, node: &Function) -> Result<(), Infallible> {
            if node.name.original().eq_ignore_ascii_case(self.name) {
                let inputs = node.param_assignment.iter().filter_map(|p| p.input_expr());
                self.arguments
                    .extend(inputs.map(|e| describe(self.types, e)));
            }
            node.recurse_visit(self)
        }
    }
    let library = ironplc_parser::parse_program(source, &FileId::default(), options).unwrap();
    let (library, context) = analyze(&[&library], options).unwrap();
    assert!(
        !context.has_diagnostics(),
        "unexpected diagnostics: {:?}",
        context.diagnostics()
    );
    let mut visitor = Arguments {
        types: context.types(),
        name,
        arguments: vec![],
    };
    let Ok(()) = visitor.walk(&library);
    visitor.arguments
}

#[rstest]
#[case::conversion("F(n := DINT_TO_UDINT(4));", "DINT_TO_UDINT", &["DINT"])]
#[case::positional_conversion("F(DINT_TO_UDINT(4));", "DINT_TO_UDINT", &["DINT"])]
#[case::nested_call("F(n := F(n := DINT_TO_UDINT(4)));", "DINT_TO_UDINT", &["DINT"])]
#[case::one_type_inputs("F(n := MAX(4, 5));", "MAX", &["UDINT", "UDINT"])]
fn apply_when_function_called_as_statement_then_nested_literals_typed(
    #[case] statement: &str,
    #[case] name: &str,
    #[case] expected: &[&str],
) {
    let source = format!(
        "FUNCTION F : UDINT VAR_INPUT n : UDINT; END_VAR F := n; END_FUNCTION
PROGRAM main {statement} END_PROGRAM"
    );
    let options = CompilerOptions {
        allow_function_call_statement: true,
        ..CompilerOptions::default()
    };

    assert_eq!(call_arguments_with(&source, name, &options), expected);
}

/// An argument a standard function's input does not hold is narrowed to it,
/// and one the input holds is not converted.
#[spec_test(REQ_IC_analyzer_143)]
#[rstest]
#[case::wider("DINT", &["DINT->INT narrowing"])]
#[case::other_width("LINT", &["LINT->INT narrowing"])]
#[case::other_sign("UINT", &["UINT->INT narrowing"])]
#[case::same("INT", &["INT"])]
#[case::narrower("SINT", &["SINT"])]
fn apply_when_flag_and_standard_function_argument_then_narrowed_unless_held(
    #[case] argument: &str,
    #[case] expected: &[&str],
) {
    let source = format!(
        "PROGRAM main VAR x : {argument}; r : REAL; END_VAR r := INT_TO_REAL(x); END_PROGRAM"
    );
    let options = CompilerOptions {
        allow_implicit_integer_conversion: true,
        ..CompilerOptions::default()
    };
    assert_eq!(
        call_arguments_with(&source, "INT_TO_REAL", &options),
        expected
    );
}

/// An `LREAL` a standard function's `REAL` input takes is converted to a
/// `REAL`, and an argument the input holds is not converted.
#[spec_test(REQ_IC_analyzer_148)]
#[rstest]
#[case::lreal("LREAL", &["LREAL->REAL"])]
#[case::same("REAL", &["REAL"])]
#[case::integer("INT", &["INT"])]
fn apply_when_real_flag_and_standard_function_argument_then_lreal_converted(
    #[case] argument: &str,
    #[case] expected: &[&str],
) {
    let source = format!(
        "PROGRAM main VAR x : {argument}; i : INT; END_VAR i := REAL_TO_INT(x); END_PROGRAM"
    );
    let options = CompilerOptions {
        allow_implicit_real_narrowing: true,
        ..CompilerOptions::default()
    };
    assert_eq!(
        call_arguments_with(&source, "REAL_TO_INT", &options),
        expected
    );
}
