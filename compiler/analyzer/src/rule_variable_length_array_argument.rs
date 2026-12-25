//! Semantic rule that checks the argument a call passes for a
//! variable-length array parameter (`ARRAY[*] OF INT`) of a function,
//! function block or method (P4059), and the arguments of `LOWER_BOUND` and
//! `UPPER_BOUND` (P4128).
//!
//! The parameter takes an array of any bounds, so what must agree is the
//! number of dimensions and the element type. The argument may itself be a
//! variable-length array parameter of the caller.
//!
//! ## Passes
//!
//! ```ignore
//! FUNCTION First : DINT
//! VAR_IN_OUT
//!     a : ARRAY[*] OF INT;
//! END_VAR
//!     First := LOWER_BOUND(a, 1);
//! END_FUNCTION
//!
//! PROGRAM main
//! VAR
//!     x : ARRAY[3..5] OF INT;
//!     n : DINT;
//! END_VAR
//!     n := First(a := x);
//! END_PROGRAM
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main
//! VAR
//!     x : ARRAY[3..5] OF REAL;
//!     n : DINT;
//! END_VAR
//!     n := First(a := x);  (* the elements are not INT *)
//! END_PROGRAM
//! ```
use ironplc_dsl::{
    common::*,
    core::{Id, Located},
    diagnostic::{Diagnostic, Label},
    scope::ScopeNode,
    textual::*,
    type_id::TypeId,
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;
use std::convert::Infallible;

use crate::{
    builtin_function::BuiltinFunction,
    callee_resolution::receiver_block,
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
    semantic_type::{ParameterType, SemanticType},
    symbol_environment::ScopeTracker,
    value_type,
};

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleVariableLengthArrayArgument {
            context,
            scope: ScopeTracker::default(),
            diagnostics: Vec::new(),
        },
        lib,
    )
}

struct RuleVariableLengthArrayArgument<'a> {
    context: &'a SemanticContext,
    /// Where the traversal is, to look the called instance up.
    scope: ScopeTracker,
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticVisitor for RuleVariableLengthArrayArgument<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl RuleVariableLengthArrayArgument<'_> {
    /// How many dimensions the type of `expr` has, when it is a
    /// variable-length array.
    fn variable_length_dimensions(&self, expr: &Expr) -> Option<usize> {
        match self.context.types().representation_of_expr(expr)? {
            SemanticType::VariableLengthArray { dimensions, .. } => Some(*dimensions),
            _ => None,
        }
    }

    /// Reports P4059 when `argument`, passed for the parameter `parameter`
    /// of type `expected` of `callee`, a `kind`, is not an array the
    /// parameter takes. A parameter that is not a variable-length array is
    /// not checked here, nor is an argument whose type did not resolve.
    fn check_argument(
        &mut self,
        (kind, callee): (&str, &Id),
        parameter: &Id,
        expected: Option<TypeId>,
        argument: &Expr,
    ) {
        let types = self.context.types();
        let Some(expected) = expected else {
            return;
        };
        let Some(Err(mismatch)) =
            value_type::check_variable_length_array(types, expected, argument)
        else {
            return;
        };
        self.diagnostics.push(
            Diagnostic::problem(
                Problem::FunctionCallInOutArgTypeMismatch,
                Label::span(argument.span(), "Argument"),
            )
            .with_context(kind, &callee.original().to_string())
            .with_context("parameter", &parameter.original().to_string())
            .with_context("expected", &value_type::describe(types, expected))
            .with_context("actual", &mismatch.actual),
        );
    }

    /// Reports P4128 for each argument of `call`, a call of `LOWER_BOUND` or
    /// `UPPER_BOUND`, that is not what the function takes: a variable-length
    /// array, then a literal that numbers one of its dimensions, from 1.
    fn check_bound_call(&mut self, call: &Function) {
        let arguments: Vec<&Expr> = call
            .param_assignment
            .iter()
            .filter_map(ParamAssignmentKind::input_expr)
            .collect();
        // A call with another number of arguments does not bind, which is
        // reported.
        let [array, dimension] = arguments[..] else {
            return;
        };
        let Some(dimensions) = self.variable_length_dimensions(array) else {
            self.invalid_bound_argument(call, array, "Not a variable-length array");
            return;
        };
        let numbers_one = matches!(
            &dimension.kind,
            ExprKind::Const(ConstantKind::IntegerLiteral(literal))
                if !literal.value.is_neg
                    && (1..=dimensions as u128).contains(&literal.value.value.value)
        );
        if !numbers_one {
            self.invalid_bound_argument(
                call,
                dimension,
                "Not a literal number of one of the array's dimensions",
            );
        }
    }

    fn invalid_bound_argument(&mut self, call: &Function, argument: &Expr, why: &str) {
        self.diagnostics.push(
            Diagnostic::problem(
                Problem::ArrayBoundArgumentInvalid,
                Label::span(argument.span(), why),
            )
            .with_context("function", &call.name.original().to_string()),
        );
    }
}

impl Visitor<Infallible> for RuleVariableLengthArrayArgument<'_> {
    type Value = ();

    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    fn visit_function(&mut self, node: &Function) -> Result<(), Infallible> {
        let context = self.context;
        if let Some(signature) = context.functions.get(&node.name) {
            if let Some(BuiltinFunction::ArrayBound(_)) = signature.builtin_function {
                self.check_bound_call(node);
            }
            for (parameter, argument) in signature.inputs_of(&node.param_assignment) {
                if let ParameterType::Type(expected) = parameter.param_type {
                    self.check_argument(
                        ("function", &node.name),
                        &parameter.name,
                        Some(expected),
                        argument,
                    );
                }
            }
        }
        node.recurse_visit(self)
    }

    /// The binding pass has written every call that binds with named inputs;
    /// a positional input is left only in a call that does not bind, which
    /// other rules report.
    fn visit_fb_call(&mut self, node: &FbCall) -> Result<(), Infallible> {
        let types = self.context.types();
        let block = self
            .receiver(&node.instance)
            .and_then(|name| Some((types.id_of(&name)?, name)));
        if let Some((block, name)) = block {
            for param in &node.params {
                if let ParamAssignmentKind::NamedInput(input) = param {
                    self.check_argument(
                        ("function_block", &name.id),
                        &input.name,
                        types.field_type(block, &input.name),
                        &input.expr,
                    );
                }
            }
        }
        node.recurse_visit(self)
    }

    fn visit_method_call(&mut self, node: &MethodCall) -> Result<(), Infallible> {
        let types = self.context.types();
        let signature = self
            .receiver(&node.receiver)
            .and_then(|name| types.id_of(&name))
            .and_then(|block| types.method(block, &node.method));
        if let Some((_, signature)) = signature {
            for param in &node.params {
                if let ParamAssignmentKind::NamedInput(input) = param {
                    let parameter = signature
                        .parameters
                        .iter()
                        .find(|parameter| parameter.name == input.name);
                    self.check_argument(
                        ("method", &node.method),
                        &input.name,
                        parameter.and_then(|parameter| parameter.type_id),
                        &input.expr,
                    );
                }
            }
        }
        node.recurse_visit(self)
    }
}

impl RuleVariableLengthArrayArgument<'_> {
    /// The function block of the instance `path` is.
    fn receiver(&self, path: &InstancePath) -> Option<TypeName> {
        receiver_block(
            path,
            &self.scope.current(),
            self.context.symbols(),
            self.context.types(),
        )
    }
}

#[cfg(test)]
mod tests;
