//! Tests for the conversions the pass records for the inputs of an extensible
//! comparison, `GT(a, b, c)`: every input is converted to the type all of
//! them widen to, and an untyped literal takes that type
//! (REQ-CMP-analyzer-015).

use super::*;

/// The inputs of every call in a program comparing `compare` over the
/// variables `vars`, each as [`describe`] shows it, and the codes of the
/// problems the analysis reports.
fn call_inputs_and_codes(vars: &str, compare: &str) -> (Vec<Vec<String>>, Vec<String>) {
    struct Inputs<'a> {
        types: &'a TypeEnvironment,
        inputs: Vec<Vec<String>>,
    }
    impl Visitor<Infallible> for Inputs<'_> {
        type Value = ();
        fn visit_function(&mut self, node: &Function) -> Result<(), Infallible> {
            self.inputs.push(
                node.inputs()
                    .map(|input| describe(self.types, input))
                    .collect(),
            );
            node.recurse_visit(self)
        }
    }
    let options = CompilerOptions::default();
    let source = program(vars, compare);
    let library = ironplc_parser::parse_program(&source, &FileId::default(), &options).unwrap();
    let (library, context) = analyze(&[&library], &options).unwrap();
    let codes = context
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.code.clone())
        .collect();
    let mut visitor = Inputs {
        types: context.types(),
        inputs: vec![],
    };
    let Ok(()) = visitor.walk(&library);
    (visitor.inputs, codes)
}

/// The inputs of every call, as [`call_inputs_and_codes`], in a program the
/// analysis reports nothing for.
fn call_inputs(vars: &str, compare: &str) -> Vec<Vec<String>> {
    let (inputs, codes) = call_inputs_and_codes(vars, compare);
    assert!(codes.is_empty(), "unexpected diagnostics: {codes:?}");
    inputs
}

fn inputs(row: &[&str]) -> Vec<Vec<String>> {
    vec![row.iter().map(|s| s.to_string()).collect()]
}

#[spec_test(REQ_CMP_analyzer_015)]
#[rstest]
#[case::widest_last("GT(i, d, l)", &["INT->LINT", "DINT->LINT", "LINT"])]
#[case::widest_middle("LE(d, l, i)", &["DINT->LINT", "LINT", "INT->LINT"])]
#[case::no_adjacent_pair_widens("LT(d, u, l)", &["DINT->LINT", "UDINT->LINT", "LINT"])]
#[case::same_type("EQ(d, d, d)", &["DINT", "DINT", "DINT"])]
fn apply_when_extensible_comparison_then_every_input_converted_to_widest(
    #[case] compare: &str,
    #[case] expected: &[&str],
) {
    let vars = "i : INT; d : DINT; u : UDINT; l : LINT;";
    assert_eq!(call_inputs(vars, compare), inputs(expected));
}

#[test]
fn apply_when_extensible_comparison_of_literals_and_variable_then_literals_take_its_type() {
    assert_eq!(
        call_inputs("l : LINT;", "GE(3, l, 1)"),
        inputs(&["LINT", "LINT", "LINT"])
    );
}

#[test]
fn apply_when_extensible_comparison_of_literals_then_literals_take_default_type() {
    assert_eq!(
        call_inputs("", "GT(3, 2, 1)"),
        inputs(&["DINT", "DINT", "DINT"])
    );
}

#[test]
fn apply_when_extensible_comparison_with_real_literal_then_compared_as_real() {
    assert_eq!(
        call_inputs("i : INT;", "LT(i, 1.5, i)"),
        inputs(&["INT->REAL", "REAL", "INT->REAL"])
    );
}

/// Inputs no type holds are reported; the pass still compares them at the
/// type of the first concrete input.
#[test]
fn apply_when_no_type_holds_every_input_then_converted_to_first_and_reported() {
    let (inputs_of_calls, codes) = call_inputs_and_codes("d : DINT; u : UDINT;", "GT(d, d, u)");
    assert_eq!(inputs_of_calls, inputs(&["DINT", "DINT", "UDINT->DINT"]));
    assert_eq!(
        codes,
        test_helpers::codes(&[Problem::OperatorOperandTypeMismatch])
    );
}

#[test]
fn apply_when_extensible_comparison_of_strings_then_unchanged() {
    assert_eq!(
        call_inputs("s1 : STRING; s2 : STRING[10];", "EQ(s1, s2, s1)"),
        inputs(&["STRING", "STRING", "STRING"])
    );
}
