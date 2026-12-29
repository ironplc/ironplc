//! What a name means when it could be a named global variable list's.
//!
//! The order is the one CODESYS and TwinCAT document as their shading rules
//! (`specs/design/variable-binding.md`, section 6). The first declaration
//! found is the one the name means, and hiding another one is no error:
//!
//! 1. the variables of the scopes the reference is in, innermost first, and
//!    those of the function blocks the outermost one `EXTENDS`;
//! 2. the methods and properties of the enclosing function block or program;
//! 3. the variables of the lists that are not `qualified_only`, and the
//!    `VAR_GLOBAL`s that no list holds;
//! 4. the names of POUs, types and lists, and enumerated values (which the
//!    documentation does not place).
//!
//! [`ListNames`] decides which list's variable a name of the third step is,
//! and whether a name is a list, of the fourth. Every other name is left to
//! the passes after this one. The first step is the lookup of
//! [`SymbolEnvironment`], built here with the names alone because no type is
//! known yet.

use std::collections::{HashMap, HashSet};

use indexmap::IndexSet;
use ironplc_dsl::common::*;
use ironplc_dsl::core::{FileId, Id, Located, SourceSpan};
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_parser::options::LibraryGlobalConflict;
use ironplc_problems::Problem;

use crate::library_files::LibraryFiles;
use crate::symbol_environment::{Resolution, ScopeKind, ScopePath, SymbolEnvironment};
use crate::xform_resolve_symbol_and_function_environment::declared_names;

/// What a bare name means, as far as the global variable lists decide it.
#[derive(Debug, PartialEq)]
pub(super) enum BareName<'a> {
    /// No list's variable: no list that a bare name reaches declares the
    /// name, or something nearer to the reference does.
    NotInList,
    /// The variable that the list of this name declares.
    InList(&'a Id),
    /// More than one global variable, with nothing to choose between them.
    Ambiguous(AmbiguousName<'a>),
}

/// The global variables that a bare name could equally mean.
#[derive(Debug, PartialEq)]
pub(super) struct AmbiguousName<'a> {
    /// The first of the lists that declare the name.
    pub(super) list: &'a Id,
    declarations: Vec<GlobalDeclaration<'a>>,
}

impl AmbiguousName<'_> {
    /// The diagnostic for `name`, a use of the ambiguous name.
    pub(super) fn diagnostic(&self, name: &Id) -> Diagnostic {
        let mut owners: Vec<String> = self
            .declarations
            .iter()
            .map(|declaration| declaration.owner())
            .collect();
        let last = owners.pop().unwrap_or_default();
        let label = format!("Declared by {} and {last}", owners.join(", "));
        let mut diagnostic = Diagnostic::problem(
            Problem::GlobalVariableAmbiguous,
            Label::span(name.span(), label),
        )
        .with_context_id("variable", name);
        for declaration in &self.declarations {
            diagnostic = diagnostic.with_secondary(Label::span(
                declaration.span.clone(),
                format!("Declared by {}", declaration.owner()),
            ));
        }
        diagnostic.with_help(format!(
            "Write the name of the list before the variable, such as {}.{name}.",
            self.list
        ))
    }
}

/// A global variable that a bare name can reach.
#[derive(Debug, PartialEq)]
struct GlobalDeclaration<'a> {
    /// Where the variable is declared.
    span: &'a SourceSpan,
    /// The list that declares it, or `None` for a `VAR_GLOBAL` that no list
    /// holds.
    list: Option<&'a Id>,
    /// The library that declares it, or `None` for a file of no library.
    library: Option<&'a Id>,
}

impl GlobalDeclaration<'_> {
    /// What declares the variable, for a message.
    fn owner(&self) -> String {
        let owner = match self.list {
            Some(list) => format!("the global variable list {list}"),
            None => "a VAR_GLOBAL".to_owned(),
        };
        match self.library {
            Some(library) => format!("{owner} of {library}"),
            None => owner,
        }
    }
}

/// The names that decide whether a reference is to a variable of a named
/// global variable list.
#[derive(Default)]
pub(crate) struct ListNames {
    /// What each scope declares.
    names: SymbolEnvironment,
    /// By the name of a variable, the lists that declare it and are not
    /// `qualified_only`, in the order of the library.
    lists: HashMap<Id, IndexSet<Id>>,
    /// Each method, and each property, with the scope that declares it: the
    /// environment has no methods, and the properties of blocks alone.
    members: HashSet<(ScopeKind, Id)>,
    /// The library each file belongs to, which says where a reference is.
    library_files: LibraryFiles,
    conflict: LibraryGlobalConflict,
}

impl ListNames {
    /// The names of `library`, whose files belong to the libraries that
    /// `library_files` records. `conflict` decides between a declaration of
    /// the project and one of a library it references.
    pub(crate) fn of_library(
        library: &Library,
        library_files: &LibraryFiles,
        conflict: LibraryGlobalConflict,
    ) -> Self {
        let mut names = Self {
            names: declared_names(library),
            library_files: library_files.clone(),
            conflict,
            ..Self::default()
        };
        for element in &library.elements {
            match element {
                LibraryElementKind::GlobalVariableList(list) if !list.qualified_only => {
                    for variable in &list.variables {
                        if let Some(name) = variable.identifier.symbolic_id() {
                            let lists = names.lists.entry(name.clone()).or_default();
                            lists.insert(list.name.clone());
                        }
                    }
                }
                LibraryElementKind::FunctionBlockDeclaration(block) => {
                    names.add_members(&block.name.id, &block.methods, &block.properties);
                }
                LibraryElementKind::ProgramDeclaration(program) => {
                    names.add_members(&program.name, &program.methods, &program.properties);
                }
                _ => {}
            }
        }
        names
    }

    /// Records the methods and the properties that `unit` declares.
    fn add_members(
        &mut self,
        unit: &Id,
        methods: &[MethodDeclaration],
        properties: &[PropertyDeclaration],
    ) {
        let methods = methods.iter().map(|method| &method.name);
        let properties = properties.iter().map(|property| &property.name);
        let members = methods.chain(properties);
        self.members
            .extend(members.map(|name| (scope_of(unit), name.clone())));
    }

    /// Whether no name is a list's, as the library has no list.
    pub(super) fn is_empty(&self) -> bool {
        !self.names.has_variable_lists()
    }

    /// What `name`, written alone in the scope `from`, means.
    ///
    /// The span of `name` says which library the reference is in.
    pub(super) fn resolve(&self, name: &Id, from: &ScopeKind) -> BareName<'_> {
        let Some(lists) = self.lists.get(name) else {
            return BareName::NotInList;
        };
        let nearest = self.names.find(name, from);
        if let Some(nearest) = nearest.filter(|info| info.scope != ScopeKind::Global) {
            // A list is the nearest scope of a reference written in it.
            let own = lists.iter().find(|list| nearest.scope == scope_of(list));
            return own.map_or(BareName::NotInList, BareName::InList);
        }
        if self.is_member(name, from) {
            return BareName::NotInList;
        }
        let declarations = self.reached(name);
        match declarations.iter().find_map(|declaration| declaration.list) {
            None => BareName::NotInList,
            Some(list) if declarations.len() == 1 => BareName::InList(list),
            Some(list) => BareName::Ambiguous(AmbiguousName { list, declarations }),
        }
    }

    /// Whether `name`, written before a period in the scope `from`, is a
    /// list: a variable of that name, which may be a global one, hides it.
    pub(super) fn is_list(&self, name: &Id, from: &ScopeKind) -> bool {
        self.names.is_variable_list(name) && !self.is_hidden_list(name, from)
    }

    /// Whether nothing in the scope `from` declares `name`: no variable, list,
    /// POU, type, method or property. Written before a period, such a name
    /// may be a library prefix (`xform_resolve_library_prefixes`).
    pub(crate) fn is_undeclared(&self, name: &Id, from: &ScopeKind) -> bool {
        !self.names.is_variable_list(name)
            && !self.is_member(name, from)
            && matches!(
                self.names.resolve_variable(name, from),
                Resolution::Undeclared
            )
    }

    /// Whether code may write the global variable `name` by its name alone:
    /// a `VAR_GLOBAL` that no list holds, or a variable of a list that is not
    /// `qualified_only`.
    pub(crate) fn is_global_variable(&self, name: &Id) -> bool {
        !self.declarations(name).is_empty()
    }

    /// Whether `name` is a list that a variable hides in the scope `from`.
    pub(super) fn is_hidden_list(&self, name: &Id, from: &ScopeKind) -> bool {
        self.names.is_variable_list(name)
            && (self.lists.contains_key(name)
                || self.names.resolve_variable(name, from).declared().is_some())
    }

    /// Whether a method or a property of the unit that `from` is in, or of
    /// one it `EXTENDS`, is named `name`.
    fn is_member(&self, name: &Id, from: &ScopeKind) -> bool {
        let ScopeKind::Named(path) = from else {
            return false;
        };
        let unit = &path.segments()[0];
        std::iter::once(scope_of(unit))
            .chain(self.names.base_scopes(unit))
            .any(|scope| self.members.contains(&(scope, name.clone())))
    }

    /// The global variables that a reference to `name` reaches: all of that
    /// name, or, when a declaration of the project the reference is in comes
    /// before one of a library, those of its own project if it has any.
    fn reached(&self, name: &Id) -> Vec<GlobalDeclaration<'_>> {
        let mut declarations = self.declarations(name);
        let here = self.library_files.library_of(&name.span.file_id);
        if self.conflict == LibraryGlobalConflict::ProjectFirst
            && declarations
                .iter()
                .any(|declaration| declaration.library == here)
        {
            declarations.retain(|declaration| declaration.library == here);
        }
        declarations
    }

    /// The libraries that declare the global variable `name`, as code may
    /// write it by its name alone, one for each declaration: `None` for a
    /// declaration in a file of no library.
    pub(crate) fn declaring_libraries(&self, name: &Id) -> Vec<Option<&Id>> {
        self.declarations(name)
            .into_iter()
            .map(|declaration| declaration.library)
            .collect()
    }

    /// Every global variable named `name` that code may write by its name
    /// alone.
    fn declarations(&self, name: &Id) -> Vec<GlobalDeclaration<'_>> {
        let global = self.names.global_variable(name);
        let global = global.map(|(_, info)| (None, info));
        let in_lists = self.lists.get(name).into_iter().flatten();
        let in_lists = in_lists.filter_map(|list| {
            let info = self.names.resolve_list_variable(list, name).declared()?;
            Some((Some(list), info))
        });
        global
            .into_iter()
            .chain(in_lists)
            .map(|(list, info)| GlobalDeclaration {
                span: &info.span,
                list,
                library: self.library_files.library_of(&info.span.file_id),
            })
            .collect()
    }

    /// The library `file` belongs to, or `None` for a file of no library.
    pub(crate) fn library_of(&self, file: &FileId) -> Option<&Id> {
        self.library_files.library_of(file)
    }
}

/// The scope that the unit or the list `name` declares its variables in.
fn scope_of(name: &Id) -> ScopeKind {
    ScopeKind::Named(ScopePath::from(name.clone()))
}

#[cfg(test)]
mod tests;
