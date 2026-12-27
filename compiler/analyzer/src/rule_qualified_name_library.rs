//! Semantic rule that a library prefix on a type name or a function call
//! names the library that declares the type or function.
//!
//! TwinCAT lets a type name or a function call carry the library it comes
//! from (`BROTLib.E_Blink`, `Tc2_Math.LTRUNC(x)`) and rejects a prefix that
//! names any other library, or none: it looks the name up in the library the
//! prefix names. A library here is a compatibility library the build
//! activated or a project loaded alongside (see `LibraryFiles`); the
//! declaration says which file it is in, and so which library. Names compare
//! ignoring case, as TwinCAT compares them.
//!
//! A prefix may not name the library the file writing it belongs to, even
//! though that library declares the name: TwinCAT rejects a project's own
//! name as a prefix (`Good.FB_Local` inside the project `Good`), so inside a
//! library its own names are written without one (`REQ-CL-analyzer-009`,
//! `REQ-CL-analyzer-012`).
//!
//! An activated library definition declares its entries without a source,
//! so its name is the library of each of them: with `Tc2_Standard`
//! activated, `Tc2_Standard.TON` names its `TON` (REQ-BSD-analyzer-017).
//!
//! A name that no library declares has no prefix to name: a type or
//! function the base set provides (`CTU_DINT`, so `Tc2_Standard.CTU_DINT` is
//! reported), and one declared in a source that belongs to no library. A
//! name that is not declared at all is reported by the rules that resolve
//! names.
//!
//! Whether a prefix may be written at all is
//! `rule_qualified_name_allowed`'s to report.
//!
//! ## Passes (with `brot.st` in the project `BROTLib`)
//!
//! ```ignore
//! (* brot.st *)
//! TYPE E_Blink : (off, slow); END_TYPE
//!
//! (* main.st *)
//! FUNCTION Blinks : DINT
//! Blinks := 2;
//! END_FUNCTION
//!
//! (* main.st *)
//! PROGRAM main
//! VAR
//!     mode : BROTLib.E_Blink := brotlib.E_Blink.slow;
//!     n : DINT;
//! END_VAR
//!     n := BROTLib.Blinks();
//! END_PROGRAM
//! ```
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main
//! VAR
//!     mode : Nonsense.E_Blink;   (* no library named Nonsense *)
//!     t : Tc2_Standard.CTU_DINT; (* CTU_DINT is in no library *)
//!     n : DINT;
//! END_VAR
//!     n := Tc2_Math.Blinks();    (* Blinks is in BROTLib *)
//! END_PROGRAM
//!
//! (* another file of the project BROTLib *)
//! PROGRAM blink
//! VAR
//!     mode : BROTLib.E_Blink;    (* BROTLib is this file's own library *)
//! END_VAR
//! END_PROGRAM
//! ```
use std::collections::HashMap;
use std::convert::Infallible;

use ironplc_dsl::{
    common::{Library, LibraryElementKind, TypeName},
    core::{FileId, Id},
    diagnostic::{Diagnostic, Label},
    textual::Function,
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

use crate::{
    library_definition::LibraryDefinition,
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
};

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    let (types_declared_in, functions_declared_in) = declaration_files(lib);
    let (types_defined_by, functions_defined_by) = definition_entries(context);
    run_rule(
        RuleQualifiedNameLibrary {
            context,
            types_declared_in,
            functions_declared_in,
            types_defined_by,
            functions_defined_by,
            diagnostics: Vec::new(),
        },
        lib,
    )
}

/// The library definition that declares each function block, and each
/// function, an activated definition declares.
fn definition_entries(context: &SemanticContext) -> (HashMap<Id, Id>, HashMap<Id, Id>) {
    let mut types = HashMap::new();
    let mut functions = HashMap::new();
    for name in context.library_files().definitions() {
        let Some(Ok(definition)) = LibraryDefinition::bundled(name) else {
            continue;
        };
        let library = Id::from(definition.name.as_str());
        for entry in &definition.function_blocks {
            types.insert(Id::from(entry.name.as_str()), library.clone());
        }
        for entry in &definition.functions {
            functions.insert(Id::from(entry.name.as_str()), library.clone());
        }
    }
    (types, functions)
}

/// The file that declares each type, and each function, a source declares.
fn declaration_files(lib: &Library) -> (HashMap<Id, FileId>, HashMap<Id, FileId>) {
    let mut types = HashMap::new();
    let mut functions = HashMap::new();
    for element in &lib.elements {
        let (files, name) = match element {
            LibraryElementKind::DataTypeDeclaration(decl) => (&mut types, &decl.type_name().id),
            LibraryElementKind::FunctionBlockDeclaration(decl) => (&mut types, &decl.name.id),
            LibraryElementKind::InterfaceDeclaration(decl) => (&mut types, &decl.name),
            LibraryElementKind::FunctionDeclaration(decl) => (&mut functions, &decl.name),
            _ => continue,
        };
        files
            .entry(name.clone())
            .or_insert_with(|| name.span.file_id.clone());
    }
    (types, functions)
}

/// The kind of name a library prefix is written before.
enum NameKind {
    Type,
    Function,
}

impl NameKind {
    /// The name's kind, as the diagnostic's labels and context say it.
    fn noun(&self) -> &'static str {
        match self {
            NameKind::Type => "type",
            NameKind::Function => "function",
        }
    }

    /// The prefix names a library other than the one that declares the name.
    fn mismatch(&self) -> Problem {
        match self {
            NameKind::Type => Problem::QualifiedTypeNameLibraryMismatch,
            NameKind::Function => Problem::QualifiedFunctionNameLibraryMismatch,
        }
    }

    /// The prefix names the library the name is written in.
    fn own_library(&self) -> Problem {
        match self {
            NameKind::Type => Problem::QualifiedTypeNameOwnLibrary,
            NameKind::Function => Problem::QualifiedFunctionNameOwnLibrary,
        }
    }
}

struct RuleQualifiedNameLibrary<'a> {
    context: &'a SemanticContext,
    types_declared_in: HashMap<Id, FileId>,
    functions_declared_in: HashMap<Id, FileId>,
    types_defined_by: HashMap<Id, Id>,
    functions_defined_by: HashMap<Id, Id>,
    diagnostics: Vec<Diagnostic>,
}

impl RuleQualifiedNameLibrary<'_> {
    /// Whether `prefix` names the library of the file it is written in.
    fn names_own_library(&self, prefix: &Id) -> bool {
        self.context
            .library_files()
            .library_of(&prefix.span.file_id)
            == Some(prefix)
    }

    /// Reports `prefix`, written before `name`, unless it names the library
    /// that declares `name` and is not the file's own library. `declared_in`
    /// is the file of the source that declares `name`, if a source does;
    /// `declared` is whether a source or IronPLC declares it.
    fn check_prefix(
        &mut self,
        prefix: &Id,
        name: &Id,
        declared_in: Option<&FileId>,
        declared: bool,
        kind: NameKind,
    ) {
        if !declared {
            return;
        }
        let defined_by = match kind {
            NameKind::Type => &self.types_defined_by,
            NameKind::Function => &self.functions_defined_by,
        };
        let library = declared_in
            .and_then(|file| self.context.library_files().library_of(file))
            .or_else(|| defined_by.get(name))
            .cloned();
        let library = library.as_ref();
        if library != Some(prefix) {
            let label = match library {
                Some(_) => format!("Not the library that declares the {}", kind.noun()),
                None => format!("No library declares the {}", kind.noun()),
            };
            let mut diagnostic =
                Diagnostic::problem(kind.mismatch(), Label::span(prefix.span.clone(), label))
                    .with_context_id("prefix", prefix)
                    .with_context_id(kind.noun(), name);
            if let Some(library) = library {
                diagnostic = diagnostic.with_context_id("library", library);
            }
            self.diagnostics.push(diagnostic);
        } else if self.names_own_library(prefix) {
            self.diagnostics.push(
                Diagnostic::problem(
                    kind.own_library(),
                    Label::span(prefix.span.clone(), "The library this file belongs to"),
                )
                .with_context_id("prefix", prefix)
                .with_context_id(kind.noun(), name),
            );
        }
    }
}

impl DiagnosticVisitor for RuleQualifiedNameLibrary<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleQualifiedNameLibrary<'_> {
    type Value = ();

    fn visit_type_name(&mut self, node: &TypeName) -> Result<Self::Value, Infallible> {
        if let Some(prefix) = node.prefix.last() {
            let declared_in = self.types_declared_in.get(&node.id).cloned();
            let declared = declared_in.is_some() || self.context.types().id_of(node).is_some();
            self.check_prefix(
                prefix,
                &node.id,
                declared_in.as_ref(),
                declared,
                NameKind::Type,
            );
        }
        node.recurse_visit(self)
    }

    fn visit_function(&mut self, node: &Function) -> Result<Self::Value, Infallible> {
        if let Some(prefix) = &node.qualifier {
            let declared_in = self.functions_declared_in.get(&node.name).cloned();
            let declared = declared_in.is_some() || self.context.functions().contains(&node.name);
            self.check_prefix(
                prefix,
                &node.name,
                declared_in.as_ref(),
                declared,
                NameKind::Function,
            );
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests;
