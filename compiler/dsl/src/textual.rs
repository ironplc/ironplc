//! Provides definitions of objects from IEC 61131-3 textual languages.
//!
//! See section 3.
use crate::common::{
    AddressAssignment, BitStringLiteral, ConstantKind, EnumeratedValue, GenericTypeName, Integer,
    IntegerLiteral, SignedInteger, Subrange, TypeName, TypedInteger, VarDecl,
};
use crate::core::{Id, Located, SourceSpan};
use crate::type_id::TypeId;
use std::fmt;

use crate::fold::Fold;
use crate::visitor::Visitor;
use dsl_macro_derive::{Located, Recurse};

mod compare_op;
mod instance_path;
pub use compare_op::{CompareOp, CompareOpKind};
pub use instance_path::{InstancePath, PathHead, PathStep};

/// A body of a function bock (one of the possible types).
///
/// See section 3.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct Statements {
    pub body: Vec<StmtKind>,
}

/// A variable.
///
/// See section B.1.4.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub enum Variable {
    // A variable that maps to a hardware address.
    Direct(AddressAssignment),
    // A variable that maps to a symbolic name (essentially not a hardware address).
    Symbolic(SymbolicVariableKind),
}

impl From<SymbolicVariableKind> for Variable {
    fn from(item: SymbolicVariableKind) -> Self {
        match item {
            SymbolicVariableKind::Named(named) => {
                Variable::Symbolic(SymbolicVariableKind::Named(named))
            }
            SymbolicVariableKind::Array(array) => {
                Variable::Symbolic(SymbolicVariableKind::Array(array))
            }
            SymbolicVariableKind::Structured(structured) => {
                Variable::Symbolic(SymbolicVariableKind::Structured(structured))
            }
            SymbolicVariableKind::BitAccess(bit_access) => {
                Variable::Symbolic(SymbolicVariableKind::BitAccess(bit_access))
            }
            SymbolicVariableKind::PartialAccess(partial) => {
                Variable::Symbolic(SymbolicVariableKind::PartialAccess(partial))
            }
            SymbolicVariableKind::Deref(deref) => {
                Variable::Symbolic(SymbolicVariableKind::Deref(deref))
            }
            SymbolicVariableKind::SelfRef(self_ref) => {
                Variable::Symbolic(SymbolicVariableKind::SelfRef(self_ref))
            }
            SymbolicVariableKind::InList(in_list) => {
                Variable::Symbolic(SymbolicVariableKind::InList(in_list))
            }
        }
    }
}

impl fmt::Display for Variable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Variable::Direct(assignment) => f.write_fmt(format_args!("{assignment}")),
            Variable::Symbolic(named) => f.write_fmt(format_args!("{named}")),
        }
    }
}

#[derive(Debug, PartialEq, Clone, Recurse)]
pub enum SymbolicVariableKind {
    Named(NamedVariable),
    Array(ArrayVariable),
    Structured(StructuredVariable),
    BitAccess(BitAccessVariable),
    PartialAccess(PartialAccessVariable),
    Deref(DerefVariable),
    SelfRef(SelfRefVariable),
    /// A variable of a named global variable list, reached through the
    /// list's name (extension).
    InList(Box<ListVariable>),
}

impl fmt::Display for SymbolicVariableKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SymbolicVariableKind::Named(named) => f.write_fmt(format_args!("{named}")),
            SymbolicVariableKind::Array(array) => f.write_fmt(format_args!("{array}")),
            SymbolicVariableKind::Structured(structured) => {
                f.write_fmt(format_args!("{structured}"))
            }
            SymbolicVariableKind::BitAccess(bit_access) => {
                f.write_fmt(format_args!("{bit_access}"))
            }
            SymbolicVariableKind::PartialAccess(partial) => f.write_fmt(format_args!("{partial}")),
            SymbolicVariableKind::Deref(deref) => f.write_fmt(format_args!("{deref}")),
            SymbolicVariableKind::SelfRef(self_ref) => f.write_fmt(format_args!("{self_ref}")),
            SymbolicVariableKind::InList(in_list) => f.write_fmt(format_args!("{in_list}")),
        }
    }
}

impl Located for SymbolicVariableKind {
    fn span(&self) -> SourceSpan {
        match self {
            SymbolicVariableKind::Named(named) => named.span(),
            SymbolicVariableKind::Array(array) => array.span(),
            SymbolicVariableKind::Structured(structured) => structured.span(),
            SymbolicVariableKind::BitAccess(bit_access) => bit_access.span(),
            SymbolicVariableKind::PartialAccess(partial) => partial.span(),
            SymbolicVariableKind::Deref(deref) => deref.span(),
            SymbolicVariableKind::SelfRef(self_ref) => self_ref.span(),
            SymbolicVariableKind::InList(in_list) => in_list.span(),
        }
    }
}

impl Located for Variable {
    fn span(&self) -> SourceSpan {
        match self {
            Variable::Direct(addr) => addr.position.clone(),
            Variable::Symbolic(sym) => sym.span(),
        }
    }
}

impl Variable {
    /// The variable this variable refers to, `self^`, as a variable: the
    /// dereference the parser spells within a chain (`p^.f`, `p^[i]`) and
    /// as the variable of `pp^^ := v`. A directly represented variable is
    /// not a reference; it is returned unchanged for a rule to reject.
    pub fn dereferenced(self) -> Variable {
        match self {
            Variable::Symbolic(kind) => {
                Variable::Symbolic(SymbolicVariableKind::Deref(DerefVariable {
                    variable: Box::new(kind),
                }))
            }
            Variable::Direct(_) => self,
        }
    }

    pub fn named(name: &str) -> Variable {
        Variable::Symbolic(SymbolicVariableKind::Named(NamedVariable::new(Id::from(
            name,
        ))))
    }

    pub fn structured(record: &str, field: &str) -> Variable {
        Variable::Symbolic(SymbolicVariableKind::Structured(StructuredVariable {
            record: Box::new(SymbolicVariableKind::Named(NamedVariable::new(Id::from(
                record,
            )))),
            field: Id::from(field),
        }))
    }
}

#[derive(Debug, Clone, Recurse, Located)]
pub struct NamedVariable {
    /// The library prefix written before the name (`Tc2_System` in
    /// `Tc2_System.PI`), or `None` for a name written without one. Only a
    /// global variable has one, which `xform_resolve_library_prefixes`
    /// records from what the parser reads as a field.
    ///
    /// As with [`Function::qualifier`], the prefix is kept so the source text
    /// is reproduced as written. It takes no part in equality or lookup: a
    /// library's names are flat (`specs/design/compatibility-libraries.md`).
    /// Boxed, as most names have none and every variable reference holds one.
    #[recurse(ignore)]
    pub qualifier: Option<Box<Id>>,
    #[located(delegate)]
    pub name: Id,
}

impl PartialEq for NamedVariable {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl NamedVariable {
    /// The variable `name`, written without a library prefix.
    pub fn new(name: Id) -> Self {
        Self {
            qualifier: None,
            name,
        }
    }
}

impl fmt::Display for NamedVariable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("{}", self.name))
    }
}

#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct ArrayVariable {
    /// The variable that is being accessed by subscript (the array).
    #[located(delegate)]
    pub subscripted_variable: Box<SymbolicVariableKind>,
    /// The ordered set of subscripts. These should be expressions that
    /// evaluate to an index.
    pub subscripts: Vec<Expr>,
}

impl fmt::Display for ArrayVariable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}[", self.subscripted_variable)?;
        for (i, subscript) in self.subscripts.iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{subscript}")?;
        }
        write!(f, "]")
    }
}

#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct StructuredVariable {
    pub record: Box<SymbolicVariableKind>,
    pub field: Id,
}

impl fmt::Display for StructuredVariable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("{}.{}", self.record.as_ref(), self.field))
    }
}

impl Located for StructuredVariable {
    fn span(&self) -> SourceSpan {
        SourceSpan::join2(self.record.as_ref(), &self.field)
    }
}

/// A variable that a named global variable list declares, reached through
/// the list's name: `GVL.nCount`, where `GVL` is a TwinCAT `.TcGVL`
/// (extension; see [`GlobalVariableList`](crate::common::GlobalVariableList)).
///
/// The parser reads `GVL.nCount` as the field `nCount` of a variable named
/// `GVL`, because it cannot tell a list's name from a variable's.
/// `xform_resolve_list_variables` decides which it is, before any other pass
/// looks a name up, and records a list's variable in this form, as a
/// constant of a list in a bound is a
/// [`ConstantRef`](crate::common::ConstantRef) with its list. A list's
/// variable written by its name alone (`nCount`) has this form too, with the
/// list at the position of the name.
#[derive(Debug, Clone, Recurse)]
pub struct ListVariable {
    /// The library prefix written before the variable's name, as
    /// [`NamedVariable::qualifier`] records it, for a list's variable written
    /// `Lib.nCount`. It takes no part in equality or lookup.
    #[recurse(ignore)]
    pub qualifier: Option<Box<Id>>,
    /// The name of the list that declares the variable.
    pub list: Id,
    /// The variable's name.
    pub name: Id,
}

impl PartialEq for ListVariable {
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list && self.name == other.name
    }
}

impl ListVariable {
    /// The variable `name` of the list `list`, written without a library
    /// prefix.
    pub fn new(list: Id, name: Id) -> Self {
        Self {
            qualifier: None,
            list,
            name,
        }
    }
}

impl fmt::Display for ListVariable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.list, self.name)
    }
}

impl Located for ListVariable {
    fn span(&self) -> SourceSpan {
        SourceSpan::join2(&self.list, &self.name)
    }
}

/// Bit access on an integer-typed variable.
///
/// See section B.1.4.2.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct BitAccessVariable {
    /// The variable being bit-accessed.
    pub variable: Box<SymbolicVariableKind>,
    /// The bit index (unsigned integer).
    pub index: Integer,
}

impl fmt::Display for BitAccessVariable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.variable, self.index.value)
    }
}

impl Located for BitAccessVariable {
    fn span(&self) -> SourceSpan {
        SourceSpan::join2(self.variable.as_ref(), &self.index)
    }
}

/// Size of a partial-access slice.
///
/// Used with `.%Bn`, `.%Wn`, `.%Dn`, `.%Ln` syntax to extract or replace
/// a byte/word/dword/lword-sized slice of an integer variable.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum PartialAccessSize {
    Byte,
    Word,
    DWord,
    LWord,
}

impl PartialAccessSize {
    pub fn bit_width(self) -> u32 {
        match self {
            PartialAccessSize::Byte => 8,
            PartialAccessSize::Word => 16,
            PartialAccessSize::DWord => 32,
            PartialAccessSize::LWord => 64,
        }
    }

    pub fn prefix(self) -> &'static str {
        match self {
            PartialAccessSize::Byte => "%B",
            PartialAccessSize::Word => "%W",
            PartialAccessSize::DWord => "%D",
            PartialAccessSize::LWord => "%L",
        }
    }
}

/// Partial access on an integer-typed variable, extracting or replacing
/// a byte/word/dword/lword-sized slice.
///
/// See section B.1.4.2.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct PartialAccessVariable {
    pub variable: Box<SymbolicVariableKind>,
    #[recurse(ignore)]
    pub size: PartialAccessSize,
    pub index: Integer,
}

impl fmt::Display for PartialAccessVariable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}.{}{}",
            self.variable,
            self.size.prefix(),
            self.index.value
        )
    }
}

impl Located for PartialAccessVariable {
    fn span(&self) -> SourceSpan {
        SourceSpan::join2(self.variable.as_ref(), &self.index)
    }
}

/// Dereference of a pointer variable, used when the result is further
/// accessed (e.g., `PT^[0]` or `PT^.field`).
///
/// See section B.1.4.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct DerefVariable {
    /// The variable being dereferenced.
    #[located(delegate)]
    pub variable: Box<SymbolicVariableKind>,
}

impl fmt::Display for DerefVariable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}^", self.variable)
    }
}

/// Which implicit instance a [`SelfRefVariable`] names.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum SelfRefKind {
    /// `THIS^` — the function block instance currently executing.
    This,
    /// `SUPER^` — the same instance, viewed as its base type.
    Super,
}

impl SelfRefKind {
    /// The source spelling, including the mandatory dereference caret.
    pub fn spelling(&self) -> &'static str {
        match self {
            SelfRefKind::This => "THIS^",
            SelfRefKind::Super => "SUPER^",
        }
    }
}

/// `THIS^` or `SUPER^` at the head of a variable reference (OOP extension).
///
/// This is the head of a symbolic variable rather than an expression
/// because `THIS^.count := 1;` puts it in assignment-target position,
/// where the AST is a [`Variable`]. Placing it at the head means the
/// ordinary element chain — `.field`, `[i]`, `.%X0` — composes with it
/// for free, in both read and write position.
///
/// The dereference caret is part of this node rather than a wrapping
/// [`DerefVariable`], which makes "a variable reference needs the caret"
/// structural: `THIS.count` has no node. `THIS` alone is a value rather than
/// a variable, and is a [`ThisPointer`].
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct SelfRefVariable {
    #[recurse(ignore)]
    pub kind: SelfRefKind,
    /// Spans the keyword through the caret.
    pub position: SourceSpan,
}

impl fmt::Display for SelfRefVariable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.spelling())
    }
}

impl crate::extension::LanguageExtension for SelfRefVariable {
    fn extension_name(&self) -> &'static str {
        match self.kind {
            SelfRefKind::This => "THIS^ self reference",
            SelfRefKind::Super => "SUPER^ base reference",
        }
    }

    fn extension_span(&self) -> SourceSpan {
        self.position.clone()
    }
}

/// `THIS` used as a value (OOP extension): a pointer to the function block
/// instance currently executing, of type `POINTER TO` the enclosing block.
///
/// `THIS^`, the instance itself, is a [`SelfRefVariable`] instead: that one is
/// a variable, which can be written and has members, and this one is only
/// ever read. `SUPER` as a value is not supported.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct ThisPointer {
    /// Spans the keyword.
    pub position: SourceSpan,
}

impl fmt::Display for ThisPointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("THIS")
    }
}

/// Function block invocation.
///
/// See section 3.2.3.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct FbCall {
    /// The function block instance the call runs. The parser writes a
    /// name alone ([`InstancePath::named`]).
    pub instance: InstancePath,
    pub params: Vec<ParamAssignmentKind>,
    pub position: SourceSpan,
}

/// A call of a function as a statement, which discards the function's
/// result: `F_T('x');`. Not in IEC 61131-3 Edition 2; gated by
/// `--allow-function-call-statement`.
///
/// It is written as an [`FbCall`] is, so the parser reads it as one. The
/// analyzer decides which it is once names resolve: a call whose name is not
/// a variable in scope but is a function's becomes one of these.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct FunctionCallStatement {
    pub call: Function,
    pub position: SourceSpan,
}

/// Method invocation: `instance.MethodName(args)` (OOP extension, ADR-0041
/// Phase 1). The same node appears in both positions: as a statement
/// ([`StmtKind::MethodCall`]), where any return value is discarded, and in
/// an expression ([`ExprKind::MethodCall`]), where the method must declare
/// a return type and the call's value is that return value.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct MethodCall {
    /// The function block instance the method is called on.
    pub receiver: InstancePath,
    /// Name of the method being called.
    pub method: Id,
    pub params: Vec<ParamAssignmentKind>,
    pub position: SourceSpan,
}

/// A call of the body of the function block the enclosing block extends:
/// `SUPER^();` (OOP extension). It runs the base block's body on the
/// instance the enclosing block is running on, as `SUPER^.M()` runs the
/// base block's method `M` on it.
///
/// The argument list is always empty: an argument passed this way is not
/// known to be accepted by any target, so it is not parsed. `THIS^()` is not
/// parsed either.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct BaseBodyCall {
    /// The `SUPER^` the body is called through. Its kind is always
    /// [`SelfRefKind::Super`]. Holding the reference itself means every
    /// pass that checks `SUPER^` has a base checks this call too.
    pub base: SelfRefVariable,
    /// Spans `SUPER` through the closing parenthesis.
    pub position: SourceSpan,
}

/// A binary expression that produces a Boolean result by comparing operands.
///
/// See section 3.3.1.
#[derive(Debug, Clone, PartialEq, Recurse)]
pub struct CompareExpr {
    #[recurse(ignore)]
    pub op: CompareOp,
    pub left: Expr,
    pub right: Expr,
}

/// A binary expression that produces an arithmetic result by operating on
/// two operands.
///
/// See section 3.3.1.
#[derive(Debug, Clone, PartialEq, Recurse)]
pub struct BinaryExpr {
    #[recurse(ignore)]
    pub op: Operator,
    pub left: Expr,
    pub right: Expr,
}

/// A unary expression that produces a boolean or arithmetic result by
/// transforming the operand.
///
/// See section 3.3.1.
#[derive(Debug, Clone, PartialEq, Recurse)]
pub struct UnaryExpr {
    #[recurse(ignore)]
    pub op: UnaryOp,
    pub term: Expr,
}

/// A conversion the language makes without the program spelling it: the
/// value of `value`, which keeps its own type, converted to the type of the
/// enclosing [`Expr`].
#[derive(Debug, Clone, PartialEq, Recurse)]
pub struct ImplicitConversion {
    /// The expression converted.
    pub value: Expr,
    /// What the conversion does with a value its type does not hold.
    #[recurse(ignore)]
    pub kind: ConversionKind,
}

/// The value of an input a call of a standard function omits
/// ([`ExprKind::OmittedInput`]).
#[derive(Debug, Clone, PartialEq, Recurse)]
pub struct OmittedInput {
    /// Synthesized: the program did not write the input.
    pub span: SourceSpan,
    /// The input as a variable of the type the call gives it, whose
    /// completed initializer is the value the input takes.
    ///
    /// The analyzer's initial value pass writes it for an input of an
    /// array, a structure or a function block type, whose value no
    /// expression can write, and replaces any other input it types with
    /// its value. `None` before that pass.
    #[recurse(ignore)]
    pub start: Option<Box<VarDecl>>,
}

/// What an [`ImplicitConversion`] does with a value outside the range of the
/// type it converts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversionKind {
    /// Converts as the language converts a value of one type to another, so
    /// an integer narrowed to a type that does not hold it wraps. The value
    /// is one of the target's operation type, which may be wider than its
    /// storage: the store narrows it further.
    Ordinary,
    /// Converts an integer or bit string to one of the target's storage
    /// width, keeping its low bits. The analyzer records one for an argument
    /// of a standard function, which nothing stores before the function
    /// reads it (ADR-0079).
    Narrowing,
    /// Converts as an ordinary conversion does a value the type holds, and
    /// traps on any other. The analyzer records one for an array subscript
    /// whose type holds values outside the range of `DINT`, so that such a
    /// subscript selects no element rather than another one.
    Checked,
}

#[derive(Debug, Clone, Recurse)]
pub struct Function {
    /// The library prefix written before the name (`Tc2_Math` in
    /// `Tc2_Math.LTRUNC(x)`), or `None` for a call written without one.
    ///
    /// As with [`crate::common::TypeName::qualifier`], the prefix is kept so the source text
    /// is reproduced as written. It takes no part in equality or lookup: a
    /// library's names are flat (`specs/design/compatibility-libraries.md`),
    /// so a prefixed call calls the function its name names.
    #[recurse(ignore)]
    pub qualifier: Option<Id>,
    pub name: Id,
    pub param_assignment: Vec<ParamAssignmentKind>,
}

impl PartialEq for Function {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.param_assignment == other.param_assignment
    }
}

impl Function {
    /// A call of the function `name`, written without a library prefix.
    pub fn new(name: Id, param_assignment: Vec<ParamAssignmentKind>) -> Self {
        Self {
            qualifier: None,
            name,
            param_assignment,
        }
    }

    /// The expression of each input argument, positional or named, in the
    /// order the call lists them. After analysis, a call whose arguments bind
    /// lists one named input for each input it supplies, in the order the
    /// function declares them.
    pub fn inputs(&self) -> impl Iterator<Item = &Expr> {
        self.param_assignment
            .iter()
            .filter_map(ParamAssignmentKind::input_expr)
    }

    /// The expression of each input argument, as [`Function::inputs`].
    pub fn inputs_mut(&mut self) -> impl Iterator<Item = &mut Expr> {
        self.param_assignment
            .iter_mut()
            .filter_map(ParamAssignmentKind::input_expr_mut)
    }
}

impl fmt::Display for Function {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}(...)", self.name)
    }
}

#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct LateBound {
    pub value: Id,
}

impl fmt::Display for LateBound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value)
    }
}

/// The type of an expression's value, as the analyzer resolved it.
///
/// A type is either stated by the program, `Concrete`, or inferred from
/// where the expression is used, `Inferred`; an expression with only a
/// category, `Literal`, has none yet. The distinction is kept because a
/// question about the program as written (can this operand ever equal that
/// literal?) must not read a type the program did not state.
#[derive(Debug, PartialEq, Clone)]
pub enum ExprType {
    /// A value of exactly this type, which the program states: a variable's
    /// declared type, a prefixed literal's (`INT#5`), or the type an
    /// operation on such values computes.
    Concrete(TypeId),
    /// An untyped literal, or a generic function applied only to untyped
    /// literals: its type is fixed by where it is used, within this
    /// category. ADR-0028 and ADR-0031 say which types it may take.
    Literal(GenericTypeName),
    /// An expression the program wrote without a type, a `Literal`, that
    /// analysis gave the type of where it is used: the `1` of `l := 1` on an
    /// `LINT` is an `LINT`. A value of exactly this type, as a `Concrete`
    /// one is.
    Inferred(TypeId),
    /// `NULL`: a reference to no variable, of whichever reference type it
    /// is used as.
    Null,
    /// No valid type: the analyzer reported the expression, or an operand
    /// its type is computed from, as ill-typed. A check that judges a
    /// value's type skips this one, so the problem is reported once rather
    /// than again at every expression that encloses it. See *Type
    /// resolution* in `specs/design/arithmetic-operator-overloads.md`.
    Error,
}

impl ExprType {
    /// The type of the value, whether the program stated it or analysis
    /// inferred it; `None` for a category, `NULL` or the error type.
    pub fn type_id(&self) -> Option<TypeId> {
        match self {
            ExprType::Concrete(id) | ExprType::Inferred(id) => Some(*id),
            ExprType::Literal(_) | ExprType::Null | ExprType::Error => None,
        }
    }
}

/// Wrapper around `ExprKind` that carries what is true of an expression but
/// not of the operation it performs: the type of its value, and where it was
/// written.
///
/// The `expr_type` field is populated by a later analysis pass. During
/// parsing and initial construction, it is always `None`.
///
/// `expr_type` is left out of equality (see the manual `PartialEq` below):
/// the ids it holds are allocated per compilation, so an expected
/// expression built by hand cannot know them. A test asserts an
/// expression's type through the environment that allocated it.
#[derive(Debug, Clone, Recurse, Located)]
pub struct Expr {
    pub kind: ExprKind,
    /// The type of the expression's value, by identity. `None` where the
    /// analyzer could not resolve one.
    #[recurse(ignore)]
    pub expr_type: Option<ExprType>,
    /// Where the expression was written, as written.
    ///
    /// The parser records the span of every token it matched, including the
    /// ones no child node holds -- a unary operator, a caret, the
    /// parentheses of a group or of a function call's argument list. That is
    /// why the span lives here rather than being derived from `kind`:
    /// `Located for ExprKind` can only join the spans of the children, so it
    /// reports `NOT g` as `g`. An expression built by a transform rather
    /// than parsed has no tokens to record, and `Expr::new` falls back to
    /// that derivation for it.
    #[located(position)]
    pub span: SourceSpan,
}

impl PartialEq for Expr {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.span == other.span
    }
}

impl Expr {
    /// Creates a new `Expr` with no resolved type, spanning whatever its
    /// `kind` spans.
    pub fn new(kind: ExprKind) -> Expr {
        Expr {
            span: kind.span(),
            kind,
            expr_type: None,
        }
    }

    /// The value of an input the enclosing call omits
    /// ([`ExprKind::OmittedInput`]), at a synthesized span.
    pub fn omitted_input() -> Expr {
        Expr::new(ExprKind::OmittedInput(Box::new(OmittedInput {
            span: SourceSpan::synthesized(),
            start: None,
        })))
    }

    /// Whether this is the value of an input the enclosing call omits
    /// ([`ExprKind::OmittedInput`]).
    pub fn is_omitted_input(&self) -> bool {
        matches!(self.kind, ExprKind::OmittedInput(_))
    }

    /// Returns this expression, recording `span` as where it was written.
    ///
    /// The parser calls this wherever the expression is written with tokens
    /// that none of its children hold, and so that `Expr::new` cannot
    /// recover from `kind` alone.
    pub fn with_span(mut self, span: SourceSpan) -> Expr {
        self.span = span;
        self
    }

    /// Creates a comparison of two expressions.
    pub fn compare(op: CompareOp, left: Expr, right: Expr) -> Expr {
        Expr::new(ExprKind::Compare(Box::new(CompareExpr { op, left, right })))
    }

    /// Creates an arithmetic or bitwise operation on two expressions.
    pub fn binary(op: Operator, left: Expr, right: Expr) -> Expr {
        Expr::new(ExprKind::BinaryOp(Box::new(BinaryExpr { op, left, right })))
    }

    /// Creates an operation on a single expression.
    pub fn unary(op: UnaryOp, term: Expr) -> Expr {
        Expr::new(ExprKind::UnaryOp(Box::new(UnaryExpr { op, term })))
    }

    /// Creates the ordinary implicit conversion of `inner` to the type
    /// `target`, written where `inner` was written.
    pub fn implicit_conversion(inner: Expr, target: TypeId) -> Expr {
        Expr::conversion_of_kind(inner, target, ConversionKind::Ordinary)
    }

    /// Creates the implicit conversion of `inner` to the type `target` that
    /// `kind` describes, written where `inner` was written.
    pub fn conversion_of_kind(inner: Expr, target: TypeId, kind: ConversionKind) -> Expr {
        let span = inner.span.clone();
        Expr {
            kind: ExprKind::ImplicitConversion(Box::new(ImplicitConversion { value: inner, kind })),
            expr_type: Some(ExprType::Concrete(target)),
            span,
        }
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.kind)
    }
}

/// Reconstructs an expression's span from its children.
///
/// This is a fallback, and lossy: an expression is written with tokens that
/// none of its children hold -- the operator of `NOT g`, the caret of `p^`,
/// the parentheses of `(a + b)` and of `MAX(a, b)` -- and those tokens
/// cannot be recovered from the tree. Prefer `Expr::span`, which is what
/// the parser records; this is what seeds it for an expression that a
/// transform built rather than the parser.
impl Located for ExprKind {
    fn span(&self) -> SourceSpan {
        match self {
            ExprKind::Compare(expr) => SourceSpan::join(&expr.left.span(), &expr.right.span()),
            ExprKind::BinaryOp(expr) => SourceSpan::join(&expr.left.span(), &expr.right.span()),
            ExprKind::UnaryOp(expr) => expr.term.span(),
            ExprKind::Expression(inner) => inner.span(),
            ExprKind::Const(constant) => constant.span(),
            ExprKind::EnumeratedValue(value) => value.span(),
            ExprKind::Variable(var) => var.span(),
            ExprKind::Function(func) => func.name.span(),
            ExprKind::MethodCall(call) => call.span(),
            ExprKind::LateBound(late) => late.value.span(),
            ExprKind::Ref(var) => var.span(),
            ExprKind::Deref(expr) => expr.span(),
            ExprKind::ImplicitConversion(conversion) => conversion.value.span(),
            ExprKind::CallOutput(output) => output.span(),
            ExprKind::OmittedInput(omitted) => omitted.span.clone(),
            ExprKind::This(this) => this.span(),
            ExprKind::TypeName(type_name) => type_name.span(),
            ExprKind::Null(span) => span.clone(),
        }
    }
}

/// Expression that yields a value derived from the input(s) to the expression.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub enum ExprKind {
    Compare(Box<CompareExpr>),
    BinaryOp(Box<BinaryExpr>),
    UnaryOp(Box<UnaryExpr>),
    Expression(Box<Expr>),
    Const(ConstantKind),
    EnumeratedValue(EnumeratedValue),
    Variable(Variable),
    Function(Function),
    MethodCall(MethodCall),
    LateBound(LateBound),
    Ref(Box<Variable>),
    Deref(Box<Expr>),
    /// `THIS`, a pointer to the function block instance the body runs on.
    This(ThisPointer),
    /// A conversion the language makes without the program spelling it.
    ///
    /// The parser never produces one: the analyzer inserts it after the
    /// semantic rules, to record for the backends and the language server a
    /// conversion the language makes. See ADR-0056.
    ImplicitConversion(Box<ImplicitConversion>),
    /// The value the enclosing call left in its output of this name, read
    /// after the call returns: the value an output assignment (`q => v`)
    /// stores in its target.
    ///
    /// The parser never produces one: the analyzer writes it as the value of
    /// an output assignment ([`Output::value`]), and nowhere else. A backend
    /// reads it from wherever the call it compiles leaves that output.
    CallOutput(Id),
    /// The value of an input that the enclosing call of a standard function
    /// does not supply.
    ///
    /// The parser never produces one: the analyzer writes it as the value of
    /// each input a formal call of a standard function omits, and nowhere
    /// else, so that the call lists one input for each input the function
    /// declares, in declaration order. Its type is the one the input has in
    /// the call, and its value that type's default, which the analyzer
    /// writes in its place before lowering. The span is synthesized: the
    /// program did not write it.
    OmittedInput(Box<OmittedInput>),
    /// The name of a type written where a value is, `SIZEOF(BOOL)`.
    ///
    /// It has no value: it names the type an operator works on. The parser
    /// produces one only as the argument of `SIZEOF`, so a type name in any
    /// other expression is a syntax error.
    TypeName(TypeName),
    Null(SourceSpan),
}

impl ExprKind {
    pub fn compare(op: CompareOp, left: ExprKind, right: ExprKind) -> ExprKind {
        Expr::compare(op, Expr::new(left), Expr::new(right)).kind
    }

    pub fn binary(op: Operator, left: ExprKind, right: ExprKind) -> ExprKind {
        Expr::binary(op, Expr::new(left), Expr::new(right)).kind
    }

    pub fn unary(op: UnaryOp, term: ExprKind) -> ExprKind {
        Expr::unary(op, Expr::new(term)).kind
    }

    pub fn named_variable(name: &str) -> ExprKind {
        ExprKind::Variable(Variable::named(name))
    }

    pub fn late_bound(name: &str) -> ExprKind {
        ExprKind::LateBound(LateBound {
            value: Id::from(name),
        })
    }

    pub fn integer_literal(value: &str) -> ExprKind {
        ExprKind::Const(ConstantKind::IntegerLiteral(IntegerLiteral {
            value: SignedInteger::new(value, SourceSpan::default()).unwrap(),
            data_type: None,
        }))
    }
}

impl fmt::Display for ExprKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExprKind::Compare(expr) => {
                write!(f, "{} {} {}", expr.left, expr.op, expr.right)
            }
            ExprKind::BinaryOp(expr) => {
                write!(f, "{} {} {}", expr.left, expr.op, expr.right)
            }
            ExprKind::UnaryOp(expr) => {
                write!(f, "{}{}", expr.op, expr.term)
            }
            ExprKind::Expression(inner) => write!(f, "({})", inner),
            ExprKind::Const(constant) => write!(f, "{constant}"),
            ExprKind::EnumeratedValue(value) => write!(f, "{value}"),
            ExprKind::Variable(var) => write!(f, "{var}"),
            ExprKind::Function(func) => {
                write!(f, "{}(", func.name)?;
                for (i, param) in func.param_assignment.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{param}")?;
                }
                write!(f, ")")
            }
            ExprKind::MethodCall(call) => {
                write!(f, "{}.{}(", call.receiver, call.method)?;
                for (i, param) in call.params.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{param}")?;
                }
                write!(f, ")")
            }
            ExprKind::LateBound(late) => write!(f, "{}", late.value),
            ExprKind::Ref(var) => write!(f, "REF({var})"),
            ExprKind::Deref(expr) => write!(f, "{expr}^"),
            // Not source syntax: it is written as the expression it converts.
            ExprKind::ImplicitConversion(conversion) => write!(f, "{}", conversion.value),
            // Not source syntax: it is written as the output it reads.
            ExprKind::CallOutput(output) => write!(f, "{output}"),
            // Not source syntax, and the program wrote nothing for it.
            ExprKind::OmittedInput(_) => write!(f, "<omitted>"),
            ExprKind::This(this) => write!(f, "{this}"),
            ExprKind::TypeName(type_name) => write!(f, "{type_name}"),
            ExprKind::Null(_) => write!(f, "NULL"),
        }
    }
}

/// Input argument to a function or function block invocation.
/// The input is mapped based on the order in a sequence. Also known
/// as a non-formal input.
///
/// See section 3.2.3.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct PositionalInput {
    pub expr: Expr,
}

/// Input argument to a function or function block invocation.
/// The input is mapped based on the specified name. Also known as
/// a formal input.
///
/// See section 3.2.3.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct NamedInput {
    pub name: Id,
    pub expr: Expr,
}

/// Output argument captured from a function or function block invocation.
///
/// See section 3.2.3.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct Output {
    #[recurse(ignore)]
    pub not: bool,
    pub src: Id,
    pub tgt: Variable,
    /// The value the call stores in `tgt`. The analyzer writes it for each
    /// output of a function block call whose arguments bind, as
    /// [`Output::read`] reads it, and records its conversion to the type of
    /// `tgt` on it, as on the value of an assignment. The parser leaves it
    /// `None`: it is not source syntax, and the output is written as
    /// `src => tgt`.
    pub value: Option<Expr>,
}

impl Output {
    /// The value this output has after the call: the
    /// [`ExprKind::CallOutput`] named `src`, inverted for a negated output
    /// (`NOT q => v`), written where `src` is.
    pub fn read(&self) -> Expr {
        let read = Expr::new(ExprKind::CallOutput(self.src.clone()));
        if self.not {
            Expr::unary(UnaryOp::Not, read).with_span(self.src.span())
        } else {
            read
        }
    }
}

#[derive(Debug, PartialEq, Clone, Recurse)]
pub enum ParamAssignmentKind {
    PositionalInput(PositionalInput),
    NamedInput(NamedInput),
    Output(Output),
}

impl ParamAssignmentKind {
    /// The expression this argument passes to the callee, for a positional
    /// or named input. An output assignment passes nothing in.
    pub fn input_expr(&self) -> Option<&Expr> {
        match self {
            ParamAssignmentKind::PositionalInput(input) => Some(&input.expr),
            ParamAssignmentKind::NamedInput(input) => Some(&input.expr),
            ParamAssignmentKind::Output(_) => None,
        }
    }

    /// The expression this argument passes to the callee, as
    /// [`ParamAssignmentKind::input_expr`].
    pub fn input_expr_mut(&mut self) -> Option<&mut Expr> {
        match self {
            ParamAssignmentKind::PositionalInput(input) => Some(&mut input.expr),
            ParamAssignmentKind::NamedInput(input) => Some(&mut input.expr),
            ParamAssignmentKind::Output(_) => None,
        }
    }

    pub fn positional(expr: ExprKind) -> ParamAssignmentKind {
        ParamAssignmentKind::PositionalInput(PositionalInput {
            expr: Expr::new(expr),
        })
    }

    pub fn named(name: &str, expr: ExprKind) -> ParamAssignmentKind {
        ParamAssignmentKind::NamedInput(NamedInput {
            name: Id::from(name),
            expr: Expr::new(expr),
        })
    }
}

impl fmt::Display for ParamAssignmentKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParamAssignmentKind::PositionalInput(input) => write!(f, "{}", input.expr),
            ParamAssignmentKind::NamedInput(input) => write!(f, "{} := {}", input.name, input.expr),
            ParamAssignmentKind::Output(output) => {
                if output.not {
                    write!(f, "NOT {} => {}", output.src, output.tgt)
                } else {
                    write!(f, "{} => {}", output.src, output.tgt)
                }
            }
        }
    }
}

/// Arithmetic operators.
///
/// See section 3.2.2, especially table 52.
#[derive(Debug, PartialEq, Clone)]
pub enum Operator {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
}

impl fmt::Display for Operator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let symbol = match self {
            Operator::Add => "+",
            Operator::Sub => "-",
            Operator::Mul => "*",
            Operator::Div => "/",
            Operator::Mod => "MOD",
            Operator::Pow => "**",
        };
        write!(f, "{symbol}")
    }
}

/// Local operators (with single operand).
///
/// See section 3.2.2, especially table 52.
#[derive(Debug, PartialEq, Clone)]
pub enum UnaryOp {
    Neg,
    /// Unary plus, `+x`: the operand unchanged. Not in IEC 61131-3
    /// (Table 55 has negation and complement only); a dialect extension
    /// gated by `allow_unary_plus`.
    Pos,
    // Compliment operator (for Boolean values)
    Not,
}

impl fmt::Display for UnaryOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let symbol = match self {
            UnaryOp::Neg => "-",
            UnaryOp::Pos => "+",
            UnaryOp::Not => "NOT",
        };
        write!(f, "{symbol}")
    }
}

/// Statements.
///
/// See section 3.3.2.
#[derive(Debug, PartialEq, Clone, Recurse)]
#[allow(clippy::large_enum_variant)]
pub enum StmtKind {
    Assignment(Assignment),
    // Function and function block control
    FbCall(FbCall),
    FunctionCall(FunctionCallStatement),
    MethodCall(MethodCall),
    BaseBodyCall(BaseBodyCall),
    // Selection statements
    If(If),
    Case(Case),
    // Iteration statements
    For(For),
    While(While),
    Repeat(Repeat),
    #[recurse(ignore)]
    Return,
    // Exit statement.
    #[recurse(ignore)]
    Exit(SourceSpan),
    // Continue statement.
    #[recurse(ignore)]
    Continue(SourceSpan),
}

impl Located for StmtKind {
    fn span(&self) -> SourceSpan {
        match self {
            StmtKind::Assignment(a) => a.span(),
            StmtKind::FbCall(f) => f.span(),
            StmtKind::FunctionCall(f) => f.span(),
            StmtKind::MethodCall(m) => m.span(),
            StmtKind::BaseBodyCall(b) => b.span(),
            StmtKind::If(i) => i.span(),
            StmtKind::Case(c) => c.span(),
            StmtKind::For(f) => f.span(),
            StmtKind::While(w) => w.span(),
            StmtKind::Repeat(r) => r.span(),
            StmtKind::Return => SourceSpan::default(),
            StmtKind::Exit(s) => s.clone(),
            StmtKind::Continue(s) => s.clone(),
        }
    }
}

impl StmtKind {
    pub fn if_then(condition: ExprKind, body: Vec<StmtKind>) -> StmtKind {
        StmtKind::If(If {
            expr: Expr::new(condition),
            body,
            else_ifs: vec![],
            else_body: vec![],
            span: SourceSpan::default(),
        })
    }

    pub fn if_then_else(
        condition: ExprKind,
        body: Vec<StmtKind>,
        else_body: Vec<StmtKind>,
    ) -> StmtKind {
        StmtKind::If(If {
            expr: Expr::new(condition),
            body,
            else_ifs: vec![],
            else_body,
            span: SourceSpan::default(),
        })
    }

    pub fn fb_assign(fb_name: &str, inputs: Vec<&str>, output: &str) -> StmtKind {
        let assignments = inputs
            .into_iter()
            .map(|input| ParamAssignmentKind::positional(ExprKind::late_bound(input)))
            .collect::<Vec<ParamAssignmentKind>>();

        StmtKind::assignment(
            Variable::named(output),
            ExprKind::Function(Function::new(Id::from(fb_name), assignments)),
        )
    }
    pub fn fb_call_mapped(fb_instance_name: &str, inputs: Vec<(&str, &str)>) -> StmtKind {
        let assignments = inputs
            .into_iter()
            .map(|pair| {
                ParamAssignmentKind::named(
                    pair.0,
                    ExprKind::LateBound(LateBound {
                        value: Id::from(pair.1),
                    }),
                )
            })
            .collect::<Vec<ParamAssignmentKind>>();

        StmtKind::FbCall(FbCall {
            instance: InstancePath::named(Id::from(fb_instance_name)),
            params: assignments,
            position: SourceSpan::default(),
        })
    }

    pub fn assignment(target: Variable, value: ExprKind) -> StmtKind {
        StmtKind::Assignment(Assignment {
            target,
            deref: false,
            ref_bind: false,
            set_bind: false,
            reset_bind: false,
            value: Expr::new(value),
            span: SourceSpan::default(),
        })
    }

    pub fn simple_assignment(target: &str, src: &str) -> StmtKind {
        StmtKind::Assignment(Assignment {
            target: Variable::named(target),
            deref: false,
            ref_bind: false,
            set_bind: false,
            reset_bind: false,
            value: Expr::new(ExprKind::LateBound(LateBound {
                value: Id::from(src),
            })),
            span: SourceSpan::default(),
        })
    }

    pub fn structured_assignment(target: &str, record: &str, field: &str) -> StmtKind {
        let variable = Variable::Symbolic(SymbolicVariableKind::Structured(StructuredVariable {
            record: Box::new(SymbolicVariableKind::Named(NamedVariable::new(Id::from(
                record,
            )))),
            field: Id::from(field),
        }));
        StmtKind::Assignment(Assignment {
            target: Variable::named(target),
            deref: false,
            ref_bind: false,
            set_bind: false,
            reset_bind: false,
            value: Expr::new(ExprKind::Variable(variable)),
            span: SourceSpan::default(),
        })
    }
}

/// Assigns a variable as the evaluation of an expression.
///
/// See section 3.3.2.1.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct Assignment {
    pub target: Variable,
    #[recurse(ignore)]
    pub deref: bool,
    /// `true` when the assignment was written with the TwinCAT/CODESYS `REF=`
    /// reference-binding operator rather than `:=`. The value is an
    /// `ExprKind::Ref` either way (so the backend is identical to `r := REF(x)`);
    /// this flag only lets the renderer reproduce the original `REF=` surface
    /// syntax. See `specs/design/reference-to-twincat.md`.
    #[recurse(ignore)]
    pub ref_bind: bool,
    /// `true` when written with the TwinCAT/CODESYS `S=` set-bind operator:
    /// `target` is set `TRUE` when `value` is `TRUE` and left unchanged
    /// otherwise (never cleared). Mutually exclusive with `reset_bind`.
    #[recurse(ignore)]
    pub set_bind: bool,
    /// `true` when written with the TwinCAT/CODESYS `R=` reset-bind operator:
    /// the mirror of `set_bind` (`target` is cleared `FALSE` when `value` is
    /// `TRUE`, left unchanged otherwise).
    #[recurse(ignore)]
    pub reset_bind: bool,
    pub value: Expr,
    #[located(position)]
    pub span: SourceSpan,
}

/// If selection statement.
///
/// See section 3.3.2.3.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct If {
    pub expr: Expr,
    pub body: Vec<StmtKind>,
    pub else_ifs: Vec<ElseIf>,
    pub else_body: Vec<StmtKind>,
    #[located(position)]
    pub span: SourceSpan,
}

#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct ElseIf {
    pub expr: Expr,
    pub body: Vec<StmtKind>,
}

/// Case selection statement.
///
/// See section 3.3.2.3.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct Case {
    /// An expression, the result of which is used to select a particular case.
    pub selector: Expr,
    pub statement_groups: Vec<CaseStatementGroup>,
    pub else_body: Vec<StmtKind>,
    #[located(position)]
    pub span: SourceSpan,
}

/// A group of statements that can be selected within a case.
///
/// See section 3.3.2.3.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub struct CaseStatementGroup {
    pub selectors: Vec<CaseSelectionKind>,
    pub statements: Vec<StmtKind>,
}

/// A particular value that selects a case statement group.
///
/// See section 3.3.2.3.
#[derive(Debug, PartialEq, Clone, Recurse)]
pub enum CaseSelectionKind {
    Subrange(Subrange),
    SignedInteger(SignedInteger),
    /// An integer written with its type (`INT#5:`), an extension to
    /// Edition 2.
    TypedInteger(TypedInteger),
    EnumeratedValue(EnumeratedValue),
    /// A radix-prefixed bit-string literal used as a `CASE` label (e.g.
    /// `16#D012:`, `2#1010:`).
    BitStringLiteral(BitStringLiteral),
}

/// The for loop statement.
///
/// See section 3.3.2.4.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct For {
    /// The variable that is assigned and contains the value for each loop
    /// iteration. The grammar takes a name, which may be one of a named
    /// global variable list's variables, or a name with one subscript list,
    /// an element of an array (under `--allow-array-element-for-control`).
    pub control: SymbolicVariableKind,
    pub from: Expr,
    pub to: Expr,
    pub step: Option<Expr>,
    pub body: Vec<StmtKind>,
    #[located(position)]
    pub span: SourceSpan,
}

/// The while loop statement.
///
/// See section 3.3.2.4.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct While {
    pub condition: Expr,
    pub body: Vec<StmtKind>,
    #[located(position)]
    pub span: SourceSpan,
}

/// The repeat loop statement.
///
/// See section 3.3.2.4.
#[derive(Debug, PartialEq, Clone, Recurse, Located)]
pub struct Repeat {
    pub until: Expr,
    pub body: Vec<StmtKind>,
    #[located(position)]
    pub span: SourceSpan,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn array_variable_display_when_single_subscript_then_formats_with_brackets() {
        let array_var = ArrayVariable {
            subscripted_variable: Box::new(SymbolicVariableKind::Named(NamedVariable::new(
                Id::from("data"),
            ))),
            subscripts: vec![Expr::new(ExprKind::integer_literal("0"))],
        };

        let result = format!("{}", array_var);

        assert_eq!(result, "data[0]");
    }

    #[test]
    fn array_variable_display_when_multiple_subscripts_then_formats_with_comma_separated() {
        let array_var = ArrayVariable {
            subscripted_variable: Box::new(SymbolicVariableKind::Named(NamedVariable::new(
                Id::from("matrix"),
            ))),
            subscripts: vec![
                Expr::new(ExprKind::integer_literal("1")),
                Expr::new(ExprKind::integer_literal("2")),
            ],
        };

        let result = format!("{}", array_var);

        assert_eq!(result, "matrix[1, 2]");
    }

    #[test]
    fn array_variable_display_when_variable_subscript_then_formats_variable_name() {
        let array_var = ArrayVariable {
            subscripted_variable: Box::new(SymbolicVariableKind::Named(NamedVariable::new(
                Id::from("arr"),
            ))),
            subscripts: vec![Expr::new(ExprKind::named_variable("i"))],
        };

        let result = format!("{}", array_var);

        assert_eq!(result, "arr[i]");
    }

    #[test]
    fn display_when_named_variable_then_name() {
        let v = Variable::named("x");
        assert_eq!(format!("{v}"), "x");
    }

    #[test]
    fn display_when_structured_variable_then_dot_notation() {
        let v = Variable::structured("rec", "field");
        assert_eq!(format!("{v}"), "rec.field");
    }

    #[test]
    fn display_when_bit_access_variable_then_dot_index() {
        let ba = BitAccessVariable {
            variable: Box::new(SymbolicVariableKind::Named(NamedVariable::new(Id::from(
                "val",
            )))),
            index: Integer::new("3", SourceSpan::default()).unwrap(),
        };
        assert_eq!(format!("{ba}"), "val.3");
    }

    #[test]
    fn display_when_deref_variable_then_caret() {
        let d = DerefVariable {
            variable: Box::new(SymbolicVariableKind::Named(NamedVariable::new(Id::from(
                "ptr",
            )))),
        };
        assert_eq!(format!("{d}"), "ptr^");
    }

    #[test]
    fn display_when_param_assignment_positional_then_value() {
        let pa = ParamAssignmentKind::positional(ExprKind::integer_literal("42"));
        assert_eq!(format!("{pa}"), "42");
    }

    #[test]
    fn display_when_param_assignment_named_then_name_assign_value() {
        let pa = ParamAssignmentKind::named("in1", ExprKind::integer_literal("5"));
        assert_eq!(format!("{pa}"), "in1 := 5");
    }

    #[test]
    fn display_when_param_assignment_output_then_arrow() {
        let pa = ParamAssignmentKind::Output(Output {
            not: false,
            src: Id::from("out1"),
            tgt: Variable::named("result"),
            value: None,
        });
        assert_eq!(format!("{pa}"), "out1 => result");
    }

    #[test]
    fn display_when_param_assignment_output_not_then_not_arrow() {
        let pa = ParamAssignmentKind::Output(Output {
            not: true,
            src: Id::from("out1"),
            tgt: Variable::named("result"),
            value: None,
        });
        assert_eq!(format!("{pa}"), "NOT out1 => result");
    }

    fn output(not: bool) -> Output {
        Output {
            not,
            src: Id::from("q").with_position(SourceSpan::range(10, 11)),
            tgt: Variable::named("result"),
            value: None,
        }
    }

    #[test]
    fn read_when_output_then_call_output_where_output_written() {
        let read = output(false).read();
        assert_eq!(read.kind, ExprKind::CallOutput(Id::from("q")));
        assert_eq!(read.span, SourceSpan::range(10, 11));
    }

    #[test]
    fn read_when_negated_output_then_not_of_call_output() {
        let read = output(true).read();
        let ExprKind::UnaryOp(unary) = &read.kind else {
            panic!("expected a NOT, got {read:?}");
        };
        assert_eq!(unary.op, UnaryOp::Not);
        assert_eq!(unary.term.kind, ExprKind::CallOutput(Id::from("q")));
        assert_eq!(read.span, SourceSpan::range(10, 11));
    }

    #[test]
    fn display_when_call_output_then_output_name() {
        assert_eq!(format!("{}", output(false).read()), "q");
    }

    #[test]
    fn display_when_param_assignment_output_with_value_then_arrow() {
        let mut out = output(false);
        out.value = Some(out.read());
        assert_eq!(
            format!("{}", ParamAssignmentKind::Output(out)),
            "q => result"
        );
    }

    #[test]
    fn display_when_compare_op_then_symbol() {
        assert_eq!(format!("{}", CompareOp::Or), "OR");
        assert_eq!(format!("{}", CompareOp::Xor), "XOR");
        assert_eq!(format!("{}", CompareOp::And), "AND");
        assert_eq!(format!("{}", CompareOp::Eq), "=");
        assert_eq!(format!("{}", CompareOp::Ne), "<>");
        assert_eq!(format!("{}", CompareOp::Lt), "<");
        assert_eq!(format!("{}", CompareOp::Gt), ">");
        assert_eq!(format!("{}", CompareOp::LtEq), "<=");
        assert_eq!(format!("{}", CompareOp::GtEq), ">=");
    }

    #[test]
    fn display_when_operator_then_symbol() {
        assert_eq!(format!("{}", Operator::Add), "+");
        assert_eq!(format!("{}", Operator::Sub), "-");
        assert_eq!(format!("{}", Operator::Mul), "*");
        assert_eq!(format!("{}", Operator::Div), "/");
        assert_eq!(format!("{}", Operator::Mod), "MOD");
        assert_eq!(format!("{}", Operator::Pow), "**");
    }

    #[test]
    fn display_when_unary_op_then_symbol() {
        assert_eq!(format!("{}", UnaryOp::Neg), "-");
        assert_eq!(format!("{}", UnaryOp::Not), "NOT");
    }

    #[test]
    fn display_when_expr_kind_const_then_value() {
        let expr = ExprKind::integer_literal("10");
        assert_eq!(format!("{expr}"), "10");
    }

    #[test]
    fn display_when_expr_kind_variable_then_name() {
        let expr = ExprKind::named_variable("x");
        assert_eq!(format!("{expr}"), "x");
    }

    #[test]
    fn display_when_expr_kind_compare_then_formatted() {
        let expr = ExprKind::compare(
            CompareOp::Gt,
            ExprKind::named_variable("a"),
            ExprKind::integer_literal("0"),
        );
        assert_eq!(format!("{expr}"), "a > 0");
    }

    #[test]
    fn display_when_expr_kind_binary_then_formatted() {
        let expr = ExprKind::binary(
            Operator::Add,
            ExprKind::named_variable("x"),
            ExprKind::integer_literal("1"),
        );
        assert_eq!(format!("{expr}"), "x + 1");
    }

    #[test]
    fn display_when_expr_kind_unary_then_formatted() {
        let expr = ExprKind::unary(UnaryOp::Neg, ExprKind::named_variable("x"));
        assert_eq!(format!("{expr}"), "-x");
    }

    #[test]
    fn display_when_function_then_name_with_parens() {
        let func = Function::new(Id::from("ABS"), vec![]);
        assert_eq!(format!("{func}"), "ABS(...)");
    }

    #[test]
    fn eq_when_function_differs_only_in_library_prefix_then_equal() {
        let plain = Function::new(Id::from("LTRUNC"), vec![]);
        let prefixed = Function {
            qualifier: Some(Id::from("Tc2_Math")),
            ..plain.clone()
        };
        assert_eq!(plain, prefixed);
    }

    #[test]
    fn display_when_late_bound_then_value() {
        let lb = LateBound {
            value: Id::from("my_val"),
        };
        assert_eq!(format!("{lb}"), "my_val");
    }

    #[test]
    fn display_when_symbolic_variable_kind_named_then_name() {
        let svk = SymbolicVariableKind::Named(NamedVariable::new(Id::from("foo")));
        assert_eq!(format!("{svk}"), "foo");
    }

    #[test]
    fn type_id_when_stated_or_inferred_then_the_type() {
        let id = TypeId::from_raw(7);

        assert_eq!(ExprType::Concrete(id).type_id(), Some(id));
        assert_eq!(ExprType::Inferred(id).type_id(), Some(id));
    }

    #[test]
    fn type_id_when_category_or_null_then_none() {
        assert_eq!(ExprType::Literal(GenericTypeName::AnyInt).type_id(), None);
        assert_eq!(ExprType::Null.type_id(), None);
    }
}
