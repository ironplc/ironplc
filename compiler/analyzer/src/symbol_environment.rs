use indexmap::IndexMap;
use ironplc_dsl::common::{
    Accessor, AddressAssignment, ConstantKind, DeclarationQualifier, TypeName, VariableType,
};
use ironplc_dsl::core::{Id, Located};
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::scope::ScopeNode;
use ironplc_dsl::textual::SelfRefKind;
use ironplc_dsl::type_id::TypeId;
use ironplc_problems::Problem;

/// A scope's position in the nesting tree: the chain of declaration
/// names from the library root.
///
/// A function block is `⟨FB_Motor⟩`; a method declared on it is
/// `⟨FB_Motor, GetSpeed⟩`. Scopes are nameable, which is why this is a
/// path of names rather than an id assigned to an AST node.
///
/// Never empty: an empty path would be the global scope, which
/// [`ScopeKind::Global`] already represents.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScopePath(Vec<Id>);

impl ScopePath {
    pub fn new(segments: Vec<Id>) -> Self {
        debug_assert!(
            !segments.is_empty(),
            "a scope path is never empty; the empty scope is ScopeKind::Global"
        );
        Self(segments)
    }

    pub fn segments(&self) -> &[Id] {
        &self.0
    }
}

impl From<Id> for ScopePath {
    /// A scope directly inside the library, such as a function block.
    fn from(name: Id) -> Self {
        Self::new(vec![name])
    }
}

/// Tracks the scope a traversal is in, from the `enter_scope` and
/// `exit_scope` hooks, so that a pass can look names up in the
/// [`SymbolEnvironment`] from where it is.
#[derive(Debug, Default)]
pub(crate) struct ScopeTracker {
    /// The chain of declaration names the traversal is inside, outermost
    /// first.
    path: Vec<Id>,
}

impl ScopeTracker {
    /// The name `node`'s scope is known by in a [`ScopePath`]. Every pass
    /// that keys symbols by scope tracks scopes with this type, so they all
    /// name a scope the same way.
    fn name_of(node: &ScopeNode<'_>) -> Id {
        match node {
            ScopeNode::Function(node) => node.name.clone(),
            ScopeNode::FunctionBlock(node) => node.name.id.clone(),
            ScopeNode::Program(node) => node.name.clone(),
            // An accessor is named after its property, so GET and SET would
            // share a scope; the accessor keeps them apart. `.` cannot
            // appear in an identifier, so this never names a method.
            ScopeNode::Method(node) => match node.accessor {
                None => node.name.clone(),
                Some(accessor) => {
                    let suffix = match accessor {
                        Accessor::Get => "GET",
                        Accessor::Set => "SET",
                    };
                    Id::from(&format!("{}.{suffix}", node.name.original()))
                        .with_position(node.name.span.clone())
                }
            },
            ScopeNode::MethodPrototype(node) => node.name.clone(),
            ScopeNode::Interface(node) => node.name.clone(),
            ScopeNode::GlobalVariableList(node) => node.name.clone(),
        }
    }

    /// Enters the scope `node` opens.
    pub(crate) fn enter(&mut self, node: &ScopeNode<'_>) {
        self.path.push(Self::name_of(node));
    }

    /// Leaves the innermost scope.
    pub(crate) fn exit(&mut self) {
        self.path.pop();
    }

    /// The scope the traversal is in.
    pub(crate) fn current(&self) -> ScopeKind {
        if self.path.is_empty() {
            ScopeKind::Global
        } else {
            ScopeKind::Named(ScopePath::new(self.path.clone()))
        }
    }

    /// The scope `node` opens when the traversal enters it from the
    /// current scope, for a pass that declares into it before entering.
    pub(crate) fn scope_of(&self, node: &ScopeNode<'_>) -> ScopeKind {
        let mut path = self.path.clone();
        path.push(Self::name_of(node));
        ScopeKind::Named(ScopePath::new(path))
    }
}

/// Represents the kind of scope a symbol belongs to
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ScopeKind {
    /// Global scope (library level)
    Global,
    /// Named scope (function, function block, program, method, etc.)
    Named(ScopePath),
}

/// Represents the kind of symbol
#[derive(Debug, Clone, PartialEq)]
pub enum SymbolKind {
    /// Variable declaration
    Variable,
    /// Function parameter (input)
    Parameter,
    /// Function parameter (output)
    OutputParameter,
    /// Function parameter (input/output)
    InOutParameter,
    /// Function block declaration
    FunctionBlock,
    /// Program declaration
    Program,
    /// Configuration declaration
    Configuration,
    /// Type declaration
    Type,
    /// Constant declaration
    #[allow(unused)]
    Constant,
    /// Structure element
    StructureElement,
    /// Edge variable (rising/falling edge)
    EdgeVariable,
    /// The implicit result variable of a function, or of a method that
    /// declares a return type: the declaration's own name, assigned by its
    /// body (`F := ...` inside `FUNCTION F`). A declared variable of the
    /// same name replaces it.
    ResultVariable,
    /// A `PROPERTY` of a function block, recorded in the block's scope.
    /// Reading or writing it by name is not implemented yet.
    Property,
}

/// Metadata associated with a symbol
#[derive(Debug, Clone)]
pub struct SymbolInfo {
    /// The kind of symbol
    pub kind: SymbolKind,
    /// The scope where this symbol is declared
    pub scope: ScopeKind,
    /// The scope where this symbol is visible (for scoping rules)
    pub visibility_scope: ScopeKind,
    /// Whether this symbol is a reference to an external declaration
    pub is_external: bool,
    /// For variables, the id of the declared type in the type
    /// environment. `None` for symbols that are not variables and for a
    /// variable whose type the analyzer could not resolve.
    pub type_id: Option<TypeId>,
    /// The variable type qualifier (VAR, VAR_INPUT, VAR_OUTPUT, etc.)
    pub variable_type: Option<VariableType>,
    /// The qualifier the declaration was written with (CONSTANT, RETAIN,
    /// etc.). Recorded before the compiler infers constants, so a variable
    /// that is never written but not declared `CONSTANT` is not constant here.
    pub qualifier: Option<DeclarationQualifier>,
    /// The direct address of a located variable (`AT %IX0.0`); see
    /// [`Self::address_text`] for how it is written.
    pub address: Option<AddressAssignment>,
    /// Source location information
    pub span: ironplc_dsl::core::SourceSpan,
    /// Declared by the compiler rather than by source, such as the implicit
    /// uptime globals. There is no source location to point at, and a user
    /// declaration of the name is reported as reserved.
    pub compiler_provided: bool,
    /// For a function block, whether it is declared `ABSTRACT`: it exists
    /// only to be extended and cannot be instantiated.
    pub is_abstract: bool,
    /// For a function block, the function block it `EXTENDS`, whose
    /// fields its own scope sees as well.
    pub extends: Option<TypeName>,
    /// The value the variable holds for the whole run, when it is known:
    /// the literal a `CONSTANT` variable, declared or inferred, is
    /// initialized with. `xform_mark_unwritten_constants`, the pass that
    /// settles which variables are constant, records it (see
    /// `specs/design/constant-variable-inference.md`), so it is `None`
    /// until that pass has run, for a variable that may change, and for a
    /// constant whose initializer is not one literal (an array, a
    /// structure). A `VAR_EXTERNAL` records nothing: its global holds the
    /// value, which [`SymbolEnvironment::constant_value`] reaches.
    pub constant_value: Option<ConstantKind>,
    /// Whether `xform_mark_unwritten_constants` marked the declaration
    /// `CONSTANT` because nothing writes it (see
    /// `specs/design/constant-variable-inference.md`). `qualifier` keeps
    /// the qualifier the declaration was written with.
    pub inferred_constant: bool,
}

impl SymbolInfo {
    pub fn new(kind: SymbolKind, scope: ScopeKind, span: ironplc_dsl::core::SourceSpan) -> Self {
        Self {
            kind,
            scope: scope.clone(),
            visibility_scope: scope,
            is_external: false,
            type_id: None,
            variable_type: None,
            qualifier: None,
            address: None,
            span,
            compiler_provided: false,
            is_abstract: false,
            extends: None,
            constant_value: None,
            inferred_constant: false,
        }
    }

    fn with_compiler_provided(mut self) -> Self {
        self.compiler_provided = true;
        self
    }

    /// Set the function block a function block `EXTENDS`
    pub fn with_extends(mut self, extends: Option<TypeName>) -> Self {
        self.extends = extends;
        self
    }

    /// Set whether a function block is declared `ABSTRACT`
    pub fn with_abstract(mut self, is_abstract: bool) -> Self {
        self.is_abstract = is_abstract;
        self
    }

    pub fn with_external(mut self, is_external: bool) -> Self {
        self.is_external = is_external;
        self
    }

    /// Set the id of the variable's declared type
    pub fn with_type_id(mut self, type_id: Option<TypeId>) -> Self {
        self.type_id = type_id;
        self
    }

    pub fn with_variable_type(mut self, vt: VariableType) -> Self {
        self.variable_type = Some(vt);
        self
    }

    pub fn with_address(mut self, addr: AddressAssignment) -> Self {
        self.address = Some(addr);
        self
    }

    /// The direct address as IEC 61131-3 writes it, such as `%IX0.0`. An
    /// incomplete address keeps its `*` (`%I*`): the MCP tools `symbols` and
    /// `project_io` report this text, and `%I` alone is not an address.
    pub fn address_text(&self) -> Option<String> {
        self.address.as_ref().map(AddressAssignment::to_string)
    }

    pub fn with_qualifier(mut self, qualifier: DeclarationQualifier) -> Self {
        self.qualifier = Some(qualifier);
        self
    }

    /// Whether the variable was declared `CONSTANT`.
    pub fn is_constant(&self) -> bool {
        self.qualifier == Some(DeclarationQualifier::Constant)
    }

    /// Whether the variable is `CONSTANT`, declared so or inferred to be
    /// (REQ-CVI-analyzer-062).
    pub fn is_constant_after_inference(&self) -> bool {
        self.is_constant() || self.inferred_constant
    }
}

/// A variable declaration, named by the scope it is declared in and its
/// name.
///
/// This is not an id the analyzer allocates. It is how the program itself
/// names a declaration: a name is declared at most once in a scope
/// (`P4014`), so the pair is unique in a library that analysis accepts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeclRef {
    /// The scope the declaration is in. For a field a function block
    /// inherits through `EXTENDS`, this is the scope of the block that
    /// declares it, not of the block that uses it.
    pub scope: ScopeKind,
    /// The name, as the declaration spells it.
    pub name: Id,
}

/// What a name refers to when a body uses it as a variable. See
/// [`SymbolEnvironment::resolve_variable`].
///
/// `decl` names the variable, and `info` describes the declaration the name
/// reaches from where it is used. They are the same declaration except
/// through a `VAR_EXTERNAL`: `decl` is then the global the external names,
/// which is the variable a read or a write reaches, and `info` is the
/// `VAR_EXTERNAL` declaration itself, whose qualifier is the one the body
/// sees.
#[derive(Debug, Clone)]
pub enum Resolution<'a> {
    /// A variable the reference may use.
    Variable { decl: DeclRef, info: &'a SymbolInfo },
    /// A global the scope does not reach: the name is a `VAR_GLOBAL`, and
    /// nothing nearer (such as a `VAR_EXTERNAL`) declares it.
    GlobalNotVisible { decl: DeclRef, info: &'a SymbolInfo },
    /// The name is declared, but not as a variable (a type, a program, a
    /// function block, ...).
    NotAVariable,
    /// Nothing visible declares the name.
    Undeclared,
}

impl<'a> Resolution<'a> {
    /// The variable the name refers to, whether or not the scope reaches
    /// it.
    ///
    /// For a caller that types or checks a variable. A global the scope
    /// does not reach is still answered for: reporting it is the job of
    /// the rule that reports an undefined variable, and a second pass
    /// that refused it would only lose what is known about the variable.
    pub fn declared(self) -> Option<&'a SymbolInfo> {
        match self {
            Resolution::Variable { info, .. } | Resolution::GlobalNotVisible { info, .. } => {
                Some(info)
            }
            Resolution::NotAVariable | Resolution::Undeclared => None,
        }
    }
}

/// Whether `kind` is a variable: the kinds a `VAR*` block declares.
fn is_variable(kind: &SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Variable
            | SymbolKind::Parameter
            | SymbolKind::OutputParameter
            | SymbolKind::InOutParameter
            | SymbolKind::EdgeVariable
            | SymbolKind::Constant
    )
}

/// Whether a body can name `kind` as a variable: the kinds a `VAR*` block
/// declares, and the result variable of a function or method.
fn is_named_as_variable(kind: &SymbolKind) -> bool {
    is_variable(kind) || *kind == SymbolKind::ResultVariable
}

/// Whether `kind` is a member of a function block: a variable, or a
/// property, which shares its block's scope with the block's variables.
fn is_member(kind: &SymbolKind) -> bool {
    is_variable(kind) || *kind == SymbolKind::Property
}

/// The problem a second declaration of a name in one scope is: `P4014` for
/// a variable or property repeating a variable or property, otherwise
/// whatever a repeated global declaration is.
fn repeated_symbol(existing: &SymbolKind, repeat: &SymbolKind) -> Option<Problem> {
    if is_member(existing) && is_member(repeat) {
        return Some(Problem::SymbolDeclDuplicated);
    }
    repeated_declaration(existing, repeat)
}

/// The diagnostic for a source declaration of a name the compiler provides.
fn reserved_name(name: &Id) -> Diagnostic {
    Diagnostic::problem(
        Problem::SymbolDeclDuplicated,
        Label::span(
            name.span(),
            "Variable name is reserved for a compiler-provided global",
        ),
    )
    .with_context_id("name", name)
    .with_help(
        "The compiler declares this global when --allow-system-uptime-global is on. \
         Remove the declaration to read the compiler's value, or rename the variable.",
    )
}

/// The problem a second global declaration of a name is, when `existing`
/// and `repeat` are both declarations and at least one is a program or a
/// configuration. A pair of types or function blocks is the type
/// environment's to report. The global scope also holds global variables.
/// A variable repeating a variable is [`repeated_symbol`]'s to report, so a
/// pair involving a variable is `None` here.
fn repeated_declaration(existing: &SymbolKind, repeat: &SymbolKind) -> Option<Problem> {
    let is_declaration = |kind: &SymbolKind| {
        matches!(
            kind,
            SymbolKind::Type
                | SymbolKind::FunctionBlock
                | SymbolKind::Program
                | SymbolKind::Configuration
        )
    };
    let is_unit =
        |kind: &SymbolKind| matches!(kind, SymbolKind::Program | SymbolKind::Configuration);
    if !is_declaration(existing) || !is_declaration(repeat) {
        return None;
    }
    if !is_unit(existing) && !is_unit(repeat) {
        return None;
    }
    Some(Problem::PouDeclNameDuplicated)
}

/// The diagnostic for `name` declared again at its own span when `first`
/// already declares it. Shared with the transform that feeds this
/// environment, which reports a function repeating a symbol the same way.
pub(crate) fn duplicate_declaration(
    problem: Problem,
    name: &Id,
    first: ironplc_dsl::core::SourceSpan,
) -> Diagnostic {
    Diagnostic::problem(
        problem,
        Label::span(name.span(), "Declaration repeats an earlier name"),
    )
    .with_context_id("name", name)
    .with_secondary(Label::span(first, "First declaration"))
}

/// The main symbol environment that tracks all symbols across the library.
///
/// Symbols are kept in insertion order so that every accessor that returns
/// a list reports symbols in declaration order, run after run.
pub struct SymbolEnvironment {
    /// Global symbols (types, functions, function blocks, programs)
    global_symbols: IndexMap<Id, SymbolInfo>,
    /// Scoped symbols (variables within functions, function blocks, etc.)
    scoped_symbols: IndexMap<ScopeKind, IndexMap<Id, SymbolInfo>>,
    /// Whether a body may use a `VAR_GLOBAL` directly, without a
    /// `VAR_EXTERNAL` naming it. The vendor dialects that declare globals
    /// in top-level lists (`--allow-top-level-var-global`) allow it; IEC
    /// 61131-3 reaches a global only through `VAR_EXTERNAL`.
    bare_globals: bool,
}

impl SymbolEnvironment {
    pub fn new() -> Self {
        Self {
            global_symbols: IndexMap::new(),
            scoped_symbols: IndexMap::new(),
            bare_globals: false,
        }
    }

    /// Set whether a body may use a `VAR_GLOBAL` directly, without a
    /// `VAR_EXTERNAL` naming it.
    ///
    /// The environment holds this, rather than each lookup being told, so
    /// that every caller of [`Self::resolve_variable`] gets the same
    /// answer for the same name.
    pub fn with_bare_globals(mut self, bare_globals: bool) -> Self {
        self.bare_globals = bare_globals;
        self
    }

    /// Insert a symbol into the environment.
    ///
    /// A name declared twice in one scope is returned as a diagnostic and
    /// the first declaration is kept, so analysis continues on it: `P4014`
    /// for a variable repeating a variable in any scope, `P4013` for a
    /// program or configuration repeating a global declaration. The type
    /// environment owns the same check for the kinds it holds (data types,
    /// function blocks, interfaces), so a pair of those is not reported
    /// again here. Every other pair is recorded without a uniqueness check,
    /// the later declaration replacing the earlier one.
    pub fn insert(
        &mut self,
        name: &Id,
        kind: SymbolKind,
        scope: &ScopeKind,
    ) -> Result<(), Diagnostic> {
        self.insert_symbol(name, SymbolInfo::new(kind, scope.clone(), name.span()))
    }

    /// Insert a symbol the compiler declares, such as an implicit global.
    ///
    /// A later source declaration of the name is reported as reserved rather
    /// than as a repeat of a declaration the user could go and look at.
    pub fn insert_compiler_provided(
        &mut self,
        name: &Id,
        kind: SymbolKind,
        scope: &ScopeKind,
        type_id: Option<TypeId>,
    ) -> Result<(), Diagnostic> {
        self.insert_symbol(
            name,
            SymbolInfo::new(kind, scope.clone(), name.span())
                .with_type_id(type_id)
                .with_compiler_provided(),
        )
    }

    /// Insert a variable with direction, declaration qualifier, the id of
    /// its declared type and optional hardware address. The symbol's kind
    /// follows from the section the variable is declared in.
    ///
    /// A name already declared in the scope is returned as `P4014`, as for
    /// [`Self::insert`].
    pub fn insert_variable(
        &mut self,
        name: &Id,
        scope: &ScopeKind,
        variable_type: VariableType,
        qualifier: DeclarationQualifier,
        type_id: Option<TypeId>,
        address: Option<AddressAssignment>,
    ) -> Result<(), Diagnostic> {
        let kind = match variable_type {
            VariableType::Input => SymbolKind::Parameter,
            VariableType::Output => SymbolKind::OutputParameter,
            VariableType::InOut => SymbolKind::InOutParameter,
            _ => SymbolKind::Variable,
        };
        let mut symbol_info = SymbolInfo::new(kind, scope.clone(), name.span())
            .with_variable_type(variable_type.clone())
            .with_qualifier(qualifier)
            .with_type_id(type_id);
        if let Some(addr) = address {
            symbol_info = symbol_info.with_address(addr);
        }
        if variable_type == VariableType::External {
            symbol_info = symbol_info.with_external(true);
        }
        self.insert_symbol(name, symbol_info)
    }

    /// Insert a symbol described by `info`, in `info`'s scope.
    ///
    /// A repeated name is reported as for [`Self::insert`].
    pub fn insert_info(&mut self, name: &Id, info: SymbolInfo) -> Result<(), Diagnostic> {
        self.insert_symbol(name, info)
    }

    /// The one insertion path: checks the scope for a repeated name, then
    /// records the symbol in that scope.
    ///
    /// The global scope has its own map; [`Self::symbols_in`] is the read
    /// side of this choice.
    fn insert_symbol(&mut self, name: &Id, info: SymbolInfo) -> Result<(), Diagnostic> {
        let symbols = match &info.scope {
            ScopeKind::Global => &mut self.global_symbols,
            ScopeKind::Named(_) => self.scoped_symbols.entry(info.scope.clone()).or_default(),
        };
        if let Some(existing) = symbols.get(name) {
            if existing.compiler_provided && is_variable(&info.kind) {
                return Err(reserved_name(name));
            }
            if let Some(problem) = repeated_symbol(&existing.kind, &info.kind) {
                return Err(duplicate_declaration(problem, name, existing.span.clone()));
            }
        }
        symbols.insert(name.clone(), info);
        Ok(())
    }

    /// Finds a symbol visible from the given scope.
    ///
    /// Walks outward through the enclosing scopes and then the global
    /// scope, so a method body sees its function block's fields and an
    /// inner declaration shadows an outer one of the same name. A
    /// function block's scope is followed by those of the function blocks
    /// it `EXTENDS`, nearest first, so a derived block and its methods see
    /// the fields it inherits.
    pub fn find(&self, name: &Id, scope: &ScopeKind) -> Option<&SymbolInfo> {
        self.find_declaration(name, scope).map(|(_, info)| info)
    }

    /// As [`Self::find`], with the name as the declaration spells it.
    fn find_declaration(&self, name: &Id, scope: &ScopeKind) -> Option<(&Id, &SymbolInfo)> {
        self.visible_scopes(scope)
            .iter()
            .find_map(|scope| self.symbols_in(scope)?.get_key_value(name))
    }

    /// The declaration `name` refers to as a variable from the scope
    /// `from`, by the language's scope rules.
    ///
    /// This is the one place that decides which declaration a variable
    /// reference names. It applies, in order:
    ///
    /// 1. **Lookup order.** The nearest declaration of the name is the one
    ///    [`Self::find`] returns: the enclosing scopes innermost first,
    ///    then the `EXTENDS` chain, then the global scope. A nearer
    ///    declaration that is not a variable still hides a farther one
    ///    that is.
    /// 2. **Global visibility.** A `VAR_GLOBAL` is reached through a
    ///    `VAR_EXTERNAL`, which is a variable of the scope that declares
    ///    it, unless the dialect lets a body use globals directly
    ///    ([`Self::with_bare_globals`]). A global the compiler provides is
    ///    always usable.
    /// 3. **A `VAR_EXTERNAL` is its global.** A name that reaches a
    ///    `VAR_EXTERNAL` declaration resolves to the global variable of
    ///    that name, which the declaration gives the body access to. The
    ///    external is not a variable of its own, so every unit that names
    ///    one global through an external resolves to one [`DeclRef`].
    ///
    /// An external that names no global variable is an error, which
    /// `rule_var_external_matches_global` reports. It resolves to its own
    /// declaration, so that the rest of the body is still checked.
    pub fn resolve_variable(&self, name: &Id, from: &ScopeKind) -> Resolution<'_> {
        let Some((declared, info)) = self.find_declaration(name, from) else {
            return Resolution::Undeclared;
        };
        if !is_named_as_variable(&info.kind) {
            return Resolution::NotAVariable;
        }
        let global = info
            .is_external
            .then(|| self.global_variable(name))
            .flatten();
        let decl = match global {
            Some((global_name, _)) => DeclRef {
                scope: ScopeKind::Global,
                name: global_name.clone(),
            },
            None => DeclRef {
                scope: info.scope.clone(),
                name: declared.clone(),
            },
        };
        if self.is_usable(info) {
            Resolution::Variable { decl, info }
        } else {
            Resolution::GlobalNotVisible { decl, info }
        }
    }

    /// Records `value` as the value the variable `name`, declared in
    /// `scope`, holds for the whole run (see [`SymbolInfo::constant_value`]).
    /// Nothing is recorded when `scope` declares no such name.
    pub fn record_constant_value(&mut self, name: &Id, scope: &ScopeKind, value: ConstantKind) {
        if let Some(info) = self.declared_symbol_mut(name, scope) {
            info.constant_value = Some(value);
        }
    }

    /// Records that the variable `name`, declared in `scope`, was inferred
    /// to be `CONSTANT` (see [`SymbolInfo::inferred_constant`]). Nothing is
    /// recorded when `scope` declares no such name.
    pub(crate) fn record_inferred_constant(&mut self, name: &Id, scope: &ScopeKind) {
        if let Some(info) = self.declared_symbol_mut(name, scope) {
            info.inferred_constant = true;
        }
    }

    /// The symbol `name` that `scope` itself declares, to record what a
    /// later pass learns of it.
    fn declared_symbol_mut(&mut self, name: &Id, scope: &ScopeKind) -> Option<&mut SymbolInfo> {
        let symbols = match scope {
            ScopeKind::Global => Some(&mut self.global_symbols),
            ScopeKind::Named(_) => self.scoped_symbols.get_mut(scope),
        };
        symbols?.get_mut(name)
    }

    /// The value the variable `name` holds for the whole run, reached from
    /// `from` as [`Self::resolve_variable`] reaches it: through a
    /// `VAR_EXTERNAL`, the global's. `None` when the name is not a variable,
    /// when the variable may change, and when its value is not one literal.
    ///
    /// A global the scope does not reach is still answered for, as
    /// [`Resolution::declared`] answers for it: reporting it is the job of
    /// the rule that reports an undefined variable.
    pub fn constant_value(&self, name: &Id, from: &ScopeKind) -> Option<&ConstantKind> {
        let decl = match self.resolve_variable(name, from) {
            Resolution::Variable { decl, .. } | Resolution::GlobalNotVisible { decl, .. } => decl,
            Resolution::NotAVariable | Resolution::Undeclared => return None,
        };
        self.symbols_in(&decl.scope)?
            .get(&decl.name)?
            .constant_value
            .as_ref()
    }

    /// The global variable named `name`, with the name as its declaration
    /// spells it: one a `VAR_GLOBAL` block declares, or one the compiler
    /// provides. `None` when the global scope declares no variable of that
    /// name, whatever else it declares under it.
    ///
    /// This is the variable a `VAR_EXTERNAL` declaration of `name` names.
    pub fn global_variable(&self, name: &Id) -> Option<(&Id, &SymbolInfo)> {
        self.global_symbols
            .get_key_value(name)
            .filter(|(_, info)| is_variable(&info.kind))
    }

    /// Whether a body may use the variable `info` describes by name: every
    /// variable but a `VAR_GLOBAL` the body has to reach through a
    /// `VAR_EXTERNAL`.
    fn is_usable(&self, info: &SymbolInfo) -> bool {
        let is_declared_global =
            info.scope == ScopeKind::Global && info.variable_type == Some(VariableType::Global);
        !is_declared_global || info.compiler_provided || self.bare_globals
    }

    /// The function block `THIS^` or `SUPER^` names from `scope`.
    ///
    /// Inside a function block's body, its methods and its property
    /// accessors, `THIS^` names that block and `SUPER^` the block it
    /// `EXTENDS`. `None` outside a function block (in a program or a
    /// function), and for `SUPER^` in a block that extends nothing.
    pub fn self_type(&self, scope: &ScopeKind, kind: SelfRefKind) -> Option<TypeName> {
        let ScopeKind::Named(path) = scope else {
            return None;
        };
        let unit = &path.segments()[0];
        let block = self.function_block(unit)?;
        match kind {
            SelfRefKind::This => Some(TypeName::from_id(unit)),
            SelfRefKind::Super => block.extends.clone(),
        }
    }

    /// The symbol of the function block named `name`, or `None` when
    /// `name` is not a function block.
    fn function_block(&self, name: &Id) -> Option<&SymbolInfo> {
        self.global_symbols
            .get(name)
            .filter(|info| info.kind == SymbolKind::FunctionBlock)
    }

    /// The scopes a name is looked up in from `scope`, innermost first:
    /// each enclosing scope, the scopes of the function blocks the
    /// outermost one `EXTENDS`, then the global scope.
    fn visible_scopes(&self, scope: &ScopeKind) -> Vec<ScopeKind> {
        let mut scopes = Vec::new();
        if let ScopeKind::Named(path) = scope {
            let segments = path.segments();
            for depth in (1..=segments.len()).rev() {
                scopes.push(ScopeKind::Named(ScopePath::new(segments[..depth].to_vec())));
            }
            scopes.extend(self.base_scopes(&segments[0]));
        }
        scopes.push(ScopeKind::Global);
        scopes
    }

    /// The scopes of the function blocks `unit` `EXTENDS`, nearest first.
    /// Empty when `unit` is not a function block or extends nothing.
    fn base_scopes(&self, unit: &Id) -> Vec<ScopeKind> {
        let mut scopes = Vec::new();
        // The analyzer rejects a cycle in the chain, but a name seen twice
        // still ends the walk rather than looping.
        let mut seen = vec![unit.clone()];
        let mut unit = unit;
        while let Some(base) = self
            .function_block(unit)
            .and_then(|info| info.extends.as_ref())
        {
            if seen.contains(&base.id) {
                break;
            }
            seen.push(base.id.clone());
            scopes.push(ScopeKind::Named(ScopePath::new(vec![base.id.clone()])));
            unit = &base.id;
        }
        scopes
    }

    /// The member named `name` that the function block `block` inherits:
    /// the nearest variable or property of that name that a block it
    /// `EXTENDS` declares, with the name as that declaration spells it.
    /// `None` when no block in the chain declares one, whatever `block`
    /// itself declares.
    pub fn inherited_member(&self, name: &Id, block: &Id) -> Option<(&Id, &SymbolInfo)> {
        self.base_scopes(block).iter().find_map(|scope| {
            self.symbols_in(scope)?
                .get_key_value(name)
                .filter(|(_, info)| is_member(&info.kind))
        })
    }

    /// The variables visible from `scope`, as [`Self::find`] would see
    /// them: innermost scope first, each name listed once at its nearest
    /// declaration. Result variables count as variables.
    pub fn visible_variables(&self, scope: &ScopeKind) -> Vec<(&Id, &SymbolInfo)> {
        let mut visible: IndexMap<&Id, &SymbolInfo> = IndexMap::new();
        for scope in self.visible_scopes(scope) {
            let Some(symbols) = self.symbols_in(&scope) else {
                continue;
            };
            for (name, info) in symbols {
                if is_named_as_variable(&info.kind) {
                    visible.entry(name).or_insert(info);
                }
            }
        }
        visible.into_iter().collect()
    }

    /// The variables of [`Self::visible_variables`] that a body in `scope`
    /// may use by name: all of them but the globals
    /// [`Self::resolve_variable`] answers [`Resolution::GlobalNotVisible`]
    /// for. These are the names worth suggesting for a misspelled one.
    pub fn usable_variables(&self, scope: &ScopeKind) -> Vec<(&Id, &SymbolInfo)> {
        self.visible_variables(scope)
            .into_iter()
            .filter(|(_, info)| self.is_usable(info))
            .collect()
    }

    /// Returns all program declarations from the global scope.
    pub fn get_programs(&self) -> Vec<(&Id, &SymbolInfo)> {
        self.global_symbols
            .iter()
            .filter(|(_, info)| info.kind == SymbolKind::Program)
            .collect()
    }

    /// Returns all function block declarations from the global scope.
    pub fn get_function_blocks(&self) -> Vec<(&Id, &SymbolInfo)> {
        self.global_symbols
            .iter()
            .filter(|(_, info)| info.kind == SymbolKind::FunctionBlock)
            .collect()
    }

    /// The symbols declared directly in `scope`, or `None` when nothing is.
    ///
    /// The global scope lives in its own map, as [`Self::insert_symbol`]
    /// stores it; every other scope is keyed in `scoped_symbols`.
    fn symbols_in(&self, scope: &ScopeKind) -> Option<&IndexMap<Id, SymbolInfo>> {
        match scope {
            ScopeKind::Global => Some(&self.global_symbols),
            ScopeKind::Named(_) => self.scoped_symbols.get(scope),
        }
    }

    /// Returns all variable-like symbols in the given scope (variables,
    /// parameters, output parameters, and in-out parameters). For
    /// [`ScopeKind::Global`] these are the global variables, including the
    /// ones the compiler provides.
    pub fn get_variables_in_scope(&self, scope: &ScopeKind) -> Vec<(&Id, &SymbolInfo)> {
        let Some(scope_symbols) = self.symbols_in(scope) else {
            return vec![];
        };
        scope_symbols
            .iter()
            .filter(|(_, info)| {
                matches!(
                    info.kind,
                    SymbolKind::Variable
                        | SymbolKind::Parameter
                        | SymbolKind::OutputParameter
                        | SymbolKind::InOutParameter
                )
            })
            .collect()
    }

    /// Iterate over every symbol in the environment: the global symbols
    /// first, followed by every scoped symbol across all named scopes.
    #[cfg(test)]
    pub(crate) fn all_symbols(&self) -> impl Iterator<Item = (&Id, &SymbolInfo)> {
        self.global_symbols
            .iter()
            .chain(self.scoped_symbols.values().flat_map(|scope| scope.iter()))
    }
}

impl Default for SymbolEnvironment {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for SymbolEnvironment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SymbolEnvironment")
            .field("global_symbols", &self.global_symbols)
            .field("scoped_symbols", &self.scoped_symbols)
            .finish()
    }
}

#[cfg(test)]
mod resolve_variable_tests;
#[cfg(test)]
mod tests;
