//! The library each source file of an analysis belongs to.
//!
//! A library here is either a compatibility library the build activated
//! (`Tc2_System`, see `specs/design/compatibility-libraries.md`) or a project
//! loaded alongside the one being compiled, which satisfies another project's
//! reference to it by its name (`REQ-CL-sources-009`). Every declaration's
//! span names the file it was written in, so this record says which library
//! a declaration came from. A file that belongs to no library, such as a
//! source given on its own, is not recorded.
//!
//! A library may also be a library definition (`Tc2_Standard`, see
//! `specs/design/base-sets-and-library-definitions.md`), which has no source
//! files: the record names the definitions the build activated, and the
//! analyzer declares their entries.
//!
//! The record also says which libraries each library references, each by the
//! namespace a library prefix writes for it, so that a prefix of more than
//! one level can be checked (ADR-0093), and so that a prefix written in a
//! file of the library names what it references by that namespace
//! (`REQ-CL-analyzer-019`).
//!
//! Names compare as identifiers do, ignoring case.

use std::collections::HashMap;

use ironplc_dsl::core::{FileId, Id};

/// Which library each recorded source file belongs to.
#[derive(Clone, Debug, Default)]
pub struct LibraryFiles {
    libraries: HashMap<FileId, Id>,
    definitions: Vec<String>,
    /// The libraries each library references, by the library's name: each
    /// reference's namespace, then the referenced library's name.
    references: HashMap<Id, Vec<(Id, Id)>>,
}

impl LibraryFiles {
    /// A record of no files.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that `file` belongs to the library named `library`. A file
    /// recorded again keeps the library it was recorded with first.
    pub fn insert(&mut self, file: FileId, library: &str) {
        self.libraries
            .entry(file)
            .or_insert_with(|| Id::from(library));
    }

    /// The name of the library `file` belongs to, or `None` for a file that
    /// belongs to none.
    pub fn library_of(&self, file: &FileId) -> Option<&Id> {
        self.libraries.get(file)
    }

    /// Records that the build activated the library definition named
    /// `definition`, as a reference names it. A definition recorded again is
    /// recorded once.
    pub fn activate_definition(&mut self, definition: &str) {
        if !self.definitions.iter().any(|name| name == definition) {
            self.definitions.push(definition.to_string());
        }
    }

    /// The names of the activated library definitions, in the order they
    /// were activated.
    pub fn definitions(&self) -> &[String] {
        &self.definitions
    }

    /// Records that the library named `library` references the library named
    /// `referenced`, which a library prefix writes as `namespace`, or as
    /// `referenced` when the reference has no namespace (ADR-0093).
    pub fn insert_reference(&mut self, library: &str, referenced: &str, namespace: Option<&str>) {
        self.references.entry(Id::from(library)).or_default().push((
            Id::from(namespace.unwrap_or(referenced)),
            Id::from(referenced),
        ));
    }

    /// The library that `library` references by the namespace `namespace`,
    /// or `None` when it references none by that namespace. A library
    /// referenced twice by one namespace is the first reference's.
    pub fn referenced(&self, library: &Id, namespace: &Id) -> Option<&Id> {
        self.references
            .get(library)?
            .iter()
            .find(|(written, _)| written == namespace)
            .map(|(_, referenced)| referenced)
    }

    /// The namespace by which `library` references the library named
    /// `referenced`, or `None` when it does not reference it. A library
    /// prefix written in a file of `library` names the referenced library by
    /// this namespace, and not by its name when the two differ.
    pub fn namespace_of(&self, library: &Id, referenced: &Id) -> Option<&Id> {
        self.references
            .get(library)?
            .iter()
            .find(|(_, name)| name == referenced)
            .map(|(namespace, _)| namespace)
    }

    /// Whether `name` names a library of the build: one a recorded file
    /// belongs to, or an activated library definition.
    pub fn is_library(&self, name: &Id) -> bool {
        self.libraries.values().any(|library| library == name)
            || self
                .definitions
                .iter()
                .any(|definition| Id::from(definition.as_str()) == *name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::analyze_with_library_files;
    use ironplc_parser::{options::CompilerOptions, parse_program};

    #[test]
    fn analyze_with_library_files_when_files_recorded_then_context_keeps_them() {
        let library_file = FileId::from_string("libs/Tc2_System.st");
        let library = parse_program(
            "FUNCTION LIB_ONE : INT LIB_ONE := 1; END_FUNCTION",
            &library_file,
            &CompilerOptions::default(),
        )
        .unwrap();
        let user = parse_program(
            "PROGRAM main VAR x : INT; END_VAR x := LIB_ONE(); END_PROGRAM",
            &FileId::from_string("main.st"),
            &CompilerOptions::default(),
        )
        .unwrap();
        let mut files = LibraryFiles::new();
        files.insert(library_file.clone(), "Tc2_System");

        let (_, context) =
            analyze_with_library_files(&[&library, &user], &files, &CompilerOptions::default())
                .unwrap();

        assert!(!context.has_diagnostics(), "{:?}", context.diagnostics());
        assert_eq!(
            context.library_files().library_of(&library_file),
            Some(&Id::from("Tc2_System"))
        );
        assert_eq!(
            context
                .library_files()
                .library_of(&FileId::from_string("main.st")),
            None
        );
    }

    #[test]
    fn library_of_when_file_recorded_then_its_library() {
        let mut files = LibraryFiles::new();
        files.insert(FileId::from_string("libs/Tc2_System.st"), "Tc2_System");

        assert_eq!(
            files.library_of(&FileId::from_string("libs/Tc2_System.st")),
            Some(&Id::from("tc2_system"))
        );
    }

    #[test]
    fn referenced_when_namespace_recorded_then_referenced_library() {
        let mut files = LibraryFiles::new();
        files.insert_reference("SysFile", "SysTypes2 Interfaces", Some("SysTypes"));

        assert_eq!(
            files.referenced(&Id::from("sysfile"), &Id::from("SYSTYPES")),
            Some(&Id::from("SysTypes2 Interfaces"))
        );
    }

    #[test]
    fn referenced_when_no_namespace_then_named_by_library_name() {
        let mut files = LibraryFiles::new();
        files.insert_reference("App", "Lib", None);

        assert_eq!(
            files.referenced(&Id::from("App"), &Id::from("Lib")),
            Some(&Id::from("Lib"))
        );
    }

    #[test]
    fn referenced_when_namespace_not_recorded_then_none() {
        let mut files = LibraryFiles::new();
        files.insert_reference("SysFile", "SysTypes2 Interfaces", Some("SysTypes"));

        assert_eq!(
            files.referenced(&Id::from("SysFile"), &Id::from("CmpErrors")),
            None
        );
        assert_eq!(
            files.referenced(&Id::from("SysFile"), &Id::from("SysTypes2 Interfaces")),
            None
        );
    }

    #[test]
    fn namespace_of_when_library_referenced_then_its_namespace() {
        let mut files = LibraryFiles::new();
        files.insert_reference("App", "Base Interfaces", Some("IBaseLibrary"));
        files.insert_reference("App", "Lib", None);

        assert_eq!(
            files.namespace_of(&Id::from("app"), &Id::from("BASE INTERFACES")),
            Some(&Id::from("IBaseLibrary"))
        );
        assert_eq!(
            files.namespace_of(&Id::from("App"), &Id::from("Lib")),
            Some(&Id::from("Lib"))
        );
        assert_eq!(
            files.namespace_of(&Id::from("App"), &Id::from("Other")),
            None
        );
        assert_eq!(
            files.namespace_of(&Id::from("Other"), &Id::from("Lib")),
            None
        );
    }

    #[test]
    fn is_library_when_file_or_definition_recorded_then_true() {
        let mut files = LibraryFiles::new();
        files.insert(FileId::from_string("libs/Tc2_System.st"), "Tc2_System");
        files.activate_definition("Tc2_Standard");

        assert!(files.is_library(&Id::from("tc2_system")));
        assert!(files.is_library(&Id::from("Tc2_Standard")));
        assert!(!files.is_library(&Id::from("Nonsense")));
    }

    #[test]
    fn library_of_when_file_not_recorded_then_none() {
        let files = LibraryFiles::new();

        assert_eq!(files.library_of(&FileId::from_string("main.st")), None);
    }

    #[test]
    fn insert_when_file_recorded_twice_then_first_library_kept() {
        let mut files = LibraryFiles::new();
        files.insert(FileId::from_string("shared.st"), "Main");
        files.insert(FileId::from_string("shared.st"), "BROTLib");

        assert_eq!(
            files.library_of(&FileId::from_string("shared.st")),
            Some(&Id::from("Main"))
        );
    }
}
