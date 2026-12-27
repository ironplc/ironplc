//! A set of traits and functions for visiting all nodes in a library.
//!
//! To use the visitor, define a struct and implement the Visitor trait
//! for the struct.
//!
//! Visitor trait functions call functions that implement walking through
//! the library. Selectively call this functions to selectively descend
//! into the library.
//!
//! # Example
//!
//! ```
//! use ironplc_dsl::common::FunctionDeclaration;
//! use ironplc_dsl::diagnostic::Diagnostic;
//! use ironplc_dsl::visitor::{ Visitor };
//!
//! struct Dummy {}
//! impl Dummy {
//!   fn do_work() {}
//! }
//!
//! impl Visitor<Diagnostic> for Dummy {
//!     type Value = ();
//!
//!     fn visit_function_declaration(&mut self, node: &FunctionDeclaration) -> Result<Self::Value, Diagnostic> {
//!         // Do something custom before visiting the FunctionDeclaration node
//!         Dummy::do_work();
//!
//!         // Continue the recursion
//!         node.recurse_visit(self)
//!     }
//! }
//! ```

use crate::common::*;
use crate::configuration::*;
use crate::core::{Id, SourceSpan};
use crate::scope::ScopeNode;
use crate::sfc::*;
use crate::textual::*;
use crate::time::*;
use paste::paste;

/// Defines a macro for the `Visitor` trait that dispatches visiting
/// to a function. In other words, creates a function of the form:
///
/// ```ignore
///
/// fn visit_type_name(&mut self, node: &TypeName) -> Result<Self::Value, E> {
///    TypeName::recurse_visit(self, node)
/// }
/// ```
///
///  The visitor generally dispatches to a dedicated function so that
/// implementations can re-use the behavior.
macro_rules! dispatch {
    ($struct_name:ident) => {
        paste! {
            fn [<visit_ $struct_name:snake >](&mut self, node: &$struct_name) -> Result<Self::Value, E> {
                $struct_name::recurse_visit(&node, self)
            }
        }
    };
}

/// Defines a macro for the `Visitor` trait that returns `Ok`.
/// In other words, creates a function of the form:
///
/// ```ignore
/// fn visit_type_name(&mut self, node: &TypeName) -> Result<Self::Value, E> {
///    Ok(Self::Value::default())
/// }
/// ```
///
///  The visitor generally dispatches to a dedicated function so that
/// implementations can re-use the behavior.
macro_rules! leaf {
    ($struct_name:ident) => {
        paste! {
            fn [<visit_ $struct_name:snake >](&mut self, _node: &$struct_name) -> Result<Self::Value, E> {
                Ok(Self::Value::default())
            }
        }
    };
}

/// Defines a visitor for the object tree. The default visitor recursively
/// walks to visit items in the tree.
///
/// Functions in the visitor are named based snake-case variant of the element
/// name. For example, the `Id` element's visitor function is `visit_id`.
pub trait Visitor<E> {
    /// Value produced by this visitor when the result is not an error.
    ///
    /// The returned value is usually not meaningful because no guarantee
    /// is provided when returning from vectors of objects.
    type Value: Default;

    fn walk(&mut self, node: &Library) -> Result<Self::Value, E> {
        node.recurse_visit(self)
    }

    /// Called when the traversal enters a declaration that opens a scope.
    ///
    /// The derived `recurse_visit` of a `#[recurse(scope)]` declaration
    /// calls this before visiting the declaration's contents and calls
    /// `exit_scope` after, including when the contents return an error,
    /// so the pair can never be left unbalanced by an early return. The
    /// pair fires if and only if the traversal recurses: a visitor that
    /// overrides the declaration's `visit_*` and returns without calling
    /// `recurse_visit` opens no scope, which is correct, because it
    /// visited nothing.
    ///
    /// `node` borrows the declaration for the duration of the call only;
    /// copy out what the scope needs rather than retaining it.
    fn enter_scope(&mut self, _node: ScopeNode<'_>) -> Result<(), E> {
        Ok(())
    }

    /// Called when the traversal leaves a declaration that opens a scope.
    ///
    /// Takes no argument and cannot fail: it runs on the error path, and
    /// a visitor that needs to know what it is closing already has the
    /// stack it pushed in `enter_scope`.
    fn exit_scope(&mut self) {}

    // Declarations from Core

    leaf!(SourceSpan);

    // 2.1.2.
    dispatch!(Id);

    // Declarations from Common

    dispatch!(Integer);
    dispatch!(IntegerRef);

    dispatch!(SignedInteger);
    dispatch!(SignedIntegerRef);
    dispatch!(ConstantRef);

    // 2.2.1
    dispatch!(IntegerLiteral);
    dispatch!(TypedInteger);

    // 2.2.1
    leaf!(RealLiteral);

    // 2.2.2
    leaf!(BooleanLiteral);

    // 2.2.2
    leaf!(CharacterStringLiteral);

    // 2.2.3
    leaf!(DurationLiteral);

    // 2.2.3.2
    leaf!(TimeOfDayLiteral);

    // 2.2.3.2
    leaf!(DateLiteral);

    // 2.2.3.2
    leaf!(DateAndTimeLiteral);

    // 2.2.1
    leaf!(BitStringLiteral);

    dispatch!(TypeName);

    // 2.2
    dispatch!(ConstantKind);

    // 2.3.3.1
    dispatch!(DataTypeDeclarationKind);

    // 2.3.3.1
    dispatch!(LateBoundDeclaration);

    // 2.3.3.1
    dispatch!(EnumerationDeclaration);

    dispatch!(InitialValueAssignmentKind);

    // 2.4.3.2
    dispatch!(EnumeratedSpecificationInit);

    // 2.4.3.2
    dispatch!(EnumeratedSpecificationValues);

    // 2.4.3.2
    dispatch!(StructInitialValueAssignmentKind);

    // 2.3.3.1
    dispatch!(EnumeratedValue);

    // 2.3.3.1
    dispatch!(SubrangeDeclaration);

    // 2.3.3.1
    dispatch!(SubrangeSpecificationKind);

    // 2.3.3.1
    dispatch!(SubrangeSpecification);

    // 2.3.3.1
    dispatch!(SimpleDeclaration);

    // 2.3.3.1
    dispatch!(ArrayDeclaration);

    dispatch!(ArrayInitialElementKind);

    dispatch!(Repeated);

    // 2.3.3.1
    dispatch!(StructureDeclaration);

    // 2.3.3.1
    dispatch!(StructureElementDeclaration);

    // 2.3.3.1
    dispatch!(StructureInitializationTypeDeclaration);

    // 2.3.3.1
    dispatch!(StructureInitializationDeclaration);

    // 2.3.3.1
    dispatch!(StructureElementInit);

    // 2.3.3.1
    dispatch!(StringDeclaration);

    dispatch!(ReferenceTarget);
    dispatch!(ReferenceSpec);
    dispatch!(ReferenceDeclaration);
    dispatch!(ReferenceInitializer);
    dispatch!(ReferenceInitialValue);

    dispatch!(ArraySpecificationKind);

    dispatch!(ArrayElementType);

    dispatch!(ArraySubranges);

    dispatch!(ArrayBounds);

    dispatch!(VariableBound);

    // 2.4.2.1
    dispatch!(Subrange);

    dispatch!(ProgramAccessDecl);

    // 2.4.3
    dispatch!(VarDecl);

    // 2.4.3.1
    dispatch!(AddressAssignment);

    // 2.4.3.2
    dispatch!(SimpleInitializer);

    // Expression-valued initializer (extension)
    dispatch!(SimpleExprInitializer);
    dispatch!(LateResolvedInitializer);
    dispatch!(LateResolvedInitialValue);

    // 2.4.3.1 and 2.4.3.2
    dispatch!(StringInitializer);
    dispatch!(StringExprInitializer);

    // 2.4.3.2
    dispatch!(EnumeratedValuesInitializer);

    // 2.4.3.2
    dispatch!(FunctionBlockInitialValueAssignment);

    dispatch!(InterfaceInitializer);

    dispatch!(FunctionBlockCallInitializer);

    // 2.4.3.2
    dispatch!(ArrayInitialValueAssignment);

    // 2.4.3.2
    dispatch!(SubrangeInitialValueAssignment);

    dispatch!(VariableSpecificationKind);

    dispatch!(StringSpecification);

    // 2.4.3.2 (TODO - where?)
    dispatch!(EnumeratedSpecificationKind);

    dispatch!(EnumeratedInitialValueAssignment);

    dispatch!(VariableIdentifier);

    dispatch!(DirectVariableIdentifier);

    dispatch!(LibraryElementKind);

    // Extension
    dispatch!(GlobalVariableList);

    dispatch!(FunctionReturnType);
    dispatch!(SubrangeReturnType);
    dispatch!(ReferenceReturnType);

    // 2.5.1
    dispatch!(FunctionDeclaration);

    // 2.5.2
    dispatch!(FunctionBlockDeclaration);

    // OOP extension
    dispatch!(FunctionBlockOop);
    dispatch!(MethodDeclaration);
    dispatch!(PropertyDeclaration);
    dispatch!(MethodPrototype);
    dispatch!(PropertyPrototype);

    dispatch!(FunctionBlockBodyKind);

    // OOP extension
    dispatch!(InterfaceDeclaration);

    // 2.5.3
    dispatch!(ProgramDeclaration);

    // Declarations from Sfc

    // 2.6
    dispatch!(Sfc);

    // 2.6
    dispatch!(Network);

    // 2.6.2
    dispatch!(ElementKind);

    // 2.6.2
    dispatch!(Step);

    // 2.6.3
    dispatch!(Transition);

    // 2.6.4
    dispatch!(Action);

    dispatch!(ActionQualifier);

    dispatch!(ActionTimeKind);

    dispatch!(ActionAssociation);

    // Declarations from Configuration

    // 2.7.1
    dispatch!(ResourceDeclaration);

    // 2.7.1
    dispatch!(ProgramConfiguration);

    // 2.7.2
    dispatch!(ConfigurationDeclaration);

    // 2.7.2
    dispatch!(AccessDeclaration);

    // 2.7.2
    dispatch!(AccessPathKind);

    // 2.7.2
    dispatch!(DirectAccessPath);

    // 2.7.2
    dispatch!(SymbolicAccessPath);

    // 2.7.1
    dispatch!(DataSourceKind);

    // 2.7.2
    dispatch!(TaskConfiguration);

    dispatch!(FunctionBlockTask);

    dispatch!(ProgramConnectionSource);

    dispatch!(ProgramConnectionSourceKind);

    dispatch!(ProgramConnectionSink);

    dispatch!(ProgramConnectionSinkKind);

    dispatch!(GlobalVarReference);

    dispatch!(FunctionBlockInit);

    dispatch!(LocatedVarInit);

    // Declarations from Textual

    // 3
    dispatch!(Statements);

    dispatch!(Variable);

    dispatch!(SymbolicVariableKind);

    // 3.2.3
    dispatch!(FbCall);
    dispatch!(FunctionCallStatement);
    dispatch!(MethodCall);
    dispatch!(BaseBodyCall);

    /// See [`InstancePath::recurse_visit_as_reference`].
    fn visit_instance_path(&mut self, node: &InstancePath) -> Result<Self::Value, E> {
        node.recurse_visit_as_reference(self)
    }
    dispatch!(PathHead);
    dispatch!(PathStep);

    // 3.2.3
    dispatch!(PositionalInput);

    // 3.2.3
    dispatch!(NamedInput);

    // 3.2.3
    dispatch!(Output);

    // 3.2.3
    dispatch!(ParamAssignmentKind);

    dispatch!(StmtKind);

    // 3.3.1
    dispatch!(CompareExpr);

    // 3.3.1
    dispatch!(BinaryExpr);

    // 3.3.1
    dispatch!(UnaryExpr);

    dispatch!(ImplicitConversion);
    dispatch!(OmittedInput);

    dispatch!(Function);

    dispatch!(LateBound);

    dispatch!(Expr);

    dispatch!(ExprKind);

    // 3.3.2.1
    dispatch!(Assignment);

    // 3.3.2.3
    dispatch!(If);
    dispatch!(ElseIf);

    // 3.3.2.3
    dispatch!(Case);

    // 3.3.2.3
    dispatch!(CaseStatementGroup);

    // 3.3.2.3
    dispatch!(CaseSelectionKind);

    dispatch!(For);

    dispatch!(While);

    dispatch!(Repeat);

    dispatch!(NamedVariable);

    dispatch!(ArrayVariable);

    dispatch!(StructuredVariable);

    dispatch!(BitAccessVariable);

    dispatch!(PartialAccessVariable);

    dispatch!(DerefVariable);

    dispatch!(SelfRefVariable);

    dispatch!(ThisPointer);

    dispatch!(ListVariable);
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::core::Id;
    use std::collections::LinkedList;

    struct Descender {
        names: LinkedList<String>,
    }
    impl Descender {
        fn new() -> Descender {
            Descender {
                names: LinkedList::new(),
            }
        }
    }

    impl Visitor<()> for Descender {
        type Value = ();

        fn visit_address_assignment(&mut self, variable: &AddressAssignment) -> Result<(), ()> {
            let dst = &mut self.names;
            dst.push_back(variable.to_string());
            Ok(())
        }

        fn visit_named_variable(&mut self, var: &NamedVariable) -> Result<(), ()> {
            let dst = &mut self.names;
            dst.push_back(var.name.to_string());
            Ok(())
        }

        fn visit_late_bound(&mut self, node: &LateBound) -> Result<(), ()> {
            let dst = &mut self.names;
            dst.push_back(node.value.to_string());
            Ok(())
        }

        fn visit_fb_call(&mut self, fb_call: &FbCall) -> Result<(), ()> {
            let dst = &mut self.names;
            dst.push_back(fb_call.instance.to_string());
            Ok(())
        }
    }

    #[test]
    fn walk_when_has_symbolic_variable_then_visits_variable() {
        let library = Library {
            elements: vec![LibraryElementKind::ProgramDeclaration(ProgramDeclaration {
                name: Id::from("plc_prg"),
                variables: vec![VarDecl::simple("Reset", "BOOL").with_type(VariableType::Input)],
                access_variables: vec![],
                body: FunctionBlockBodyKind::stmts(vec![StmtKind::fb_assign(
                    "AverageVal",
                    vec!["Cnt1", "Cnt2"],
                    "_TMP_AverageVal17_OUT",
                )]),
                methods: vec![],
                properties: vec![],
            })],
        };

        let mut descender = Descender::new();

        assert!(descender.walk(&library).is_ok());
        assert_eq!(3, descender.names.len())
    }
}
