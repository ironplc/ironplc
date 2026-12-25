//! Which declaration a name means when a body uses it as a variable
//! (`specs/design/variable-binding.md`).

use ironplc_dsl::common::{ConstantKind, VariableType};
use ironplc_dsl::core::Id;
use ironplc_dsl::textual::{InstancePath, PathHead};

use crate::bare_names::{AmbiguousName, BareName};

use super::{
    is_named_as_variable, is_variable, ScopeKind, ScopePath, SymbolEnvironment, SymbolInfo,
};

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
    /// More than one global variable list declares the name, or a list and
    /// a `VAR_GLOBAL`, and nothing says which one the reference means.
    Ambiguous(AmbiguousName<'a>),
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
            Resolution::NotAVariable | Resolution::Ambiguous(_) | Resolution::Undeclared => None,
        }
    }
}

impl SymbolEnvironment {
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
    ///    that is. The variables of the global variable lists that a bare
    ///    name reaches come before the global scope
    ///    ([`BareNames::resolve`](crate::bare_names::BareNames::resolve)).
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
        match self.bare_names.resolve(name, from) {
            BareName::NotInList => {}
            BareName::InList(list) => return self.resolve_list_variable(list, name),
            BareName::Ambiguous(ambiguous) => return Resolution::Ambiguous(ambiguous),
        }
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

    /// Records that `list` is the name of a named global variable list,
    /// whose variables are declared in the list's own scope.
    pub(crate) fn insert_variable_list(&mut self, list: &Id) {
        self.variable_lists.insert(list.clone());
    }

    /// Whether `name` is the name of a named global variable list.
    pub fn is_variable_list(&self, name: &Id) -> bool {
        self.variable_lists.contains(name)
    }

    /// Whether `path`, written in the scope `from`, starts at a name that
    /// could be more than one global variable.
    ///
    /// `rule_use_declared_symbolic_var` reports the name, so a rule that
    /// finds no instance at the end of the path has nothing to add.
    pub(crate) fn starts_at_ambiguous_name(&self, path: &InstancePath, from: &ScopeKind) -> bool {
        matches!(&path.head, PathHead::Named(name)
            if matches!(self.resolve_variable(name, from), Resolution::Ambiguous(_)))
    }

    /// The variable `name` that the named global variable list `list`
    /// declares: the one `GVL.nCount` names.
    ///
    /// The answer does not depend on where the reference is: a list's
    /// variable is reached the same way from every body. Whether a
    /// variable with the list's name hides the list is decided before
    /// this is asked, when `xform_resolve_late_bound_expr_kind` records the
    /// reference as a list's variable. `Undeclared` when `list` is not a
    /// list or declares no variable `name`.
    pub fn resolve_list_variable(&self, list: &Id, name: &Id) -> Resolution<'_> {
        if !self.is_variable_list(list) {
            return Resolution::Undeclared;
        }
        let scope = ScopeKind::Named(ScopePath::from(list.clone()));
        let Some((declared, info)) = self
            .symbols_in(&scope)
            .and_then(|symbols| symbols.get_key_value(name))
            .filter(|(_, info)| is_variable(&info.kind))
        else {
            return Resolution::Undeclared;
        };
        Resolution::Variable {
            decl: DeclRef {
                scope,
                name: declared.clone(),
            },
            info,
        }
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
            Resolution::NotAVariable | Resolution::Ambiguous(_) | Resolution::Undeclared => {
                return None
            }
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
    pub(super) fn is_usable(&self, info: &SymbolInfo) -> bool {
        let is_declared_global =
            info.scope == ScopeKind::Global && info.variable_type == Some(VariableType::Global);
        !is_declared_global || info.compiler_provided || self.bare_globals
    }
}
