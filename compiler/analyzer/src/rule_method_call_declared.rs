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
    callee_resolution::{function_block_name, instance_type, CallParameters, FunctionBlocks},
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
        let symbols = self.context.symbols();
        if symbols.starts_at_ambiguous_name(&call.receiver, &self.scope.current()) {
            return;
        }
        // `THIS^.M()` resolves against the enclosing function block and
        // `SUPER^.M()` against its base, so a `SUPER^` call starts the
        // `EXTENDS` walk one block up. Where there is nothing to name,
        // `rule_self_reference_context` reports the receiver.
        let instance = match (&call.receiver.head, call.receiver.steps.as_slice()) {
            (PathHead::Named(id), []) => id,
            (PathHead::InList(_), _) | (_, [_, ..]) => {
                return self.check_variable_receiver_call(call, in_expression)
            }
            (PathHead::SelfRef(self_ref), []) => {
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
                .push(Self::through_interface(call, &interface));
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

    /// Checks `call`, whose receiver follows steps (`axis.drive.M()`,
    /// `ps[i]^.M()`), against the declared type of the variable the receiver
    /// is. A receiver through a dereference may refer to an instance of a
    /// block that extends that type, so a call of a method such a block
    /// overrides needs dynamic dispatch.
    fn check_variable_receiver_call(&mut self, call: &MethodCall, in_expression: bool) {
        let types = self.context.types();
        let receiver = &call.receiver;
        let type_id = variable_type::type_id(
            &receiver.to_variable(),
            self.context.symbols(),
            types,
            &self.scope.current(),
        );
        let interface = type_id
            .filter(|id| {
                types
                    .get_by_id(*id)
                    .is_some_and(|ty| ty.representation.is_interface())
            })
            .and_then(|id| types.name_of(id));
        if let Some(interface) = interface {
            self.diagnostics
                .push(Self::through_interface(call, interface));
            return;
        }
        let fb_type = type_id
            .and_then(|id| function_block_name(id, types))
            .filter(|fb_type| self.function_blocks.contains(fb_type));
        let Some(fb_type) = fb_type else {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::FunctionBlockNotInScope,
                    Label::span(receiver.span(), "Method receiver"),
                )
                .with_context("invocation", &receiver.to_string()),
            );
            return;
        };
        if self.is_member_instance(call, &fb_type) {
            return;
        }
        let resolves = self
            .function_blocks
            .resolve_method(&fb_type, &call.method)
            .is_some();
        if resolves && receiver.is_through_deref() {
            if let Some(overriding) = self
                .function_blocks
                .overriding_block(&fb_type, &call.method)
            {
                self.diagnostics.push(Diagnostic::not_implemented(Label::span(
                    call.span(),
                    format!(
                        "A call of the method {} through {receiver}, which may refer to an instance of {}, which overrides it, needs dynamic dispatch",
                        call.method, overriding.name
                    ),
                )));
                return;
            }
        }
        self.check_on_type(call, in_expression, &fb_type);
    }

    /// The call `call` through a variable of the interface `interface`, which
    /// needs dynamic dispatch: which method runs depends on the instance the
    /// variable refers to at run time.
    fn through_interface(call: &MethodCall, interface: &TypeName) -> Diagnostic {
        Diagnostic::not_implemented(Label::span(
            call.span(),
            format!(
                "A method call through the interface {interface} is recognized but not yet supported by IronPLC: it needs dynamic dispatch"
            ),
        ))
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
mod tests;
