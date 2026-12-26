//! Semantic rule that an input of a function block call or a method call is
//! of a type its variable accepts, and that the argument of a `VAR_IN_OUT`
//! is of exactly its type.
//!
//! A function's inputs are checked against its parameters by
//! `rule_function_call_type_check` (P4026). An input of a function block
//! call is stored in a variable of the instance, and an input of a method
//! call in a variable of the method, in the same way, so each is checked
//! against its variable's type by the same relation an assignment is, and a
//! mismatch is P4026 too: `f(i := s)` with `i : DINT` and `s : STRING`, or
//! `f.Go(d := b)` with `d : DINT` and `b : BOOL`. A value that widens to the
//! variable's type passes (ADR-0029, ADR-0031), and a narrowing one does
//! not: `f(i := u)` with `u : UDINT` is P4026, as `F(u)` is for a function's
//! `DINT` parameter.
//!
//! As for an assignment, only a variable whose type the relation can judge
//! (an elementary type, or an alias or a subrange of one) is checked; an
//! input of another type, and an input whose variable or value type is not
//! known, is left alone. A reference is the exception: an input of a
//! reference type given a reference is checked as a function's reference
//! parameter is, so `f(r := REF(d))` and `f(r := rd)` with `r : REF_TO INT`,
//! `d : DINT` and `rd : REF_TO DINT` are P4026, as `F(REF(d))` is.
//!
//! A `VAR_IN_OUT` refers to the caller's variable, so no conversion applies
//! to its argument: with `v : DINT`, `f(v := n)` on an `INT` `n` is P4059, as
//! it is for a function's `VAR_IN_OUT`
//! (`rule_function_call_in_out_argument`). Every type is compared, not only
//! those an assignment's relation judges: [`in_out_type`] states what the
//! argument's type may be. An untyped literal, which has no type to compare,
//! is checked as an input is.
//!
//! ## Passes
//!
//! ```ignore
//! FUNCTION_BLOCK Counter
//! VAR_INPUT
//!     step : DINT;
//! END_VAR
//! END_FUNCTION_BLOCK
//!
//! PROGRAM main
//! VAR
//!     c : Counter;
//!     n : INT;
//! END_VAR
//!     c(step := n);
//! END_PROGRAM
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main
//! VAR
//!     c : Counter;
//!     s : STRING;
//!     u : UDINT;
//! END_VAR
//!     c(step := s);       (* P4026: a STRING is not a DINT *)
//!     c(step := u);       (* P4026: a UDINT does not fit a DINT *)
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::Library,
    core::{Id, Located},
    diagnostic::{Diagnostic, Label},
    scope::ScopeNode,
    textual::{Expr, FbCall, InstancePath, MethodCall, ParamAssignmentKind},
    type_id::TypeId,
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    in_out_type::{self, InOutType},
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
    semantic_type::{FunctionBlockVarType, ParameterType, SemanticType},
    symbol_environment::ScopeTracker,
    value_type::{self, StoredMismatch},
    variable_type,
};
use ironplc_dsl::common::{DeclarationQualifier, VariableType};

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleCallInputType {
            context,
            options,
            scope: ScopeTracker::default(),
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleCallInputType<'a> {
    context: &'a SemanticContext,
    options: &'a CompilerOptions,
    /// Where the traversal is, to look the called instance up.
    scope: ScopeTracker,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleCallInputType<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

/// What a call names, for the diagnostic: the instance of a function block
/// call, or the method of a method call.
struct Callee {
    kind: &'static str,
    /// The callee as the source spells it: a method's name, or the instance
    /// a function block call runs.
    name: String,
}

/// The variable of the callee that an input of a call names.
enum Parameter {
    /// A `VAR_INPUT` of the type given, which stores the value.
    Input(TypeId),
    /// A `VAR_IN_OUT`, which refers to the variable passed for it.
    InOut(InOutType),
}

impl Parameter {
    /// The variable of type `type_id`, a `VAR_IN_OUT` when `in_out`, declared
    /// with `qualifier`.
    fn new(type_id: TypeId, in_out: bool, qualifier: &DeclarationQualifier) -> Self {
        if !in_out {
            return Self::Input(type_id);
        }
        Self::InOut(InOutType {
            type_id,
            is_read_only: *qualifier == DeclarationQualifier::Constant,
        })
    }
}

impl RuleCallInputType<'_> {
    /// The id of the function block type of the instance `instance` is,
    /// when it is one. `THIS^` and `SUPER^` alone name no variable to look
    /// the block up by, so they give none.
    fn block_of(&self, instance: &InstancePath) -> Option<TypeId> {
        let block = variable_type::type_id(
            &instance.to_variable(),
            self.context.symbols(),
            self.context.types(),
            &self.scope.current(),
        )?;
        self.is_function_block(block).then_some(block)
    }

    /// Whether `id` is a function block type.
    fn is_function_block(&self, id: TypeId) -> bool {
        self.context
            .types()
            .get_by_id(id)
            .is_some_and(|ty| ty.representation.is_function_block())
    }

    /// Reports `value`, passed for the variable `parameter` of `callee` that
    /// the call names `input`, when it is of a type the variable does not
    /// accept: P4059 when the variable is a `VAR_IN_OUT` of another type than
    /// the value's, and P4026 otherwise.
    fn check_input(&mut self, callee: &Callee, input: &Id, parameter: &Parameter, value: &Expr) {
        let (type_id, same) = match parameter {
            Parameter::Input(type_id) => (*type_id, Ok(())),
            Parameter::InOut(in_out) => (
                in_out.type_id,
                in_out_type::check(self.context.types(), *in_out, value, self.options),
            ),
        };
        let (problem, mismatch) = match (same, self.judge(type_id, value)) {
            (Err(mismatch), _) => (Problem::FunctionCallInOutArgTypeMismatch, mismatch),
            (Ok(()), Err(mismatch)) => (Problem::FunctionCallArgTypeMismatch, mismatch),
            (Ok(()), Ok(())) => return,
        };
        self.diagnostics.push(
            Diagnostic::problem(problem, Label::span(value.span(), "Input value"))
                .with_context(callee.kind, &callee.name)
                .with_context("parameter", &input.original().to_string())
                .with_context("expected", &mismatch.expected)
                .with_context("actual", &mismatch.actual),
        );
    }

    /// Whether `value` may be stored in a variable of type `variable_type`:
    /// `Err` naming the type the value is expected to have, as the
    /// diagnostic names it, when it may not. Every input but a reference is
    /// judged as an assignment to a variable of its type is
    /// ([`value_type::check_stored`]), which leaves alone a variable's type
    /// or a value's that the relation cannot judge.
    ///
    /// A reference given a reference (`REF(d)`, a reference variable) is
    /// judged as a function's reference parameter is (REQ-IC-analyzer-086).
    /// Its type, an inline `REF_TO INT`, has no name, so the name lookup
    /// an assignment's check makes would leave every reference input
    /// unchecked.
    ///
    /// A reference given a value that is not a reference (`b(r := x)`) is
    /// left alone. On a TwinCAT `REFERENCE TO` input that call may bind the
    /// reference to `x`, which IronPLC does not implement (lowering reports
    /// it, P9999), and the input's type does not say whether it was
    /// declared `REFERENCE TO` or `REF_TO`, so it cannot be told from a
    /// mistake here.
    fn judge(&self, variable_type: TypeId, value: &Expr) -> Result<(), StoredMismatch> {
        let types = self.context.types();
        let Some(attributes) = types.get_by_id(variable_type) else {
            return Ok(());
        };
        if !attributes.representation.is_reference() {
            return value_type::check_stored(types, variable_type, value, self.options);
        }
        if !types
            .representation_of_expr(value)
            .is_some_and(SemanticType::is_reference)
        {
            return Ok(());
        }
        let parameter = ParameterType::Type(variable_type);
        value_type::check_parameter(types, &parameter, value, self.options).map_err(|mismatch| {
            StoredMismatch {
                expected: value_type::describe_parameter(types, &parameter),
                actual: mismatch.actual,
            }
        })
    }
}

impl Visitor<Infallible> for RuleCallInputType<'_> {
    type Value = ();

    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    /// The binding pass has written every call that binds with named
    /// inputs; a positional input is left only in a call that does not
    /// bind, which other rules report.
    fn visit_fb_call(&mut self, node: &FbCall) -> Result<Self::Value, Infallible> {
        if let Some(block) = self.block_of(&node.instance) {
            let callee = Callee {
                kind: "function_block",
                name: match node.instance.as_named() {
                    Some(name) => name.original().to_string(),
                    None => node.instance.to_string(),
                },
            };
            for param in &node.params {
                if let ParamAssignmentKind::NamedInput(input) = param {
                    let field = self.context.types().block_field(block, &input.name);
                    if let Some((field, type_id)) =
                        field.and_then(|field| Some((field, field.field_type?)))
                    {
                        let in_out = field.var_type == FunctionBlockVarType::InOut;
                        let parameter = Parameter::new(type_id, in_out, &field.qualifier);
                        self.check_input(&callee, &input.name, &parameter, &input.expr);
                    }
                }
            }
        }
        node.recurse_visit(self)
    }

    fn visit_method_call(&mut self, node: &MethodCall) -> Result<Self::Value, Infallible> {
        // `THIS^.M()` and `SUPER^.M()` are not checked here.
        let block = self.block_of(&node.receiver);
        let signature = block.and_then(|block| self.context.types().method(block, &node.method));
        if let Some((_, signature)) = signature {
            let callee = Callee {
                kind: "method",
                name: node.method.original().to_string(),
            };
            let inputs: Vec<(Id, Parameter)> = signature
                .parameters
                .iter()
                .filter(|parameter| parameter.section.is_input_compatible())
                .filter_map(|parameter| {
                    let in_out = parameter.section == VariableType::InOut;
                    let declared = Parameter::new(parameter.type_id?, in_out, &parameter.qualifier);
                    Some((parameter.name.clone(), declared))
                })
                .collect();
            for param in &node.params {
                if let ParamAssignmentKind::NamedInput(input) = param {
                    if let Some((_, parameter)) =
                        inputs.iter().find(|(name, _)| *name == input.name)
                    {
                        self.check_input(&callee, &input.name, parameter, &input.expr);
                    }
                }
            }
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod in_out_tests;

#[cfg(test)]
mod reference_input_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::{diagnostic_codes, edition3_options, rule_diagnostics};
    use rstest::rstest;
    use spec_test_macro::spec_test;

    /// A program calling an instance `f` of a block with a `DINT` input `i`,
    /// and a method `Go` of it with a `DINT` input `d`, whose body is `body`.
    fn program(body: &str) -> String {
        format!(
            "
FUNCTION_BLOCK Counter
VAR_INPUT
    i : DINT;
END_VAR
METHOD Go
VAR_INPUT
    d : DINT;
END_VAR
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    f : Counter;
    pf : REF_TO Counter;
    n : INT;
    k : DINT;
    u : UDINT;
    l : LINT;
    r : REAL;
    b : BOOL;
    s : STRING;
    t : TON;
END_VAR
    {body}
END_PROGRAM"
        )
    }

    fn codes_for(body: &str) -> Vec<String> {
        diagnostic_codes(&rule_diagnostics(
            apply,
            &program(body),
            &edition3_options(),
        ))
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    #[spec_test(REQ_IC_analyzer_123)]
    #[rstest]
    #[case::same_type("f(i := k);")]
    #[case::widened("f(i := n);")]
    #[case::literal("f(i := 3);")]
    #[case::expression("f(i := k + 1);")]
    #[case::method_input("f.Go(d := n);")]
    #[case::method_through_reference("pf^.Go(d := n);")]
    #[case::standard_block("t(IN := b, PT := T#1s);")]
    fn apply_when_input_accepted_then_ok(#[case] body: &str) {
        let codes = codes_for(body);
        assert!(codes.is_empty(), "{codes:?}");
    }

    #[spec_test(REQ_IC_analyzer_123)]
    #[rstest]
    #[case::string("f(i := s);")]
    #[case::bool("f(i := b);")]
    #[case::real("f(i := r);")]
    #[case::narrowed_unsigned("f(i := u);")]
    #[case::narrowed_wider("f(i := l);")]
    #[case::method_string("f.Go(d := s);")]
    #[case::method_bool("f.Go(d := b);")]
    #[case::method_narrowed("f.Go(d := l);")]
    #[case::method_through_reference("pf^.Go(d := s);")]
    #[case::standard_block_time("t(IN := b, PT := k);")]
    fn apply_when_input_not_accepted_then_p4026(#[case] body: &str) {
        assert_eq!(
            codes_for(body),
            [Problem::FunctionCallArgTypeMismatch.code()]
        );
    }

    #[test]
    fn apply_when_input_not_accepted_then_p4026_at_value() {
        let program = program("f(i := s);");
        let diagnostics = rule_diagnostics(apply, &program, &edition3_options());

        assert_eq!(
            diagnostic_codes(&diagnostics),
            [Problem::FunctionCallArgTypeMismatch.code()]
        );
        let start = program.find("i := s").unwrap() + "i := ".len();
        let location = &diagnostics[0].primary.location;
        assert_eq!((location.start, location.end), (start, start + 1));
    }

    rule_ok!(
        /// A method of the enclosing instance names no variable to look the
        /// block up by, so its inputs are left alone.
        apply_when_method_called_on_this_then_ok,
        "
FUNCTION_BLOCK Counter
METHOD Go
VAR_INPUT
    d : DINT;
END_VAR
END_METHOD
METHOD Run
VAR
    s : STRING;
END_VAR
    THIS^.Go(d := s);
END_METHOD
END_FUNCTION_BLOCK",
        edition3_options()
    );
}
