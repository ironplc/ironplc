//! Semantic rule that checks the library prefix on a type name
//! (`BROTLib.E_Blink`) names the library that declares the type.
//!
//! Library declarations merge flat (`specs/design/compatibility-libraries.md`),
//! so lookup ignores the prefix and `BROTLib.E_Blink` resolves like
//! `E_Blink`. TwinCAT rejects a prefix that names no library it knows, one
//! that names a library other than the type's (`Tc2_Standard.T_AmsNetId`,
//! where the type is in Tc2_System), and a project's own name
//! (`Good.FB_Local` inside project `Good`). IronPLC accepts nothing no real
//! target does (ADR-0036), so this rule tells them apart using the record of
//! which library each source file belongs to (`SemanticContext::library_files`):
//!
//! * the type must be declared in a file recorded under the prefix's library,
//!   names compared ignoring case (`REQ-CL-analyzer-008`);
//! * the prefix must not name the library the file writing it belongs to
//!   (`REQ-CL-analyzer-009`).
//!
//! A type the compiler provides (`TON`) is declared in no library file, so a
//! prefix on it is rejected (`REQ-CL-analyzer-010`). A type that is declared
//! nowhere is left to the rule that reports an undeclared type (P2008).
//!
//! ## Fails
//!
//! ```ignore
//! PROGRAM main
//! VAR
//!     timer : Tc2_Standard.TON;
//! END_VAR
//! END_PROGRAM
//! ```
use std::collections::HashMap;
use std::convert::Infallible;

use ironplc_dsl::{
    common::{Library, LibraryElementKind, TypeName},
    core::{FileId, Id},
    diagnostic::{Diagnostic, Label},
    visitor::Visitor,
};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

use crate::{
    library_files::LibraryFiles,
    result::SemanticResult,
    rule_support::{run_rule, DiagnosticVisitor},
    semantic_context::SemanticContext,
};

pub fn apply(
    lib: &Library,
    context: &SemanticContext,
    _options: &CompilerOptions,
) -> SemanticResult {
    run_rule(
        RuleTypeNamePrefixNamesLibrary {
            declared_in: declaring_files(lib),
            context,
            diagnostics: Vec::new(),
        },
        lib,
    )
}

/// The file each type the library declares is declared in. A name declared
/// twice keeps its first file; the duplicate is another rule's problem.
fn declaring_files(lib: &Library) -> HashMap<Id, FileId> {
    let mut declared_in = HashMap::new();
    for element in &lib.elements {
        let name = match element {
            LibraryElementKind::DataTypeDeclaration(decl) => &decl.type_name().id,
            LibraryElementKind::FunctionBlockDeclaration(decl) => &decl.name.id,
            LibraryElementKind::InterfaceDeclaration(decl) => &decl.name,
            _ => continue,
        };
        declared_in
            .entry(name.clone())
            .or_insert_with(|| name.span.file_id.clone());
    }
    declared_in
}

struct RuleTypeNamePrefixNamesLibrary<'a> {
    declared_in: HashMap<Id, FileId>,
    context: &'a SemanticContext,
    diagnostics: Vec<Diagnostic>,
}

impl RuleTypeNamePrefixNamesLibrary<'_> {
    fn library_files(&self) -> &LibraryFiles {
        self.context.library_files()
    }

    /// The library that declares `name`, as recorded, or `None` for a type
    /// the compiler provides or one declared in a file of no library. The
    /// outer `None` is a type declared nowhere.
    fn declaring_library(&self, name: &TypeName) -> Option<Option<&Id>> {
        match self.declared_in.get(&name.id) {
            Some(file) => Some(self.library_files().library_of(file)),
            None if self.context.types().get(name).is_some() => Some(None),
            None => None,
        }
    }

    fn check(&mut self, name: &TypeName, prefix: &Id) {
        let Some(declaring) = self.declaring_library(name) else {
            return;
        };

        if declaring != Some(prefix) {
            let declared_by = declaring
                .map(|library| format!("library `{library}`"))
                .unwrap_or_else(|| String::from("no library"));
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::TypeNamePrefixNotDeclaringLibrary,
                    Label::span(prefix.span.clone(), "Library prefix"),
                )
                .with_context("prefix", &prefix.to_string())
                .with_context("type", &name.id.to_string())
                .with_context("declared by", &declared_by),
            );
            return;
        }

        if self.library_files().library_of(&prefix.span.file_id) == Some(prefix) {
            self.diagnostics.push(
                Diagnostic::problem(
                    Problem::TypeNamePrefixNamesOwnLibrary,
                    Label::span(prefix.span.clone(), "Library prefix"),
                )
                .with_context("prefix", &prefix.to_string())
                .with_context("type", &name.id.to_string()),
            );
        }
    }
}

impl DiagnosticVisitor for RuleTypeNamePrefixNamesLibrary<'_> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl Visitor<Infallible> for RuleTypeNamePrefixNamesLibrary<'_> {
    type Value = ();

    fn visit_type_name(&mut self, node: &TypeName) -> Result<Self::Value, Infallible> {
        if let Some(prefix) = &node.qualifier {
            self.check(node, prefix);
        }
        node.recurse_visit(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::{codes, rule_codes_with_library_files, LibraryFile};
    use spec_test_macro::spec_test;

    fn options() -> CompilerOptions {
        CompilerOptions {
            allow_qualified_type_names: true,
            allow_dotted_enum_value: true,
            allow_fb_inheritance: true,
            allow_ref_to: true,
            ..CompilerOptions::default()
        }
    }

    fn rule_codes(files: &[LibraryFile]) -> Vec<String> {
        rule_codes_with_library_files(apply, files, &options())
    }

    const BROTLIB: LibraryFile = (
        "BROTLib/types.st",
        Some("BROTLib"),
        "
TYPE E_Blink : (off, slow, fast); END_TYPE
FUNCTION_BLOCK FB_EventLog
END_FUNCTION_BLOCK
INTERFACE I_Comm
END_INTERFACE",
    );

    /// Each place a type is referenced, written with `{prefix}` before the
    /// type, so a transform that dropped the prefix in one of them shows up
    /// as a wrong prefix the rule did not report.
    const POSITIONS: &[&str] = &[
        "PROGRAM main VAR x : {prefix}.E_Blink; END_VAR END_PROGRAM",
        "PROGRAM main VAR x : E_Blink := {prefix}.E_Blink.slow; END_VAR END_PROGRAM",
        "PROGRAM main VAR x : E_Blink; END_VAR CASE x OF {prefix}.E_Blink.slow: ; END_CASE; END_PROGRAM",
        "PROGRAM main VAR x : ARRAY[1..2] OF {prefix}.E_Blink; END_VAR END_PROGRAM",
        "PROGRAM main VAR x : REF_TO {prefix}.E_Blink; END_VAR END_PROGRAM",
        "TYPE S : STRUCT b : {prefix}.E_Blink; END_STRUCT; END_TYPE",
        "TYPE E_Alias : {prefix}.E_Blink; END_TYPE",
        "FUNCTION F : {prefix}.E_Blink F := off; END_FUNCTION",
        "PROGRAM main VAR log : {prefix}.FB_EventLog; END_VAR END_PROGRAM",
        "VAR_GLOBAL log : {prefix}.FB_EventLog; END_VAR",
        "FUNCTION_BLOCK FB_Log EXTENDS {prefix}.FB_EventLog END_FUNCTION_BLOCK",
        "FUNCTION_BLOCK FB_Comm IMPLEMENTS {prefix}.I_Comm END_FUNCTION_BLOCK",
        "INTERFACE I_More EXTENDS {prefix}.I_Comm END_INTERFACE",
    ];

    fn app(source: &str) -> LibraryFile<'_> {
        ("App/main.st", Some("App"), source)
    }

    #[spec_test(REQ_CL_analyzer_008)]
    fn apply_when_prefix_names_declaring_library_then_ok_in_each_position() {
        for position in POSITIONS {
            let source = position.replace("{prefix}", "BROTLib");
            assert_eq!(rule_codes(&[BROTLIB, app(&source)]), codes(&[]), "{source}");
        }
    }

    #[test]
    fn apply_when_prefix_names_no_library_then_error_in_each_position() {
        for position in POSITIONS {
            let source = position.replace("{prefix}", "Nonsense");
            assert_eq!(
                rule_codes(&[BROTLIB, app(&source)]),
                codes(&[Problem::TypeNamePrefixNotDeclaringLibrary]),
                "{source}"
            );
        }
    }

    #[test]
    fn apply_when_prefix_differs_only_in_case_then_ok() {
        let source = app("PROGRAM main VAR x : brotlib.E_Blink; END_VAR END_PROGRAM");
        assert_eq!(rule_codes(&[BROTLIB, source]), codes(&[]));
    }

    #[test]
    fn apply_when_prefix_names_another_loaded_library_then_error() {
        let other = (
            "Other/a.st",
            Some("OtherLib"),
            "TYPE E_Other : (a, b); END_TYPE",
        );
        let source = app("PROGRAM main VAR x : OtherLib.E_Blink; END_VAR END_PROGRAM");
        assert_eq!(
            rule_codes(&[BROTLIB, other, source]),
            codes(&[Problem::TypeNamePrefixNotDeclaringLibrary])
        );
    }

    #[spec_test(REQ_CL_analyzer_010)]
    fn apply_when_prefix_on_compiler_provided_type_then_error() {
        let source = app("PROGRAM main VAR t : Tc2_Standard.TON; END_VAR END_PROGRAM");
        assert_eq!(
            rule_codes(&[source]),
            codes(&[Problem::TypeNamePrefixNotDeclaringLibrary])
        );
    }

    #[spec_test(REQ_CL_analyzer_009)]
    fn apply_when_prefix_names_writing_files_own_library_then_error() {
        let source = app("TYPE E_Local : (a, b); END_TYPE
PROGRAM main VAR x : App.E_Local; END_VAR END_PROGRAM");
        assert_eq!(
            rule_codes(&[source]),
            codes(&[Problem::TypeNamePrefixNamesOwnLibrary])
        );
    }

    #[test]
    fn apply_when_library_file_prefixes_its_own_type_then_error() {
        let user = (
            "BROTLib/user.st",
            Some("BROTLib"),
            "PROGRAM main VAR x : BROTLib.E_Blink; END_VAR END_PROGRAM",
        );
        assert_eq!(
            rule_codes(&[BROTLIB, user]),
            codes(&[Problem::TypeNamePrefixNamesOwnLibrary])
        );
    }

    #[test]
    fn apply_when_file_belongs_to_no_library_then_prefix_to_declaring_library_ok() {
        let loose = (
            "main.st",
            None,
            "PROGRAM main VAR x : BROTLib.E_Blink; END_VAR END_PROGRAM",
        );
        assert_eq!(rule_codes(&[BROTLIB, loose]), codes(&[]));
    }

    #[test]
    fn apply_when_type_declared_in_file_of_no_library_then_error() {
        let loose_types = ("types.st", None, "TYPE E_Loose : (a, b); END_TYPE");
        let source = app("PROGRAM main VAR x : BROTLib.E_Loose; END_VAR END_PROGRAM");
        assert_eq!(
            rule_codes(&[loose_types, source]),
            codes(&[Problem::TypeNamePrefixNotDeclaringLibrary])
        );
    }

    #[test]
    fn apply_when_prefixed_type_declared_nowhere_then_left_to_undeclared_type_rule() {
        let source = app("PROGRAM main VAR x : BROTLib.NoSuchType; END_VAR END_PROGRAM");
        assert_eq!(rule_codes(&[BROTLIB, source]), codes(&[]));
    }

    #[test]
    fn apply_when_type_name_has_no_prefix_then_never_flagged() {
        let source = app("PROGRAM main VAR x : E_Blink; t : TON; END_VAR END_PROGRAM");
        assert_eq!(rule_codes(&[BROTLIB, source]), codes(&[]));
    }
}
