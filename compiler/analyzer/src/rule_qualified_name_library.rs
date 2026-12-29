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
//! A prefix on a type name may have more than one level
//! (`SysFile.SysTypes.RTS_IEC_HANDLE`, ADR-0093). The first level names a
//! library or project of the build. Each later level names a library that the
//! one before it references, by the namespace the reference gives it (`SysFile`
//! references SysTypes2 Interfaces as `SysTypes`), and a level that names none
//! is reported (`REQ-CL-analyzer-016`, `REQ-CL-analyzer-017`). The library of
//! the last level must declare the type, as a one-level prefix must, and a
//! first level that names the file's own library is reported
//! (`REQ-CL-analyzer-018`).
//!
//! The first level is read in the file that writes it. The project or
//! library the file belongs to references libraries, each by a namespace
//! (a `.plcproj` reference's `<Namespace>`), and the first level names the
//! library of that namespace: TcUnit references "Base Interfaces" as
//! `IBaseLibrary` and writes `IBaseLibrary.TypeClass`. A library referenced
//! by a namespace that differs from its name is not named by its name
//! (`REQ-CL-analyzer-019`, `REQ-CL-analyzer-020`). Any other first level
//! names the library or project of its own name.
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
//! (* SysFile references SysTypes2 Interfaces as SysTypes, not CmpErrors *)
//! PROGRAM files
//! VAR
//!     h : SysFile.CmpErrors.RTS_IEC_HANDLE;
//! END_VAR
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
    /// The library of the file `prefix` is written in, if it has one.
    fn own_library(&self, prefix: &Id) -> Option<&Id> {
        self.context
            .library_files()
            .library_of(&prefix.span.file_id)
    }

    /// Whether the first level `first` names the library of the file it is
    /// written in.
    fn names_own_library(&self, first: &Id) -> bool {
        self.first_level(first).ok().as_ref() == self.own_library(first)
    }

    /// The library the first level of a prefix names. The library or project
    /// of the file it is written in references libraries, each by a
    /// namespace, and the level names the one of that namespace. A level
    /// that is no such namespace names the library or project of its own
    /// name, unless the file's library references that one by another
    /// namespace: then only the namespace names it, and the error is that
    /// namespace (`REQ-CL-analyzer-019`, `REQ-CL-analyzer-020`).
    fn first_level(&self, first: &Id) -> Result<Id, Id> {
        let files = self.context.library_files();
        let Some(own) = self.own_library(first) else {
            return Ok(first.clone());
        };
        if let Some(referenced) = files.referenced(own, first) {
            return Ok(referenced.clone());
        }
        match files.namespace_of(own, first) {
            Some(namespace) => Err(namespace.clone()),
            None => Ok(first.clone()),
        }
    }

    /// The library that declares `name`: the library of `declared_in`, the
    /// file of the source that declares it, or else the library definition
    /// that declares it. `None` when no library does.
    fn declaring_library(
        &self,
        name: &Id,
        declared_in: Option<&FileId>,
        kind: &NameKind,
    ) -> Option<Id> {
        let defined_by = match kind {
            NameKind::Type => &self.types_defined_by,
            NameKind::Function => &self.functions_defined_by,
        };
        declared_in
            .and_then(|file| self.context.library_files().library_of(file))
            .or_else(|| defined_by.get(name))
            .cloned()
    }

    /// Reports `prefix`, the levels written before `name`, unless each level
    /// names a library and the last names the library that declares `name`,
    /// and the first is not the file's own library. `declared_in` is the file
    /// of the source that declares `name`, if a source does; `declared` is
    /// whether a source or IronPLC declares it.
    fn check_prefix(
        &mut self,
        prefix: &[Id],
        name: &Id,
        declared_in: Option<&FileId>,
        declared: bool,
        kind: NameKind,
    ) {
        let (Some(first), Some(last)) = (prefix.first(), prefix.last()) else {
            return;
        };
        if !declared {
            return;
        }
        let Some(named) = self.library_named(prefix, &kind) else {
            return;
        };
        let library = self.declaring_library(name, declared_in, &kind);
        let library = library.as_ref();
        if library != Some(&named) {
            let label = match library {
                Some(_) => format!("Not the library that declares the {}", kind.noun()),
                None => format!("No library declares the {}", kind.noun()),
            };
            let mut diagnostic =
                Diagnostic::problem(kind.mismatch(), Label::span(last.span.clone(), label))
                    .with_context_id("prefix", last)
                    .with_context_id(kind.noun(), name);
            if let Some(library) = library {
                diagnostic = diagnostic.with_context_id("library", library);
            }
            self.diagnostics.push(diagnostic);
        } else if self.names_own_library(first) {
            self.diagnostics.push(
                Diagnostic::problem(
                    kind.own_library(),
                    Label::span(first.span.clone(), "The library this file belongs to"),
                )
                .with_context_id("prefix", first)
                .with_context_id(kind.noun(), name),
            );
        }
    }

    /// The library the last level of `prefix` names. The first level names a
    /// library as [`Self::first_level`] says, and in a longer prefix that
    /// must be a library of the build. Each later level names the namespace
    /// of a reference of the library before it. A level that names no
    /// library is reported, and gives `None`. `kind` is the kind of name the
    /// prefix is written before.
    fn library_named(&mut self, prefix: &[Id], kind: &NameKind) -> Option<Id> {
        let (first, rest) = prefix.split_first()?;
        let named = match self.first_level(first) {
            Ok(named) => named,
            Err(namespace) => {
                let problem = match rest.is_empty() {
                    true => kind.mismatch(),
                    false => Problem::QualifiedTypeNameLevelNotLibrary,
                };
                self.diagnostics.push(
                    Diagnostic::problem(
                        problem,
                        Label::span(
                            first.span.clone(),
                            "This project references the library by another namespace",
                        ),
                    )
                    .with_context_id("prefix", first)
                    .with_context_id("namespace", &namespace),
                );
                return None;
            }
        };
        if rest.is_empty() {
            return Some(named);
        }
        let files = self.context.library_files();
        if !files.is_library(&named) {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::QualifiedTypeNameLevelNotLibrary,
                    Label::span(first.span.clone(), "No library or project of this name"),
                )
                .with_context_id("prefix", first),
            );
            return None;
        }
        let mut library = named;
        for level in rest {
            let Some(referenced) = files.referenced(&library, level) else {
                self.diagnostics.push(
                    Diagnostic::problem(
                        Problem::QualifiedTypeNameLevelNotLibrary,
                        Label::span(
                            level.span.clone(),
                            "Not a namespace of a library the level before references",
                        ),
                    )
                    .with_context_id("prefix", level)
                    .with_context_id("library", &library),
                );
                return None;
            };
            library = referenced.clone();
        }
        Some(library)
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
        if !node.prefix.is_empty() {
            let declared_in = self.types_declared_in.get(&node.id).cloned();
            let declared = declared_in.is_some() || self.context.types().id_of(node).is_some();
            self.check_prefix(
                &node.prefix,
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
                std::slice::from_ref(prefix),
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
