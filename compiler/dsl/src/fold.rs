//! A set of traits and functions for folding all nodes in a library.
//!
//! Folding the library returns a new instance with changes to the
//! library defined based on the fold_* functions. The default behavior
//! returns an copy of input.
//!
//! To fold a library, define a struct and implement the Fold trait
//! for the struct. The implement fold_* functions from the trait to
//! customize the behavior.
use crate::common::*;
use crate::configuration::*;
use crate::core::*;
use crate::scope::ScopeNode;
use crate::sfc::*;
use crate::textual::*;
use crate::time::*;
use paste::paste;

/// Defines a macro for the Fold struct that dispatches folding
/// to a function. In other words, creates a function of the form:
///
/// ```ignore
/// fn visit_type_name<E>(&mut self, node: TypeName) -> Result<Fold::Value, E> {
///    visit_type_name(self, node)
/// }
/// ```
macro_rules! dispatch
{
    ($struct_name:ident) => {
        paste! {
            fn [<fold_ $struct_name:snake >](&mut self, node: $struct_name) -> Result<$struct_name, E> {
                $struct_name::recurse_fold(node, self)
            }
        }
    };
}

macro_rules! leaf
{
    ($struct_name:ident) => {
        paste! {
            fn [<fold_ $struct_name:snake >](&mut self, node: $struct_name) -> Result<$struct_name, E> {
                Ok(node)
            }
        }
    };
}

pub trait Fold<E> {
    fn fold_library(&mut self, node: Library) -> Result<Library, E> {
        node.recurse_fold(self)
    }

    /// Called when the fold enters a declaration that opens a scope.
    ///
    /// See [`Visitor::enter_scope`] for the contract, which is identical.
    /// The declaration is borrowed before the fold consumes it, so `node`
    /// is valid for the duration of the call only.
    ///
    /// [`Visitor::enter_scope`]: crate::visitor::Visitor::enter_scope
    fn enter_scope(&mut self, _node: ScopeNode<'_>) -> Result<(), E> {
        Ok(())
    }

    /// Called when the fold leaves a declaration that opens a scope.
    ///
    /// See [`Visitor::exit_scope`].
    ///
    /// [`Visitor::exit_scope`]: crate::visitor::Visitor::exit_scope
    fn exit_scope(&mut self) {}

    // Declarations from Core

    leaf!(SourceSpan);

    // 2.1.2.
    dispatch!(Id);

    // Declarations from Common

    // TODO Constants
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

    dispatch!(ConstantKind);

    dispatch!(TypeName);

    // 2.3.3.1
    dispatch!(DataTypeDeclarationKind);

    // 2.3.3.1
    dispatch!(LateBoundDeclaration);

    // 2.3.3.1
    dispatch!(EnumerationDeclaration);

    dispatch!(InitialValueAssignmentKind);
    dispatch!(StructInitialValueAssignmentKind);

    // 2.4.3.2
    dispatch!(EnumeratedSpecificationInit);

    // 2.4.3.2
    dispatch!(EnumeratedSpecificationValues);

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

    // 2.4.3.2.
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

    dispatch!(InstancePath);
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
