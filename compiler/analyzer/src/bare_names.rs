//! What a bare name means when a named global variable list declares it.
//!
//! TwinCAT lets code use a variable of a global variable list (a `.TcGVL`)
//! by its name alone, unless the list is `{attribute 'qualified_only'}`.
//! Three stages look such a name up: the pass that resolves a constant in a
//! string length or a bound, the pass that folds an initializer, and
//! [`SymbolEnvironment::resolve_variable`] for everything after them. The
//! first two run before the symbol environment exists. So that the three
//! give one answer, this table is built once, before any of them, and is
//! the only place that decides which list's variable a bare name is.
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
//! This table decides the third step and says when an earlier one hides it.
//! Every other name is left to the lookup the caller already does.
//!
//! [`SymbolEnvironment::resolve_variable`]:
//!     crate::symbol_environment::SymbolEnvironment::resolve_variable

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
pub(crate) enum BareName<'a> {
    /// No list's variable: no list that a bare name reaches declares the
    /// name, or something nearer to the reference does. The caller's own
    /// lookup says what the name is.
    NotInList,
    /// The variable that the list of this name declares.
    InList(&'a Id),
    /// More than one global variable, with nothing to choose between them.
    Ambiguous(AmbiguousName<'a>),
}

/// The global variables that a bare name could equally mean.
#[derive(Clone, Debug, PartialEq)]
pub struct AmbiguousName<'a> {
    declarations: Vec<&'a GlobalDeclaration>,
}

impl AmbiguousName<'_> {
    /// The diagnostic for `name`, a use of the ambiguous name.
    pub(crate) fn diagnostic(&self, name: &Id) -> Diagnostic {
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
        let qualified = self
            .declarations
            .iter()
            .find_map(|declaration| declaration.list.as_ref());
        match qualified {
            Some(list) => diagnostic.with_help(format!(
                "Write the name of the list before the variable, such as {list}.{name}."
            )),
            None => diagnostic,
        }
    }
}

/// A global variable that a bare name can reach.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GlobalDeclaration {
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

/// The global variables that a bare name can reach, when a global variable
/// list declares one of them, and the declarations that hide them.
///
/// Empty for a library without such a list, so every lookup in one is the
/// caller's own.
#[derive(Debug, Default)]
pub(crate) struct BareNames {
    /// By name, for each name that a list without `qualified_only` declares:
    /// every global variable of that name that a bare name reaches.
    globals: IndexMap<Id, Vec<GlobalDeclaration>>,
    /// By scope, which of the names in `globals` the scope declares.
    declared: HashMap<ScopeKind, HashSet<Id>>,
    /// The function block that each function block `EXTENDS`.
    bases: HashMap<Id, Id>,
    /// The library each file belongs to, which says where a reference is.
    library_files: LibraryFiles,
    conflict: LibraryGlobalConflict,
}

impl BareNames {
    /// The names of `library`, whose files belong to the libraries that
    /// `library_files` records. `conflict` decides between a declaration of
    /// the project and one of a library it references.
    pub(crate) fn of_library(
        library: &Library,
        library_files: &LibraryFiles,
        conflict: LibraryGlobalConflict,
    ) -> Self {
        let globals = global_declarations(library, library_files);
        if globals.is_empty() {
            return Self::default();
        }
        let mut scopes = ScopeCollector {
            names: BareNames {
                globals,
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

    /// What `name`, written in the scope `from`, means.
    ///
    /// The span of `name` says which library the reference is in.
    pub(crate) fn resolve(&self, name: &Id, from: &ScopeKind) -> BareName<'_> {
        let Some(declarations) = self.globals.get(name) else {
            return BareName::NotInList;
        };
        if let ScopeKind::Named(path) = from {
            if self.is_hidden(name, path) {
                return BareName::NotInList;
            }
            // A list is the nearest scope of a reference written in it.
            let own = declarations
                .iter()
                .filter_map(|declaration| declaration.list.as_ref())
                .find(|list| path.segments() == std::slice::from_ref(*list));
            if let Some(list) = own {
                return BareName::InList(list);
            }
        }
        match self.reached(declarations, name).as_slice() {
            [GlobalDeclaration {
                list: Some(list), ..
            }] => BareName::InList(list),
            [_] => BareName::NotInList,
            declarations => BareName::Ambiguous(AmbiguousName {
                declarations: declarations.to_vec(),
            }),
        }
    }

    /// Whether `name`, written in the scope `from`, is a list's variable, or
    /// could be more than one. A list of that name is then hidden, as its
    /// name comes later in the order.
    pub(crate) fn is_list_variable(&self, name: &Id, from: &ScopeKind) -> bool {
        self.resolve(name, from) != BareName::NotInList
    }

    /// The names that mean a list's variable in the scope `from`.
    pub(crate) fn list_variables(&self, from: &ScopeKind) -> Vec<&Id> {
        self.globals
            .keys()
            .filter(|name| matches!(self.resolve(name, from), BareName::InList(_)))
            .collect()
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

    /// Whether a scope that comes before the global variables declares
    /// `name`: one the reference is in, or one of a function block that the
    /// outermost of them `EXTENDS`.
    fn is_hidden(&self, name: &Id, path: &ScopePath) -> bool {
        let segments = path.segments();
        let declares = |segments: &[Id]| {
            self.declared
                .get(&ScopeKind::Named(ScopePath::new(segments.to_vec())))
                .is_some_and(|names| names.contains(name))
        };
        if (1..=segments.len()).any(|depth| declares(&segments[..depth])) {
            return true;
        }
        // The analyzer reports a cycle of `EXTENDS`; a name seen twice ends
        // the walk.
        let mut seen = HashSet::from([&segments[0]]);
        let mut block = &segments[0];
        while let Some(base) = self.bases.get(block).filter(|base| seen.insert(base)) {
            if declares(std::slice::from_ref(base)) {
                return true;
            }
            block = base;
        }
        false
    }
}

/// The global variables of each name that a list without `qualified_only`
/// declares, in the order of `library`.
fn global_declarations(
    library: &Library,
    library_files: &LibraryFiles,
) -> IndexMap<Id, Vec<GlobalDeclaration>> {
    let mut globals: IndexMap<Id, Vec<GlobalDeclaration>> = IndexMap::new();
    let mut unlisted: Vec<&VarDecl> = Vec::new();
    let declaration = |name: &Id, list: Option<&Id>| GlobalDeclaration {
        name: name.clone(),
        list: list.cloned(),
        library: library_files.library_of(&name.span.file_id).cloned(),
    };
    // A name declared twice in one list, or twice outside every list, is
    // the symbol environment's to report (P4014).
    let add = |declarations: &mut Vec<GlobalDeclaration>, added: GlobalDeclaration| {
        let repeats = declarations
            .iter()
            .any(|known| known.list == added.list && known.library == added.library);
        if !repeats {
            declarations.push(added);
        }
    };

    for element in &library.elements {
        match element {
            LibraryElementKind::GlobalVariableList(list) if !list.qualified_only => {
                for name in names_of(&list.variables) {
                    let declarations = globals.entry(name.clone()).or_default();
                    add(declarations, declaration(name, Some(&list.name)));
                }
            }
            LibraryElementKind::GlobalVarDeclarations(variables) => unlisted.extend(variables),
            LibraryElementKind::ConfigurationDeclaration(configuration) => {
                unlisted.extend(&configuration.global_var);
                for resource in &configuration.resource_decl {
                    unlisted.extend(&resource.global_vars);
                }
            }
            _ => {}
        }
    }
    for name in names_of(unlisted) {
        if let Some(declarations) = globals.get_mut(name) {
            add(declarations, declaration(name, None));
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

/// Collects which of the names in a [`BareNames`] each scope declares.
struct ScopeCollector {
    names: BareNames,
    scope: ScopeTracker,
}

impl ScopeCollector {
    /// Records what the scope the traversal is in declares.
    fn declare<'a>(&mut self, names: impl IntoIterator<Item = &'a Id>) {
        let declared: HashSet<Id> = names
            .into_iter()
            .filter(|name| self.names.globals.contains_key(*name))
            .cloned()
            .collect();
        if !declared.is_empty() {
            self.names
                .declared
                .entry(self.scope.current())
                .or_default()
                .extend(declared);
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
        self.declare(names_of(variables));
        self.declare(methods.iter().map(|method| &method.name));
        self.declare(properties.iter().map(|property| &property.name));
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
                self.declare(names_of(&node.variables));
                self.declare(node.return_type.as_ref().map(|_| &node.name));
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
                self.declare(names_of(node.all_variables()));
                self.declare(node.return_type.as_ref().map(|_| &node.name));
            }
            ScopeNode::MethodPrototype(node) => self.declare(names_of(&node.variables)),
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
