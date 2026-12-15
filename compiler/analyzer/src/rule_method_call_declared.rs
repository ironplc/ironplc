//! Semantic rule that a method call (`instance.MethodName(args)`, the
//! CODESYS/TwinCAT OOP extension) refers to a method that is actually
//! declared -- either directly on the instance's function block type, or
//! on a function block reached by following that type's `EXTENDS` chain.
//!
//! This is the static-dispatch resolution algorithm from ADR-0041 Phase 1:
//! walk the static type's own methods first, then its base, then the
//! base's base, and so on.
//!
//! ## Passes
//!
//! ```ignore
//! FUNCTION_BLOCK FB_Base
//!    METHOD Start
//!    END_METHOD
//! END_FUNCTION_BLOCK
//!
//! FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
//! END_FUNCTION_BLOCK
//!
//! PROGRAM main
//!    VAR
//!       inst : FB_Derived;
//!    END_VAR
//!    inst.Start();
//! END_PROGRAM
//! ```
//!
//! ## Fails (Method Not Declared Anywhere In The Chain)
//!
//! ```ignore
//! FUNCTION_BLOCK FB_Base
//! END_FUNCTION_BLOCK
//!
//! PROGRAM main
//!    VAR
//!       inst : FB_Base;
//!    END_VAR
//!    inst.Start();
//! END_PROGRAM
//! ```
use std::convert::Infallible;

use ironplc_dsl::{
    common::*,
    core::{Id, Located},
    diagnostic::{Diagnostic, Label},
    scope::ScopeNode,
    textual::*,
    visitor::Visitor,
};
use ironplc_problems::Problem;

use crate::{
    call_binding::bind,
    callee_resolution::{instance_type, CallParameters, FunctionBlocks},
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
    semantic_type::SemanticType,
    symbol_environment::ScopeTracker,
    variable_type,
};
use ironplc_parser::options::CompilerOptions;

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    options: &CompilerOptions,
) -> SemanticResult {
    let function_blocks = FunctionBlocks::from_library(lib, context.types());

    run_rule(
        RuleMethodCallDeclared::new(&function_blocks, context, options),
        lib,
    )
}

struct RuleMethodCallDeclared<'a> {
    function_blocks: &'a FunctionBlocks<'a>,
    context: &'a SemanticContext,

    /// Which call forms bind.
    options: &'a CompilerOptions,

    /// The scope the walk is in, which an instance is looked up from.
    scope: ScopeTracker,

    /// Whether the method call being visited is in expression position,
    /// where its value is used and the method must have a return type.
    in_expression: bool,

    diagnostics: Vec<Diagnostic>,
}

impl<'a> RuleMethodCallDeclared<'a> {
    fn new(
        function_blocks: &'a FunctionBlocks<'a>,
        context: &'a SemanticContext,
        options: &'a CompilerOptions,
    ) -> Self {
        Self {
            function_blocks,
            context,
            options,
            scope: ScopeTracker::default(),
            in_expression: false,
            diagnostics: Vec::new(),
        }
    }

    /// The interface type of the variable `name`, when it is a variable of
    /// an interface type.
    fn interface_of(&self, name: &Id) -> Option<TypeName> {
        let types = self.context.types();
        let id = self
            .context
            .symbols()
            .resolve_variable(name, &self.scope.current())
            .declared()?
            .type_id?;
        types
            .get_by_id(id)?
            .representation
            .is_interface()
            .then(|| types.name_of(id).cloned())
            .flatten()
    }

    /// Reports why `call`'s arguments do not bind, with the call forms
    /// `options` accepts, to `method`'s parameters, or else each input and
    /// `VAR_IN_OUT` the call does not supply (P4018): a method's inputs are
    /// fresh on every call, so a call supplies them all.
    fn check_assignments(
        options: &CompilerOptions,
        owner_label: &str,
        method: &MethodDeclaration,
        call: &MethodCall,
    ) -> Vec<Diagnostic> {
        let parameters = CallParameters::of_declaration(method);
        let diagnostics = crate::call_assignment_check::check_assignments(
            &parameters,
            Some(method.span()),
            call.span(),
            &call.params,
            &crate::call_assignment_check::AssignmentCheckLabels {
                call_label: "Method invocation",
                context_key: "method",
                owner_name: owner_label,
                decl_label: "Method declaration",
            },
            options,
        );
        if !diagnostics.is_empty() {
            return diagnostics;
        }
        let Ok(binding) = bind(&parameters, &call.params, options) else {
            return diagnostics;
        };
        let owner = owner_label.to_string();
        binding
            .omitted(&parameters)
            .into_iter()
            .map(|parameter| {
                Diagnostic::problem(
                    Problem::FunctionCallWrongArgCount,
                    Label::span(call.span(), "Method invocation"),
                )
                .with_context("method", &owner)
                .with_context_id("missing input", &parameter.name)
                .with_secondary(Label::span(method.span(), "Method declaration"))
            })
            .collect()
    }

    /// The diagnostic for a method call whose receiver is not a variable of a
    /// known function block type. Both the unknown-variable and the
    /// unknown-type cases report it, against the same instance name.
    fn not_in_scope(call: &MethodCall, instance: &Id) -> Diagnostic {
        Diagnostic::problem(
            Problem::FunctionBlockNotInScope,
            Label::span(call.span(), "Method invocation"),
        )
        .with_context_id("invocation", instance)
    }
}

impl DiagnosticVisitor for RuleMethodCallDeclared<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleMethodCallDeclared<'_> {
    type Value = ();

    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    fn visit_expr_kind(&mut self, node: &ExprKind) -> Result<Self::Value, Infallible> {
        if let ExprKind::MethodCall(call) = node {
            self.in_expression = true;
            return self.visit_method_call(call);
        }
        node.recurse_visit(self)
    }

    fn visit_method_call(&mut self, call: &MethodCall) -> Result<Self::Value, Infallible> {
        let in_expression = std::mem::replace(&mut self.in_expression, false);
        self.check_call(call, in_expression);
        // The arguments may hold method calls of their own.
        call.recurse_visit(self)
    }
}

impl RuleMethodCallDeclared<'_> {
    fn check_call(&mut self, call: &MethodCall, in_expression: bool) {
        // `THIS^.M()` resolves against the enclosing function block and
        // `SUPER^.M()` against its base, so a `SUPER^` call starts the
        // `EXTENDS` walk one block up. Where there is nothing to name,
        // `rule_self_reference_context` reports the receiver.
        let instance = match (&call.receiver.head, call.receiver.steps.as_slice()) {
            (ReceiverHead::Named(id), []) => id,
            // The parser writes no step yet (#1422).
            (_, [_, ..]) => return,
            (ReceiverHead::SelfRef(self_ref), []) => {
                let scope = self.scope.current();
                if let Some(fb_type) = self.context.symbols().self_type(&scope, self_ref.kind) {
                    if self.is_member_instance(call, &fb_type) {
                        return;
                    }
                    if self_ref.kind == SelfRefKind::This {
                        if let Some(overriding) = self
                            .function_blocks
                            .overriding_block(&fb_type, &call.method)
                        {
                            self.diagnostics.push(Self::needs_dynamic_dispatch(
                                call,
                                &fb_type,
                                &overriding.name,
                            ));
                            return;
                        }
                    }
                    self.check_on_type(call, in_expression, &fb_type);
                }
                return;
            }
        };

        // A call through an interface needs dynamic dispatch: which method
        // runs depends on the instance the variable refers to at run time.
        if let Some(interface) = self.interface_of(instance) {
            self.diagnostics
                .push(Diagnostic::not_implemented(Label::span(
                    call.span(),
                    format!(
                        "A method call through the interface {interface} is recognized but not yet supported by IronPLC: it needs dynamic dispatch"
                    ),
                )));
            return;
        }

        let fb_type = instance_type(
            instance,
            &self.scope.current(),
            self.context.symbols(),
            self.context.types(),
        );
        let Some(fb_type) = fb_type else {
            self.diagnostics.push(Self::not_in_scope(call, instance));
            return;
        };

        if !self.function_blocks.contains(&fb_type) {
            self.diagnostics.push(Self::not_in_scope(call, instance));
            return;
        }

        if self.is_member_instance(call, &fb_type) {
            return;
        }
        self.check_on_type(call, in_expression, &fb_type);
    }

    /// The call `call` through `THIS^` in `fb_type`, of a method the block
    /// `overriding`, which extends `fb_type`, overrides: on an instance of
    /// `overriding` it calls the override, which takes dynamic dispatch
    /// (ADR-0041 Phase 2), so it is not supported yet.
    fn needs_dynamic_dispatch(
        call: &MethodCall,
        fb_type: &TypeName,
        overriding: &TypeName,
    ) -> Diagnostic {
        Diagnostic::not_implemented(Label::span(
            call.span(),
            format!(
                "A call in {fb_type}, on its own instance, of the method {}, which {overriding} overrides, needs dynamic dispatch",
                call.method
            ),
        ))
    }

    /// Whether `receiver.name(...)` invokes a function block instance that
    /// `fb_type` declares rather than a method: `THIS^.inner(i := 1)` and
    /// `inst.inner(i := 1)`. TwinCAT accepts both. The arguments are not
    /// checked against the instance's inputs here.
    fn is_member_instance(&self, call: &MethodCall, fb_type: &TypeName) -> bool {
        if self
            .function_blocks
            .resolve_method(fb_type, &call.method)
            .is_some()
        {
            return false;
        }
        variable_type::member_of_block(fb_type, &call.method, self.context.symbols())
            .and_then(|member| member.type_id)
            .and_then(|id| self.context.types().get_by_id(id))
            .is_some_and(|ty| matches!(ty.representation, SemanticType::FunctionBlock { .. }))
    }

    /// Checks `call` against the methods of `fb_type` and its `EXTENDS`
    /// chain: the method exists, has a result where one is used, and gets
    /// the arguments it declares.
    fn check_on_type(&mut self, call: &MethodCall, in_expression: bool, fb_type: &TypeName) {
        match self.function_blocks.resolve_method(fb_type, &call.method) {
            None => self.diagnostics.push(
                Diagnostic::problem(
                    Problem::MethodNotFound,
                    Label::span(call.span(), "Method invocation"),
                )
                .with_context_type("function block", fb_type)
                .with_context_id("method", &call.method),
            ),
            Some((owning_fb, method)) => {
                let owner_label = format!("{}.{}", owning_fb.name, method.name);
                if in_expression && method.return_type.is_none() {
                    self.diagnostics.push(
                        Diagnostic::problem(
                            Problem::MethodCallWithoutReturnValue,
                            Label::span(call.span(), "Method invocation in an expression"),
                        )
                        .with_context_id("method", &method.name),
                    );
                }
                let diagnostics = Self::check_assignments(self.options, &owner_label, method, call);
                self.diagnostics.extend(diagnostics);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::{
        diagnostic_codes, fb_inheritance_options, rule_diagnostics, NOT_IMPLEMENTED_CODE,
    };
    use spec_test_macro::spec_test;

    rule_ok!(
        apply_when_method_declared_on_own_type_then_ok,
        "
FUNCTION_BLOCK FB_Motor
VAR
    bRunning : BOOL;
END_VAR
METHOD Start
    bRunning := TRUE;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.Start();
END_PROGRAM",
        fb_inheritance_options()
    );

    rule_ok!(
        apply_when_method_declared_on_base_via_extends_then_ok,
        "
FUNCTION_BLOCK FB_Base
METHOD Start
    ;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Derived;
END_VAR
m.Start();
END_PROGRAM",
        fb_inheritance_options()
    );

    rule_ok!(
        apply_when_method_declared_two_levels_up_extends_chain_then_ok,
        "
FUNCTION_BLOCK FB_Base
METHOD Start
    ;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Mid EXTENDS FB_Base
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Mid
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Derived;
END_VAR
m.Start();
END_PROGRAM",
        fb_inheritance_options()
    );

    rule_ok!(
        apply_when_this_and_super_methods_called_then_ok,
        "
FUNCTION_BLOCK FB_Base
METHOD Stop : BOOL
    Stop := TRUE;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Motor EXTENDS FB_Base
VAR
    ok : BOOL;
END_VAR
METHOD Start
VAR_INPUT
    speed : INT;
END_VAR
END_METHOD
METHOD Run
    THIS^.Start(speed := 3);
    ok := THIS^.Stop();
    ok := SUPER^.Stop();
END_METHOD
END_FUNCTION_BLOCK",
        fb_inheritance_options()
    );

    rule_err!(
        apply_when_this_method_not_declared_then_error,
        "
FUNCTION_BLOCK FB_Motor
METHOD Run
    THIS^.Nope();
END_METHOD
END_FUNCTION_BLOCK",
        [Problem::MethodNotFound],
        fb_inheritance_options()
    );

    rule_err!(
        apply_when_super_method_only_on_derived_then_error,
        "
FUNCTION_BLOCK FB_Base
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Motor EXTENDS FB_Base
METHOD Start
END_METHOD
METHOD Run
    SUPER^.Start();
END_METHOD
END_FUNCTION_BLOCK",
        [Problem::MethodNotFound],
        fb_inheritance_options()
    );

    #[spec_test(REQ_CB_analyzer_068)]
    fn apply_when_this_call_of_method_a_derived_block_overrides_then_p9999() {
        let program = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Inc
    n := n + 1;
END_METHOD
METHOD Twice
    THIS^.Inc();
END_METHOD
    THIS^.Inc();
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Mid EXTENDS FB_Base
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Leaf EXTENDS FB_Mid
METHOD Inc
    n := n + 10;
END_METHOD
END_FUNCTION_BLOCK";

        let errors = rule_diagnostics(apply, program, &fb_inheritance_options());

        assert_eq!(
            diagnostic_codes(&errors),
            [NOT_IMPLEMENTED_CODE, NOT_IMPLEMENTED_CODE]
        );
        assert!(errors[0]
            .primary
            .message
            .contains("which FB_Leaf overrides, needs dynamic dispatch"));
    }

    rule_ok!(
        apply_when_this_call_of_method_no_derived_block_overrides_then_ok,
        "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Inc
    n := n + 1;
END_METHOD
    THIS^.Inc();
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Leaf EXTENDS FB_Base
END_FUNCTION_BLOCK",
        fb_inheritance_options()
    );

    #[spec_test(REQ_CB_analyzer_068)]
    fn apply_when_bare_call_of_method_a_derived_block_overrides_then_p9999() {
        let program = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Inc
    n := n + 1;
END_METHOD
    Inc();
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
METHOD Inc
    n := n + 10;
END_METHOD
END_FUNCTION_BLOCK";

        let errors = rule_diagnostics(apply, program, &fb_inheritance_options());

        assert_eq!(diagnostic_codes(&errors), [NOT_IMPLEMENTED_CODE]);
        assert!(errors[0]
            .primary
            .message
            .contains("of the method Inc, which FB_Derived overrides"));
    }

    #[spec_test(REQ_CB_analyzer_068)]
    fn apply_when_super_call_of_method_the_calling_block_overrides_then_ok() {
        let program = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Inc
    n := n + 1;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Leaf EXTENDS FB_Base
METHOD Inc
    SUPER^.Inc();
    n := n * 2;
END_METHOD
END_FUNCTION_BLOCK";

        let errors = rule_diagnostics(apply, program, &fb_inheritance_options());

        assert!(errors.is_empty());
    }

    #[test]
    fn apply_when_method_called_through_interface_then_p9999() {
        let program = "
INTERFACE I_Comm
METHOD Send : BOOL
END_METHOD
END_INTERFACE

FUNCTION_BLOCK FB_Device
VAR
    comm : I_Comm;
    ok : BOOL;
END_VAR
    ok := comm.Send();
END_FUNCTION_BLOCK";

        let errors = rule_diagnostics(apply, program, &fb_inheritance_options());

        assert_eq!(diagnostic_codes(&errors), [NOT_IMPLEMENTED_CODE]);
    }

    rule_err!(
        apply_when_method_not_declared_anywhere_then_error,
        "
FUNCTION_BLOCK FB_Motor
VAR
    bRunning : BOOL;
END_VAR
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.Start();
END_PROGRAM",
        [Problem::MethodNotFound],
        fb_inheritance_options()
    );

    rule_err_at!(
        apply_when_method_call_has_wrong_arg_count_then_error,
        "
FUNCTION_BLOCK FB_Motor
METHOD SetSpeed
VAR_INPUT
    rSpeed : REAL;
END_VAR
    ;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.SetSpeed(1.0, 2.0);
END_PROGRAM",
        Problem::FunctionInvocationRequiresFormal,
        "m.SetSpeed(1.0, 2.0)",
        fb_inheritance_options()
    );

    rule_err!(
        apply_when_two_undeclared_methods_called_then_reports_both,
        "
FUNCTION_BLOCK FB_Motor
METHOD Start
    ;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.NopeOne();
m.NopeTwo();
END_PROGRAM",
        [Problem::MethodNotFound; 2],
        fb_inheritance_options()
    );

    // ---------------------------------------------------------------------
    // Method calls in expression position.
    // ---------------------------------------------------------------------

    rule_ok!(
        apply_when_method_with_return_type_called_in_expression_then_ok,
        "
FUNCTION_BLOCK FB_Motor
METHOD IsRunning : BOOL
    IsRunning := TRUE;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
    b : BOOL;
END_VAR
b := m.IsRunning();
END_PROGRAM",
        fb_inheritance_options()
    );

    rule_ok!(
        /// The value is discarded, as in CODESYS and TwinCAT.
        apply_when_method_with_return_type_called_as_statement_then_ok,
        "
FUNCTION_BLOCK FB_Motor
METHOD IsRunning : BOOL
    IsRunning := TRUE;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.IsRunning();
END_PROGRAM",
        fb_inheritance_options()
    );

    rule_err!(
        apply_when_method_without_return_type_called_in_expression_then_error,
        "
FUNCTION_BLOCK FB_Motor
METHOD Start
    ;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
    b : BOOL;
END_VAR
b := m.Start();
END_PROGRAM",
        [Problem::MethodCallWithoutReturnValue],
        fb_inheritance_options()
    );

    rule_err!(
        /// A method called in an argument of a statement call is in expression
        /// position, even though the outer call is not.
        apply_when_void_method_is_argument_of_statement_call_then_error,
        "
FUNCTION_BLOCK FB_Motor
METHOD Start
    ;
END_METHOD
METHOD SetRunning
VAR_INPUT
    b : BOOL;
END_VAR
    ;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.SetRunning(m.Start());
END_PROGRAM",
        [Problem::MethodCallWithoutReturnValue],
        fb_inheritance_options()
    );

    rule_err!(
        /// Arguments are checked like any other call: before method calls could
        /// appear in expressions, this rule never looked inside them.
        apply_when_undeclared_method_is_argument_then_error,
        "
FUNCTION_BLOCK FB_Motor
METHOD Scaled : REAL
VAR_INPUT
    factor : REAL;
END_VAR
    Scaled := factor;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
    v : REAL;
END_VAR
v := m.Scaled(m.Nope());
END_PROGRAM",
        [Problem::MethodNotFound],
        fb_inheritance_options()
    );

    /// A program calling `call` on an instance of a block whose method `M`
    /// declares an in-out between two inputs, the second with an initial
    /// value.
    fn method_call(call: &str) -> String {
        format!(
            "
FUNCTION_BLOCK FB
METHOD M
VAR_INPUT a : DINT; END_VAR
VAR_IN_OUT io : DINT; END_VAR
VAR_INPUT b : DINT := 7; END_VAR
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR inst : FB; t : DINT; END_VAR
{call}
END_PROGRAM"
        )
    }

    rule_ok!(
        apply_when_method_named_out_of_declaration_order_then_ok,
        &method_call("inst.M(b := 2, io := t, a := 1);"),
        fb_inheritance_options()
    );

    rule_err!(
        /// An initial value is not a default: a method's inputs are fresh on
        /// every call.
        #[spec_test(REQ_CB_analyzer_051)]
        apply_when_method_input_omitted_then_wrong_arg_count,
        &method_call("inst.M(a := 1, io := t);"),
        [Problem::FunctionCallWrongArgCount],
        fb_inheritance_options()
    );

    rule_err!(
        #[spec_test(REQ_CB_analyzer_051)]
        apply_when_method_inputs_and_in_out_omitted_then_wrong_arg_count_for_each,
        &method_call("inst.M();"),
        [Problem::FunctionCallWrongArgCount; 3],
        fb_inheritance_options()
    );

    rule_err!(
        /// A positional argument binds to a `VAR_INPUT`, never to a
        /// `VAR_IN_OUT`, so the in-out is omitted.
        #[spec_test(REQ_CB_analyzer_029)]
        apply_when_method_positional_then_in_out_omitted,
        &method_call("inst.M(1, 2);"),
        [Problem::FunctionCallWrongArgCount],
        fb_inheritance_options()
    );

    rule_err!(
        #[spec_test(REQ_CB_analyzer_024)]
        apply_when_method_input_named_twice_then_duplicate,
        &method_call("inst.M(a := 1, a := 3, io := t, b := 2);"),
        [Problem::FunctionCallDuplicateNamedArg],
        fb_inheritance_options()
    );

    rule_err!(
        /// The call's shape is in doubt, so nothing is said about what it
        /// omits.
        #[spec_test(REQ_CB_analyzer_023)]
        apply_when_method_mixed_then_only_mixed,
        &method_call("inst.M(1, io := t);"),
        [Problem::FunctionCallMixedArgTypes],
        fb_inheritance_options()
    );

    rule_err!(
        #[spec_test(REQ_CB_analyzer_051)]
        apply_when_inherited_method_input_omitted_then_wrong_arg_count,
        "
FUNCTION_BLOCK FB_Base
METHOD Scale : DINT
VAR_INPUT v : DINT; k : DINT; END_VAR
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
END_FUNCTION_BLOCK
PROGRAM main
VAR d : FB_Derived; r : DINT; END_VAR
r := d.Scale(v := 1);
END_PROGRAM",
        [Problem::FunctionCallWrongArgCount],
        fb_inheritance_options()
    );

    /// The options that bind positional inputs before named ones, with
    /// methods.
    fn positional_prefix() -> CompilerOptions {
        CompilerOptions {
            allow_positional_prefix_call: true,
            ..fb_inheritance_options()
        }
    }

    rule_ok!(
        /// The prefix binds to `VAR_INPUT`s only, so `b` is the second.
        #[spec_test(REQ_CB_analyzer_063)]
        apply_when_method_positional_prefix_allowed_then_ok,
        &method_call("inst.M(1, 2, io := t);"),
        positional_prefix()
    );

    rule_err!(
        /// A method's inputs are fresh on every call, so the prefix form
        /// supplies them all as a formal call does.
        #[spec_test(REQ_CB_analyzer_063)]
        apply_when_method_positional_prefix_omits_input_then_wrong_arg_count,
        &method_call("inst.M(1, io := t);"),
        [Problem::FunctionCallWrongArgCount],
        positional_prefix()
    );

    rule_err!(
        #[spec_test(REQ_CB_analyzer_064)]
        apply_when_method_positional_after_named_then_only_mixed,
        &method_call("inst.M(io := t, 1);"),
        [Problem::FunctionCallMixedArgTypes],
        positional_prefix()
    );

    rule_err!(
        #[spec_test(REQ_CB_analyzer_065)]
        apply_when_method_named_input_bound_by_position_then_duplicate,
        &method_call("inst.M(1, a := 2, io := t, b := 3);"),
        [Problem::FunctionCallDuplicateNamedArg],
        positional_prefix()
    );

    rule_err!(
        #[spec_test(REQ_CB_analyzer_066)]
        apply_when_method_positional_prefix_more_than_inputs_then_requires_formal,
        &method_call("inst.M(1, 2, 3, io := t);"),
        [Problem::FunctionInvocationRequiresFormal],
        positional_prefix()
    );
}
