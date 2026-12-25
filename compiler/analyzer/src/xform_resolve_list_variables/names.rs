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
//! the passes after this one.

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;

use indexmap::IndexMap;
use ironplc_dsl::common::*;
use ironplc_dsl::core::{Id, Located};
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_dsl::scope::ScopeNode;
use ironplc_dsl::visitor::Visitor;
use ironplc_parser::options::LibraryGlobalConflict;
use ironplc_problems::Problem;

use crate::library_files::LibraryFiles;
use crate::symbol_environment::{ScopeKind, ScopePath, ScopeTracker};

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
    declarations: Vec<&'a GlobalDeclaration>,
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
                declaration.name.span(),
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
struct GlobalDeclaration {
    /// The variable's name, as the declaration spells it.
    name: Id,
    /// The list that declares it, or `None` for a `VAR_GLOBAL` that no list
    /// holds.
    list: Option<Id>,
    /// The library that declares it, or `None` for a file of no library.
    library: Option<Id>,
}

impl GlobalDeclaration {
    /// What declares the variable, for a message.
    fn owner(&self) -> String {
        let owner = match &self.list {
            Some(list) => format!("the global variable list {list}"),
            None => "a VAR_GLOBAL".to_owned(),
        };
        match &self.library {
            Some(library) => format!("{owner} of {library}"),
            None => owner,
        }
    }
}

/// What declares a name in a scope that a reference is in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Declared {
    Variable,
    /// A method or a property.
    Member,
}

/// The names that decide whether a reference is to a variable of a named
/// global variable list: those of the lists, of the global variables that a
/// bare name reaches, and of what a scope declares and so hides them with.
///
/// Empty for a library without a list, where no name is a list's.
#[derive(Debug, Default)]
pub(crate) struct ListNames {
    lists: HashSet<Id>,
    /// By name, every global variable that a bare name reaches.
    globals: IndexMap<Id, Vec<GlobalDeclaration>>,
    /// What each scope declares.
    declared: HashMap<ScopeKind, HashMap<Id, Declared>>,
    /// The function block that each function block `EXTENDS`.
    bases: HashMap<Id, Id>,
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
        let lists: HashSet<Id> = library
            .elements
            .iter()
            .filter_map(|element| match element {
                LibraryElementKind::GlobalVariableList(list) => Some(list.name.clone()),
                _ => None,
            })
            .collect();
        if lists.is_empty() {
            return Self::default();
        }
        let mut scopes = ScopeCollector {
            names: ListNames {
                lists,
                globals: global_declarations(library, library_files),
                declared: HashMap::new(),
                bases: HashMap::new(),
                library_files: library_files.clone(),
                conflict,
            },
            scope: ScopeTracker::default(),
        };
        let Ok(()) = scopes.walk(library);
        scopes.names
    }

    /// Whether no name is a list's, as the library has no list.
    pub(super) fn is_empty(&self) -> bool {
        self.lists.is_empty()
    }

    /// What `name`, written alone in the scope `from`, means.
    ///
    /// The span of `name` says which library the reference is in.
    pub(super) fn resolve(&self, name: &Id, from: &ScopeKind) -> BareName<'_> {
        let Some(declarations) = self.globals.get(name) else {
            return BareName::NotInList;
        };
        if self.nearest(name, from).is_some() {
            return BareName::NotInList;
        }
        // A list is the nearest scope of a reference written in it.
        let own = declarations
            .iter()
            .filter_map(|declaration| declaration.list.as_ref())
            .find(|list| *from == ScopeKind::Named(ScopePath::from((*list).clone())));
        if let Some(list) = own {
            return BareName::InList(list);
        }
        let declarations = self.reached(declarations, name);
        let list = declarations
            .iter()
            .find_map(|declaration| declaration.list.as_ref());
        match list {
            None => BareName::NotInList,
            Some(list) if declarations.len() == 1 => BareName::InList(list),
            Some(list) => BareName::Ambiguous(AmbiguousName { list, declarations }),
        }
    }

    /// Whether `name`, written before a period in the scope `from`, is a
    /// list: a variable of that name, which may be a global one, hides it.
    pub(super) fn is_list(&self, name: &Id, from: &ScopeKind) -> bool {
        self.lists.contains(name) && !self.is_hidden_list(name, from)
    }

    /// Whether `name` is a list that a variable hides in the scope `from`.
    pub(super) fn is_hidden_list(&self, name: &Id, from: &ScopeKind) -> bool {
        self.lists.contains(name)
            && (self.globals.contains_key(name)
                || self.nearest(name, from) == Some(Declared::Variable))
    }

    /// The declarations that a reference to `name` reaches: all of them, or,
    /// when a declaration of the project the reference is in comes before
    /// one of a library, those of its own project alone if it has any.
    fn reached<'a>(
        &self,
        declarations: &'a [GlobalDeclaration],
        name: &Id,
    ) -> Vec<&'a GlobalDeclaration> {
        if self.conflict == LibraryGlobalConflict::ProjectFirst {
            let here = self.library_files.library_of(&name.span.file_id);
            let own: Vec<_> = declarations
                .iter()
                .filter(|declaration| declaration.library.as_ref() == here)
                .collect();
            if !own.is_empty() {
                return own;
            }
        }
        declarations.iter().collect()
    }

    /// What declares `name` in the scopes that come before the global
    /// variables: those the reference is in, innermost first, then those of
    /// the function blocks that the outermost of them `EXTENDS`.
    fn nearest(&self, name: &Id, from: &ScopeKind) -> Option<Declared> {
        let ScopeKind::Named(path) = from else {
            return None;
        };
        let segments = path.segments();
        let declared = |segments: &[Id]| {
            self.declared
                .get(&ScopeKind::Named(ScopePath::new(segments.to_vec())))?
                .get(name)
                .copied()
        };
        let enclosing = (1..=segments.len())
            .rev()
            .find_map(|depth| declared(&segments[..depth]));
        if enclosing.is_some() {
            return enclosing;
        }
        // The analyzer reports a cycle of `EXTENDS`; a name seen twice ends
        // the walk.
        let mut seen = HashSet::from([&segments[0]]);
        let mut block = &segments[0];
        while let Some(base) = self.bases.get(block).filter(|base| seen.insert(base)) {
            let inherited = declared(std::slice::from_ref(base));
            if inherited.is_some() {
                return inherited;
            }
            block = base;
        }
        None
    }
}

/// The global variables that a bare name reaches, by name, in the order of
/// `library`: those of each list without `qualified_only`, and those that no
/// list holds.
fn global_declarations(
    library: &Library,
    library_files: &LibraryFiles,
) -> IndexMap<Id, Vec<GlobalDeclaration>> {
    let mut globals: IndexMap<Id, Vec<GlobalDeclaration>> = IndexMap::new();
    let mut add = |variables: &[VarDecl], list: Option<&Id>| {
        for name in names_of(variables) {
            let added = GlobalDeclaration {
                name: name.clone(),
                list: list.cloned(),
                library: library_files.library_of(&name.span.file_id).cloned(),
            };
            let declarations = globals.entry(name.clone()).or_default();
            // A name declared twice in one list, or twice outside every
            // list, is the symbol environment's to report (P4014).
            let repeats = declarations
                .iter()
                .any(|known| known.list == added.list && known.library == added.library);
            if !repeats {
                declarations.push(added);
            }
        }
    };

    for element in &library.elements {
        match element {
            LibraryElementKind::GlobalVariableList(list) if !list.qualified_only => {
                add(&list.variables, Some(&list.name));
            }
            LibraryElementKind::GlobalVarDeclarations(variables) => add(variables, None),
            LibraryElementKind::ConfigurationDeclaration(configuration) => {
                add(&configuration.global_var, None);
                for resource in &configuration.resource_decl {
                    add(&resource.global_vars, None);
                }
            }
            _ => {}
        }
    }
    globals
}

/// The names that `variables` declare.
fn names_of<'a>(variables: impl IntoIterator<Item = &'a VarDecl>) -> impl Iterator<Item = &'a Id> {
    variables
        .into_iter()
        .filter_map(|variable| variable.identifier.symbolic_id())
}

/// Collects what each scope declares into a [`ListNames`].
struct ScopeCollector {
    names: ListNames,
    scope: ScopeTracker,
}

impl ScopeCollector {
    /// Records that the scope the traversal is in declares `names`.
    fn declare<'a>(&mut self, names: impl IntoIterator<Item = &'a Id>, declared: Declared) {
        let scope = self.names.declared.entry(self.scope.current()).or_default();
        for name in names {
            scope.entry(name.clone()).or_insert(declared);
        }
    }

    /// Records what a function block or a program declares: its variables,
    /// methods and properties.
    fn declare_unit(
        &mut self,
        variables: &[VarDecl],
        methods: &[MethodDeclaration],
        properties: &[PropertyDeclaration],
    ) {
        self.declare(names_of(variables), Declared::Variable);
        self.declare(methods.iter().map(|method| &method.name), Declared::Member);
        self.declare(
            properties.iter().map(|property| &property.name),
            Declared::Member,
        );
    }

    /// Records what a function or a method declares: `variables`, and its
    /// own name `result` when it returns a value.
    fn declare_callable<'a>(
        &mut self,
        variables: impl IntoIterator<Item = &'a VarDecl>,
        result: Option<&'a Id>,
    ) {
        self.declare(names_of(variables), Declared::Variable);
        self.declare(result, Declared::Variable);
    }
}

impl Visitor<Infallible> for ScopeCollector {
    type Value = ();

    /// The match is exhaustive so that a new kind of scope says here what it
    /// declares.
    fn enter_scope(&mut self, node: ScopeNode<'_>) -> Result<(), Infallible> {
        self.scope.enter(&node);
        match node {
            ScopeNode::Function(node) => {
                let result = node.return_type.as_ref().map(|_| &node.name);
                self.declare_callable(&node.variables, result);
            }
            ScopeNode::FunctionBlock(node) => {
                self.declare_unit(&node.variables, &node.methods, &node.properties);
                if let Some(base) = node.oop.as_ref().and_then(|oop| oop.base.as_ref()) {
                    self.names
                        .bases
                        .insert(node.name.id.clone(), base.id.clone());
                }
            }
            ScopeNode::Program(node) => {
                self.declare_unit(&node.variables, &node.methods, &node.properties);
            }
            ScopeNode::Method(node) => {
                let result = node.return_type.as_ref().map(|_| &node.name);
                self.declare_callable(node.all_variables(), result);
            }
            ScopeNode::MethodPrototype(node) => self.declare_callable(&node.variables, None),
            // An interface declares no variables of its own, and a list's
            // are the ones this table is about.
            ScopeNode::Interface(_) | ScopeNode::GlobalVariableList(_) => {}
        }
        Ok(())
    }

    fn exit_scope(&mut self) {
        self.scope.exit();
    }
}

#[cfg(test)]
mod tests;
