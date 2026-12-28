//! A call of a base set's overload (ADR-0094).
//!
//! A base set's overload is a name that stands for a list of the base set's
//! own functions, one of which the argument's type selects. Once the
//! argument's type is known, the resolver writes the call as a call of that
//! implementation, under the overload's span, so every later pass, the rules,
//! lowering and every backend see an ordinary call of it. `plc2plc` writes
//! the program as it parsed it, so the call keeps its spelling there.
//!
//! The binding pass wrote the call's one input in normal form, named as the
//! overload's declaration names it. The resolver names it as the
//! implementation does.

use ironplc_dsl::core::Id;
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::textual::{ExprType, Function, ParamAssignmentKind};
use ironplc_problems::Problem;

use super::ExprTypeResolver;
use crate::base_set::overload;

impl ExprTypeResolver<'_> {
    /// Writes the call `f` of a base set's overload as a call of the
    /// implementation its argument selects (REQ-BSD-analyzer-031), or
    /// reports that no implementation takes the argument's type
    /// (REQ-BSD-analyzer-032). A call left as a call of the overload has the
    /// error type.
    pub(super) fn resolve_overload(&mut self, f: &mut Function) {
        let Some(implementations) = self.function_environment.overload(&f.name) else {
            return;
        };
        let [ParamAssignmentKind::NamedInput(input)] = f.param_assignment.as_mut_slice() else {
            // A call that does not bind is reported by the binding pass and
            // the function call rule.
            return;
        };
        // An argument whose type is an error, or that has no type because a
        // declaration it reads did not resolve, is already reported: no
        // implementation is selected, and nothing more is reported.
        if matches!(input.expr.expr_type, None | Some(ExprType::Error)) {
            return;
        }
        let selected = overload::select(
            self.type_environment,
            self.function_environment,
            implementations,
            &input.expr,
        );
        let parameter = selected.as_ref().and_then(|name| {
            self.function_environment
                .get(name)?
                .parameters
                .iter()
                .find(|parameter| parameter.is_input_compatible())
                .map(|parameter| parameter.name.clone())
        });
        let (Some(selected), Some(parameter)) = (selected, parameter) else {
            let mut problem = Diagnostic::problem(
                Problem::OverloadNoImplementation,
                Label::span(f.name.span.clone(), "Overloaded function call"),
            )
            .with_context_id("function", &f.name);
            if let Some(type_name) =
                overload::argument_type_name(self.type_environment, &input.expr)
            {
                problem = problem.with_context_type("type", &type_name);
            }
            self.overload_problems.push(problem);
            return;
        };
        input.name = Id {
            span: input.name.span.clone(),
            ..parameter
        };
        f.name = Id {
            span: f.name.span.clone(),
            ..selected
        };
    }
}
