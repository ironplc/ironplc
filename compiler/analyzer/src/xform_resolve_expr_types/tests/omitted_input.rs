//! The type of an input a call of a standard function omits: the type its
//! parameter has in the call, which the inputs the call supplies give.

use super::*;
use ironplc_dsl::visitor::Visitor;
use spec_test_macro::spec_test;

/// Each input the call `value` omits, as `name: type`, and the type of the
/// call, after the binding pass and type resolution; `?` for no type.
fn omitted_input_types(value: &str) -> (Vec<String>, String) {
    let program = format!(
        "PROGRAM main
         VAR x : INT; i : INT; j : INT; t : TIME; s : STRING; END_VAR
         x := {value};
         END_PROGRAM"
    );
    let options = CompilerOptions::default();
    let library = ironplc_parser::parse_program(&program, &FileId::default(), &options).unwrap();
    let (library, context) = crate::stages::resolve_types(&[&library], &options).unwrap();
    let named = |expr: &Expr| {
        expr.expr_type
            .as_ref()
            .and_then(|expr_type| crate::value_type::operand_type_name(context.types(), expr_type))
            .map_or("?".to_string(), |name| name.id.original().to_uppercase())
    };
    struct Calls<'a, F: Fn(&Expr) -> String>(&'a F, Vec<String>, Option<String>);
    impl<F: Fn(&Expr) -> String> Visitor<()> for Calls<'_, F> {
        type Value = ();
        fn visit_expr(&mut self, node: &Expr) -> Result<(), ()> {
            if let ExprKind::Function(f) = &node.kind {
                self.2.get_or_insert_with(|| (self.0)(node));
                for param in &f.param_assignment {
                    if let ParamAssignmentKind::NamedInput(input) = param {
                        if input.expr.is_omitted_input() {
                            self.1
                                .push(format!("{}: {}", input.name, (self.0)(&input.expr)));
                        }
                    }
                }
            }
            node.recurse_visit(self)
        }
    }
    let mut calls = Calls(&named, vec![], None);
    let _ = calls.walk(&library);
    (calls.1, calls.2.unwrap_or_default())
}

#[spec_test(REQ_CB_analyzer_061)]
#[rstest]
#[case::named_type("SEL(IN1 := i)", &["G: BOOL", "IN0: INT"], "INT")]
#[case::inputs_of_one_type("LIMIT(IN := i, MX := 5)", &["MN: INT"], "INT")]
#[case::operator_form("ADD(IN1 := t)", &["IN2: TIME"], "TIME")]
#[case::same_category("FIND(IN1 := s)", &["IN2: STRING"], "INT")]
#[case::selector_literal("MUX(IN0 := i, IN1 := j)", &["K: ANY_INT"], "INT")]
#[case::count_literal("SHL(IN := i)", &["N: ANY_INT"], "INT")]
#[case::nothing_settles("MAX()", &["IN1: ?", "IN2: ?"], "?")]
fn apply_when_standard_function_omits_input_then_type_its_parameter_has_in_call(
    #[case] value: &str,
    #[case] omitted: &[&str],
    #[case] call: &str,
) {
    assert_eq!(
        omitted_input_types(value),
        (
            omitted.iter().map(ToString::to_string).collect(),
            call.to_string()
        )
    );
}
