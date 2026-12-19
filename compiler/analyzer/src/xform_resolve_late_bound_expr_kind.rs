//! Transformation rule that decides what a bare identifier, or a name with a
//! period in it, in an expression is: a variable or an enumerated value.
//!
//! The parser cannot tell `x := g;` (a variable) from `x := RUNNING;` (an
//! enumerated value), so it records the right-hand side as
//! `ExprKind::LateBound`. This pass decides, once, after the symbol
//! environment exists, with one rule:
//!
//! 1. If the symbol environment resolves the name to a variable the current
//!    scope may use ([`SymbolEnvironment::resolve_variable`]: searching
//!    outward, then the `EXTENDS` chain, then the globals), it is a variable.
//!    A variable in scope hides an enumerated value of the same name. A
//!    global the scope does not reach, because no `VAR_EXTERNAL` declares it
//!    and the dialect does not let a body use globals directly, hides
//!    nothing.
//! 2. Otherwise, if the name is a known enumeration value, it is an
//!    `EnumeratedValue` with no type name. The expression type pass gives it
//!    its type from the context it is used in.
//! 3. Otherwise it is a variable, so the undeclared-variable rule reports it.
//!
//! The same rule decides a bare identifier used as a structure or function
//! block member initializer, `(x := g)`.
//!
//! TwinCAT and CODESYS write a qualified enumerated value `Type.value`, or
//! `Lib.Type.value` with the library that declares the type. In an
//! expression the parser reads it as a field of a variable, as it reads
//! `fb.output` or `GVL.limit`. It is an enumerated value when the name
//! before the first period is not a variable the current scope may use and
//! `Type` is an enumeration (an alias of one included). Otherwise it stays a
//! variable. The value records the spelling (`EnumeratedValue::dotted`), so
//! `rule_dotted_enum_value_allowed` reports it without
//! `--allow-dotted-enum-value`, as it reports the spelling everywhere else.
//!
//! TwinCAT and CODESYS also write a function call with the library that
//! declares the function, `Lib.F(args)`. The parser reads it as a method
//! call, as it reads `instance.Method(args)`. It is a call of the function
//! `F` when nothing in scope declares the name `Lib` and `F` is a function.
//! This follows TwinCAT's search order for the first name of a dotted name:
//! local variables, then global variables, then the names of function
//! blocks, types and programs, and the namespaces of libraries last. So a
//! variable, instance or type named `Lib` keeps the call a method call. The
//! call records the prefix (`Function::qualifier`), so
//! `rule_qualified_name_allowed` reports it without `--allow-qualified-names`
//! and `rule_qualified_name_library` checks that it names the library that
//! declares the function. A function's name stays flat: the prefix takes no
//! part in finding it.
//!
//! The same rule decides what a call statement `F(args);` is. It is written
//! as a function block invocation is, so the parser reads it as an
//! `FbCall`. When `F` is a variable the current scope may use, it stays one:
//! a variable hides a function of the same name. Otherwise, when `F` is a
//! function, the statement calls the function and discards its result
//! (`StmtKind::FunctionCall`), which `rule_function_call_statement_allowed`
//! reports without `--allow-function-call-statement`. Otherwise it stays an
//! `FbCall`, which the function block invocation rule reports.
//!
//! A call statement written with a library prefix, `Lib.F(args);`, is
//! written as a method call statement is, so the parser reads it as a
//! `StmtKind::MethodCall`. It is decided as `Lib.F(args)` in an expression
//! is: when nothing in scope declares the name `Lib` and `F` is a function,
//! the statement calls the function and discards its result
//! (`StmtKind::FunctionCall`), recording the prefix. Both rules above then
//! report it: the prefix without `--allow-qualified-names`, the statement
//! without `--allow-function-call-statement`.
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::fold::Fold;
use ironplc_dsl::scope::ScopeNode;
use ironplc_dsl::textual::*;
use ironplc_dsl::{
    common::*,
    core::{Id, Located},
};
use std::collections::HashSet;

use crate::function_environment::FunctionEnvironment;
use crate::symbol_environment::{Resolution, ScopeTracker, SymbolEnvironment};
use crate::type_environment::TypeEnvironment;

pub fn apply(
    lib: Library,
    symbols: &SymbolEnvironment,
    types: &TypeEnvironment,
    functions: &FunctionEnvironment,
) -> Result<(Library, Vec<Diagnostic>), Vec<Diagnostic>> {
    let enum_values = collect_enum_values(&lib);

    let mut resolver = LateBoundResolver {
        symbols,
        types,
        functions,
        scope: ScopeTracker::default(),
        enum_values,
    };
    let result = resolver.fold_library(lib).map_err(|e| vec![e])?;

    Ok((result, Vec::new()))
}

/// Pre-scans the library to collect all known enumeration value names.
///
/// This enables resolving unqualified enum values (e.g., `RUNNING`) in
/// expression contexts where no enum type context is available, such as
/// comparisons (`State = RUNNING`) or boolean expressions.
///
/// The members of an inline enumeration (`state : (IDLE, RUNNING)`) are
/// collected from the variables of a program, function, function block or
/// method.
fn collect_enum_values(lib: &Library) -> HashSet<Id> {
    let mut values = HashSet::new();

    for element in &lib.elements {
        match element {
            LibraryElementKind::DataTypeDeclaration(DataTypeDeclarationKind::Enumeration(decl)) => {
                if let SpecificationKind::Inline(spec) = &decl.spec_init.spec {
                    for v in &spec.values {
                        values.insert(v.value.clone());
                    }
                }
            }
            LibraryElementKind::FunctionBlockDeclaration(fb) => {
                collect_enum_values_from_vars(&fb.variables, &mut values);
                for method in &fb.methods {
                    collect_enum_values_from_vars(&method.variables, &mut values);
                }
            }
            LibraryElementKind::ProgramDeclaration(prog) => {
                collect_enum_values_from_vars(&prog.variables, &mut values);
            }
            LibraryElementKind::FunctionDeclaration(func) => {
                collect_enum_values_from_vars(&func.variables, &mut values);
            }
            _ => {}
        }
    }

    values
}

fn collect_enum_values_from_vars(variables: &[VarDecl], values: &mut HashSet<Id>) {
    for var in variables {
        if let InitialValueAssignmentKind::EnumeratedValues(init) = &var.initializer {
            for v in &init.values {
                values.insert(v.value.clone());
            }
        }
    }
}

struct LateBoundResolver<'a> {
    symbols: &'a SymbolEnvironment,
    types: &'a TypeEnvironment,
    functions: &'a FunctionEnvironment,
    scope: ScopeTracker,
    // Known enumeration value names collected from type declarations
    enum_values: HashSet<Id>,
}

impl LateBoundResolver<'_> {
    /// Whether `name` names a variable the current scope may use.
    fn is_variable_in_scope(&self, name: &Id) -> bool {
        matches!(
            self.symbols.resolve_variable(name, &self.scope.current()),
            Resolution::Variable { .. }
        )
    }

    /// Resolves a late-bound identifier as either an enum value or variable.
    fn resolve_late_bound(&self, value: Id) -> ExprKind {
        if !self.is_variable_in_scope(&value) && self.enum_values.contains(&value) {
            ExprKind::EnumeratedValue(EnumeratedValue {
                type_name: None,
                value,
                dotted: false,
                explicit_value: None,
            })
        } else {
            ExprKind::Variable(Variable::Symbolic(SymbolicVariableKind::Named(
                NamedVariable { name: value },
            )))
        }
    }

    /// The enumerated value `variable` names when it is written `Type.value`
    /// or `Lib.Type.value`, the name before the first period is not a
    /// variable in scope, and `Type` is an enumeration.
    fn dotted_enumerated_value(&self, variable: &Variable) -> Option<EnumeratedValue> {
        let Variable::Symbolic(SymbolicVariableKind::Structured(StructuredVariable {
            record,
            field: value,
        })) = variable
        else {
            return None;
        };
        let (first, type_name) = match record.as_ref() {
            SymbolicVariableKind::Named(NamedVariable { name }) => (name, TypeName::from_id(name)),
            SymbolicVariableKind::Structured(StructuredVariable { record, field }) => {
                let SymbolicVariableKind::Named(NamedVariable { name: library }) = record.as_ref()
                else {
                    return None;
                };
                (library, TypeName::qualified(library.clone(), field.clone()))
            }
            _ => return None,
        };
        if self.is_variable_in_scope(first) || !self.types.is_enumeration(&type_name) {
            return None;
        }
        Some(EnumeratedValue {
            type_name: Some(type_name),
            value: value.clone(),
            dotted: true,
            explicit_value: None,
        })
    }

    /// `call` as the call of a function with a library prefix, when it is
    /// written `Lib.F(args)`, nothing in scope declares the name `Lib`, and
    /// `F` is a function. Otherwise `call` is given back: it stays a method
    /// call.
    fn library_function_call(&self, call: MethodCall) -> Result<Function, MethodCall> {
        let Some(prefix) = call.receiver.as_named() else {
            return Err(call);
        };
        let undeclared = matches!(
            self.symbols.resolve_variable(prefix, &self.scope.current()),
            Resolution::Undeclared
        );
        if !undeclared || !self.functions.contains(&call.method) {
            return Err(call);
        }
        Ok(Function {
            qualifier: Some(prefix.clone()),
            name: call.method,
            param_assignment: call.params,
        })
    }
}

impl Fold<Diagnostic> for LateBoundResolver<'_> {
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Diagnostic> {
        self.scope.enter(&node);
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }

    /// Resolves a bare identifier used as a structure or function-block
    /// member initializer value.
    ///
    /// `(x := g)` is one token in a position that accepts both an enumerated
    /// value and a variable reference, so the parser records it as
    /// `LateBound` rather than guessing. It is decided by the same rule as
    /// every other bare identifier.
    ///
    /// A variable reference becomes an `Expression` -- a value read at
    /// instantiation time, gated by `--allow-struct-initializer-expressions`
    /// (P4043). Anything else is an enumerated value, standard syntax that
    /// the gate must never see.
    fn fold_struct_initial_value_assignment_kind(
        &mut self,
        node: StructInitialValueAssignmentKind,
    ) -> Result<StructInitialValueAssignmentKind, Diagnostic> {
        match node {
            StructInitialValueAssignmentKind::LateBound(late_bound) => {
                Ok(match self.resolve_late_bound(late_bound.value) {
                    ExprKind::EnumeratedValue(value) => {
                        StructInitialValueAssignmentKind::EnumeratedValue(value)
                    }
                    resolved => StructInitialValueAssignmentKind::Expression(Expr::new(resolved)),
                })
            }
            // `(c := Type.value)` is read as an expression, which a dotted
            // enumerated value is not: it is a value of the member's
            // enumeration, checked as `(c := Type#value)` is.
            StructInitialValueAssignmentKind::Expression(expr) => {
                if let ExprKind::Variable(variable) = &expr.kind {
                    if let Some(value) = self.dotted_enumerated_value(variable) {
                        return Ok(StructInitialValueAssignmentKind::EnumeratedValue(value));
                    }
                }
                StructInitialValueAssignmentKind::Expression(expr).recurse_fold(self)
            }
            node => node.recurse_fold(self),
        }
    }

    fn fold_assignment(&mut self, node: Assignment) -> Result<Assignment, Diagnostic> {
        // A bare THIS^/SUPER^ is the target: it has no type of its own and is
        // not a value IronPLC supports. Report it, so the construct is not
        // silently accepted. A member (THIS^.x) is a structured variable.
        if let Variable::Symbolic(SymbolicVariableKind::SelfRef(self_ref)) = &node.target {
            return Err(Diagnostic::not_implemented(Label::span(
                self_ref.span(),
                format!(
                    "{} used as a value on its own is recognized but not yet supported by IronPLC",
                    self_ref.kind.spelling()
                ),
            )));
        }
        node.recurse_fold(self)
    }

    fn fold_stmt_kind(&mut self, node: StmtKind) -> Result<StmtKind, Diagnostic> {
        match node {
            // Only a name alone can name a function.
            StmtKind::FbCall(FbCall {
                instance:
                    InstancePath {
                        head: PathHead::Named(name),
                        steps,
                    },
                params,
                position,
            }) if steps.is_empty()
                && !self.is_variable_in_scope(&name)
                && self.functions.contains(&name) =>
            {
                StmtKind::FunctionCall(FunctionCallStatement {
                    call: Function::new(name, params),
                    position,
                })
                .recurse_fold(self)
            }
            // The arguments may hold calls of their own, so they are
            // resolved first.
            StmtKind::MethodCall(call) => {
                let call = self.fold_method_call(call)?;
                let position = call.position.clone();
                Ok(match self.library_function_call(call) {
                    Ok(call) => StmtKind::FunctionCall(FunctionCallStatement { call, position }),
                    Err(call) => StmtKind::MethodCall(call),
                })
            }
            other => other.recurse_fold(self),
        }
    }

    fn fold_expr_kind(&mut self, node: ExprKind) -> Result<ExprKind, Diagnostic> {
        match node {
            ExprKind::LateBound(late_bound) => Ok(self.resolve_late_bound(late_bound.value)),
            ExprKind::Variable(variable) => match self.dotted_enumerated_value(&variable) {
                Some(value) => Ok(ExprKind::EnumeratedValue(value)),
                None => ExprKind::Variable(variable).recurse_fold(self),
            },
            // The arguments may hold calls of their own, so they are
            // resolved first.
            ExprKind::MethodCall(call) => {
                let call = self.fold_method_call(call)?;
                Ok(self
                    .library_function_call(call)
                    .map_or_else(ExprKind::MethodCall, ExprKind::Function))
            }
            other => other.recurse_fold(self),
        }
    }
}

#[cfg(test)]
mod call_statement_tests;

#[cfg(test)]
mod qualified_call_statement_tests;

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use ironplc_dsl::common::*;
    use ironplc_dsl::textual::*;
    use ironplc_dsl::visitor::Visitor;
    use ironplc_parser::options::CompilerOptions;
    use rstest::rstest;

    use crate::test_helpers::{configuration_with_globals, parse_and_resolve_types_with_options};

    /// What a bare identifier became.
    #[derive(Debug, PartialEq)]
    enum Became {
        EnumeratedValue,
        Variable,
        /// A variable read through its reference (`REFERENCE TO`).
        Dereferenced,
        /// A variable whose address is taken (`ADR(x)`).
        Referenced,
        /// A structure initializer value that reads a variable.
        InitializerExpression,
        /// A structure initializer value that is an enumerated value.
        InitializerEnumeratedValue,
    }

    fn options() -> CompilerOptions {
        CompilerOptions {
            allow_fb_inheritance: true,
            allow_top_level_var_global: true,
            allow_reference_to: true,
            allow_adr: true,
            allow_pointer_to: true,
            allow_struct_initializer_expressions: true,
            ..CompilerOptions::default()
        }
    }

    /// What the value of each assignment and each structure initializer
    /// element of `program` became, in source order.
    fn became(program: &str) -> Vec<Became> {
        became_with(program, &options())
    }

    /// As [`became`], resolving `program` under `options`.
    fn became_with(program: &str, options: &CompilerOptions) -> Vec<Became> {
        struct Collect(Vec<Became>);
        impl Visitor<Infallible> for Collect {
            type Value = ();
            fn visit_assignment(&mut self, node: &Assignment) -> Result<(), Infallible> {
                self.0.push(match &node.value.kind {
                    ExprKind::EnumeratedValue(_) => Became::EnumeratedValue,
                    ExprKind::Variable(_) => Became::Variable,
                    ExprKind::Deref(inner) if matches!(inner.kind, ExprKind::Variable(_)) => {
                        Became::Dereferenced
                    }
                    ExprKind::Ref(_) => Became::Referenced,
                    other => panic!("unexpected value {other:?}"),
                });
                Ok(())
            }
            fn visit_struct_initial_value_assignment_kind(
                &mut self,
                node: &StructInitialValueAssignmentKind,
            ) -> Result<(), Infallible> {
                match node {
                    StructInitialValueAssignmentKind::Expression(_) => {
                        self.0.push(Became::InitializerExpression)
                    }
                    StructInitialValueAssignmentKind::EnumeratedValue(_) => {
                        self.0.push(Became::InitializerEnumeratedValue)
                    }
                    _ => {}
                }
                Ok(())
            }
        }
        let (library, _) = parse_and_resolve_types_with_options(program, options);
        let mut collect = Collect(vec![]);
        let _ = collect.walk(&library);
        collect.0
    }

    #[rstest]
    #[case::inline_enumeration(
        "FUNCTION_BLOCK FB VAR Color : (Red, Green, Blue); END_VAR Color := Green; END_FUNCTION_BLOCK"
    )]
    #[case::named_enumeration(
        "TYPE Colors : (Red, Green); END_TYPE
         FUNCTION_BLOCK FB VAR Color : Colors; END_VAR Color := Green; END_FUNCTION_BLOCK"
    )]
    #[case::enumeration_with_initial_value(
        "TYPE Colors : (Red, Green); END_TYPE
         FUNCTION_BLOCK FB VAR Color : Colors := Red; END_VAR Color := Green; END_FUNCTION_BLOCK"
    )]
    #[case::inline_enumeration_in_a_method(
        "FUNCTION_BLOCK FB METHOD M VAR t : (T0, T1) := T1; END_VAR t := T0; END_METHOD END_FUNCTION_BLOCK"
    )]
    // `ON` is a keyword that the parser also accepts as a name.
    // See https://github.com/ironplc/ironplc/issues/1944.
    #[case::keyword_named_member(
        "TYPE M : (Off, On); END_TYPE
         FUNCTION_BLOCK FB VAR c : M; END_VAR c := On; END_FUNCTION_BLOCK"
    )]
    fn apply_when_no_variable_has_the_name_then_enumerated_value(#[case] program: &str) {
        assert_eq!(vec![Became::EnumeratedValue], became(program));
    }

    /// A variable in scope hides an enumerated value of the same name,
    /// wherever the variable is declared.
    #[rstest]
    #[case::own_variable(
        "FUNCTION_BLOCK FB VAR b : BOOL; Error : BOOL; END_VAR b := Error; END_FUNCTION_BLOCK"
    )]
    #[case::method_input(
        "FUNCTION_BLOCK FB VAR b : BOOL; END_VAR METHOD M VAR_INPUT Error : BOOL; END_VAR b := Error; END_METHOD END_FUNCTION_BLOCK"
    )]
    #[case::method_local(
        "FUNCTION_BLOCK FB VAR b : BOOL; END_VAR METHOD M VAR Error : BOOL; END_VAR b := Error; END_METHOD END_FUNCTION_BLOCK"
    )]
    #[case::global(
        "VAR_GLOBAL Error : BOOL; END_VAR
         PROGRAM main VAR b : BOOL; END_VAR b := Error; END_PROGRAM"
    )]
    #[case::inherited_field(
        "FUNCTION_BLOCK FB_Base VAR Error : BOOL; END_VAR END_FUNCTION_BLOCK
         FUNCTION_BLOCK FB EXTENDS FB_Base VAR b : BOOL; END_VAR METHOD M b := Error; END_METHOD END_FUNCTION_BLOCK"
    )]
    #[case::property_set_input(
        "FUNCTION_BLOCK FB VAR b : BOOL; END_VAR PROPERTY Error : BOOL SET b := Error; END_SET END_PROPERTY END_FUNCTION_BLOCK"
    )]
    #[case::function_input(
        "FUNCTION F : BOOL VAR_INPUT Error : BOOL; END_VAR F := Error; END_FUNCTION"
    )]
    fn apply_when_a_variable_has_the_name_then_variable(#[case] program: &str) {
        // The enumeration is declared in front of every program.
        let program = format!("TYPE E_State : (Idle, Error); END_TYPE\n{program}");
        assert_eq!(vec![Became::Variable], became(&program));
    }

    /// Without top-level globals a body reaches a global only through a
    /// `VAR_EXTERNAL`, so a global it does not reach hides no enumerated
    /// value.
    #[rstest]
    #[case::not_reached("", Became::EnumeratedValue)]
    #[case::reached_through_external("VAR_EXTERNAL Error : BOOL; END_VAR", Became::Variable)]
    fn apply_when_strict_global_has_the_name_then_variable_only_through_external(
        #[case] external: &str,
        #[case] expected: Became,
    ) {
        let program = format!(
            "TYPE E_State : (Idle, Error); END_TYPE
             {}
             PROGRAM main {external} VAR b : BOOL; END_VAR b := Error; END_PROGRAM",
            configuration_with_globals("Error : BOOL;")
        );
        assert_eq!(
            vec![expected],
            became_with(&program, &CompilerOptions::default())
        );
    }

    /// The target being an enumeration does not make the name an enumerated
    /// value: the variable in scope still wins.
    #[test]
    fn apply_when_target_is_enumeration_and_variable_has_the_name_then_variable() {
        let program = "
TYPE E_State : (Idle, Error); END_TYPE
FUNCTION_BLOCK FB
VAR
    s : E_State;
    Error : E_State;
END_VAR
    s := Error;
END_FUNCTION_BLOCK";
        assert_eq!(vec![Became::Variable], became(program));
    }

    #[test]
    fn apply_when_name_is_neither_variable_nor_enumerated_value_then_variable() {
        let program = "
FUNCTION_BLOCK FB
VAR
    b : BOOL;
END_VAR
    b := Undeclared;
END_FUNCTION_BLOCK";
        assert_eq!(vec![Became::Variable], became(program));
    }

    #[rstest]
    #[case::global(
        "VAR_GLOBAL Error : E_State; END_VAR
         PROGRAM main VAR s : S := (x := Error); END_VAR END_PROGRAM",
        Became::InitializerExpression
    )]
    #[case::method_variable(
        "FUNCTION_BLOCK FB METHOD M VAR Error : E_State; s : S := (x := Error); END_VAR END_METHOD END_FUNCTION_BLOCK",
        Became::InitializerExpression
    )]
    #[case::enumerated_value(
        "PROGRAM main VAR s : S := (x := Error); END_VAR END_PROGRAM",
        Became::InitializerEnumeratedValue
    )]
    fn apply_when_structure_initializer_names_something_then_decided_like_any_name(
        #[case] program: &str,
        #[case] expected: Became,
    ) {
        let program = format!(
            "TYPE E_State : (Idle, Error); END_TYPE
             TYPE S : STRUCT x : E_State; END_STRUCT; END_TYPE
             {program}"
        );
        assert_eq!(vec![expected], became(&program));
    }

    /// `program`, after the types the dotted-name tests use.
    fn with_dotted_types(program: &str) -> String {
        format!(
            "TYPE E_State : (Idle, Error); END_TYPE
             TYPE E_Alias : E_State; END_TYPE
             TYPE S : STRUCT x : E_State; END_STRUCT; END_TYPE
             TYPE S2 : STRUCT Error : E_State; END_STRUCT; END_TYPE
             TYPE S3 : STRUCT E_State : S2; END_STRUCT; END_TYPE
             {program}"
        )
    }

    /// `Type.value` and `Lib.Type.value` name an enumerated value when no
    /// variable in scope has the first name and `Type` is an enumeration.
    #[rstest]
    #[case::assignment(
        "PROGRAM main VAR c : E_State; END_VAR c := E_State.Error; END_PROGRAM",
        Became::EnumeratedValue
    )]
    #[case::alias(
        "PROGRAM main VAR c : E_State; END_VAR c := E_Alias.Error; END_PROGRAM",
        Became::EnumeratedValue
    )]
    #[case::library_prefix(
        "PROGRAM main VAR c : E_State; END_VAR c := Lib.E_State.Error; END_PROGRAM",
        Became::EnumeratedValue
    )]
    #[case::structure_initializer(
        "PROGRAM main VAR s : S := (x := E_State.Error); END_VAR END_PROGRAM",
        Became::InitializerEnumeratedValue
    )]
    // A variable in scope wins, even when the name after it is an
    // enumeration.
    #[case::first_name_is_a_variable(
        "PROGRAM main VAR c : E_State; E_State : S2; END_VAR c := E_State.Error; END_PROGRAM",
        Became::Variable
    )]
    #[case::first_name_of_three_is_a_variable(
        "PROGRAM main VAR c : E_State; r : S3; END_VAR c := r.E_State.Error; END_PROGRAM",
        Became::Variable
    )]
    #[case::structure_initializer_reads_a_variable(
        "PROGRAM main VAR E_State : S2; s : S := (x := E_State.Error); END_VAR END_PROGRAM",
        Became::InitializerExpression
    )]
    #[case::not_an_enumeration(
        "PROGRAM main VAR c : E_State; END_VAR c := S.x; END_PROGRAM",
        Became::Variable
    )]
    #[case::undeclared(
        "PROGRAM main VAR c : E_State; END_VAR c := Nope.Error; END_PROGRAM",
        Became::Variable
    )]
    fn apply_when_dotted_name_then_enumerated_value_only_for_enumeration_not_in_scope(
        #[case] program: &str,
        #[case] expected: Became,
    ) {
        assert_eq!(vec![expected], became(&with_dotted_types(program)));
    }

    /// Implicit dereference and `ADR` need bare names to already be
    /// variables, so a variable named like an enumerated value must be one
    /// before they run.
    #[test]
    fn apply_when_reference_to_variable_has_the_name_then_read_through_the_reference() {
        let program = "
TYPE E_State : (Idle, Error); END_TYPE
PROGRAM main
VAR
    b : BOOL;
    target : BOOL;
    Error : REFERENCE TO BOOL;
END_VAR
    Error REF= target;
    b := Error;
END_PROGRAM";
        // `Error REF= target` binds the reference, then `b := Error` reads
        // through it.
        assert_eq!(
            vec![Became::Referenced, Became::Dereferenced],
            became(program)
        );
    }

    #[test]
    fn apply_when_method_reference_to_variable_has_the_name_then_read_through_the_reference() {
        let program = "
TYPE E_State : (Idle, Error); END_TYPE
FUNCTION_BLOCK FB
VAR
    b : BOOL;
END_VAR
METHOD M
VAR
    target : BOOL;
    Error : REFERENCE TO BOOL;
END_VAR
    Error REF= target;
    b := Error;
END_METHOD
END_FUNCTION_BLOCK";
        assert!(became(program).contains(&Became::Dereferenced));
    }

    #[test]
    fn apply_when_adr_operand_has_the_name_then_address_of_the_variable() {
        let program = "
TYPE E_State : (Idle, Error); END_TYPE
FUNCTION_BLOCK FB
VAR
    p : POINTER TO BOOL;
END_VAR
METHOD M
VAR
    Error : BOOL;
END_VAR
    p := ADR(Error);
END_METHOD
END_FUNCTION_BLOCK";
        assert_eq!(vec![Became::Referenced], became(program));
    }

    #[test]
    fn collect_enum_values_when_inline_enum_in_method_then_collects_members() {
        let program = "
FUNCTION_BLOCK FB_TEST
    METHOD M1 : DINT
        VAR
            t : (T0, T1) := T1;
        END_VAR
        IF t = T1 THEN
            M1 := 1;
        END_IF;
    END_METHOD
END_FUNCTION_BLOCK";
        let options = CompilerOptions {
            allow_fb_inheritance: true,
            ..CompilerOptions::default()
        };
        let library =
            ironplc_parser::parse_program(program, &ironplc_dsl::core::FileId::default(), &options)
                .unwrap();
        let values = super::collect_enum_values(&library);
        assert!(values.contains(&ironplc_dsl::core::Id::from("T0")));
        assert!(values.contains(&ironplc_dsl::core::Id::from("T1")));
    }

    /// Each call in `program`, in source order: `Lib.F` for a call of the
    /// function `F` written with the prefix `Lib`, `F` for one without, and
    /// `method` for a method call.
    fn calls(program: &str) -> Vec<String> {
        struct Collect(Vec<String>);
        impl Visitor<Infallible> for Collect {
            type Value = ();
            fn visit_expr_kind(&mut self, node: &ExprKind) -> Result<(), Infallible> {
                match node {
                    ExprKind::Function(f) => self.0.push(match &f.qualifier {
                        Some(prefix) => format!("{prefix}.{}", f.name),
                        None => f.name.to_string(),
                    }),
                    ExprKind::MethodCall(_) => self.0.push("method".to_string()),
                    _ => {}
                }
                node.recurse_visit(self)
            }
        }
        let (library, _) = parse_and_resolve_types_with_options(program, &options());
        let mut collect = Collect(Vec::new());
        let _ = collect.walk(&library);
        collect.0
    }

    /// The declarations the call tests use: a function `F` and a function
    /// block whose method is also named `F`.
    const CALLEES: &str = "
FUNCTION F : LREAL
VAR_INPUT a : LREAL; END_VAR
F := a;
END_FUNCTION
FUNCTION_BLOCK FB_Calc
METHOD F : LREAL
VAR_INPUT a : LREAL; END_VAR
F := a;
END_METHOD
END_FUNCTION_BLOCK";

    /// `Lib.F(args)` is a call of the function `F` only when nothing in scope
    /// declares `Lib`, following TwinCAT's search order for the first name:
    /// variables, then function block, type and program names, then library
    /// namespaces.
    #[rstest]
    #[case::library_prefix("x := Lib.F(1.0);", "", &["Lib.F"])]
    #[case::named_argument("x := Lib.F(a := 1.0);", "", &["Lib.F"])]
    #[case::argument_of_a_call("x := F(Lib.F(1.0));", "", &["F", "Lib.F"])]
    #[case::argument_of_a_prefixed_call("x := Lib.F(Lib.F(1.0));", "", &["Lib.F", "Lib.F"])]
    #[case::operand("x := 1.0 + Lib.F(1.0);", "", &["Lib.F"])]
    #[case::variable_in_scope("x := Lib.F(1.0);", "Lib : FB_Calc;", &["method"])]
    #[case::function_block_type_name("x := FB_Calc.F(1.0);", "", &["method"])]
    #[case::program_name("x := main.F(1.0);", "", &["method"])]
    #[case::not_a_function("x := Lib.G(1.0);", "", &["method"])]
    fn apply_when_dotted_call_then_function_call_only_when_prefix_not_in_scope(
        #[case] body: &str,
        #[case] variables: &str,
        #[case] expected: &[&str],
    ) {
        let program = format!(
            "{CALLEES}\nPROGRAM main VAR x : LREAL; {variables} END_VAR {body} END_PROGRAM"
        );
        assert_eq!(calls(&program), expected);
    }
}
