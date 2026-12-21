//! Tests that activating `Tc2_Standard` declares its library definition's
//! names, so a TwinCAT program that calls them with the vendor's input names
//! compiles (`specs/design/base-sets-and-library-definitions.md`).

use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_sources::LibraryName;

use super::{MemoryBackedProject, Project};

const SOURCE: &str = "PROGRAM main
VAR
    s : STRING := 'Hello';
    n : INT;
    timer : TON;
END_VAR
    n := LEN(STR := s);
    timer(IN := TRUE, PT := T#1s);
END_PROGRAM";

/// Analyzes `SOURCE` under the `twincat` dialect with `libraries` activated,
/// and returns the problem codes.
fn semantic_codes(libraries: &[&str]) -> Vec<String> {
    let mut project = MemoryBackedProject::new(CompilerOptions::from_dialect(Dialect::TwinCat));
    project.set_activated_libraries(
        libraries
            .iter()
            .map(|name| LibraryName::from(*name))
            .collect(),
    );
    project.add_source(FileId::from_string("main.st"), SOURCE.to_owned());
    project
        .semantic()
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

// REQ-BSD-sources-002
#[test]
fn semantic_when_tc2_standard_activated_then_compiles() {
    let codes = semantic_codes(&["Tc2_Standard"]);

    assert!(codes.is_empty(), "{codes:?}");
}

// REQ-BSD-analyzer-007
#[test]
fn semantic_when_tc2_standard_not_activated_then_its_names_undeclared() {
    let codes = semantic_codes(&[]);

    assert!(!codes.is_empty());
}

/// The library definitions `ironplc-sources` activates by name are those the
/// analyzer bundles.
#[test]
fn bundled_definitions_when_listed_by_sources_then_analyzer_bundles_the_same() {
    assert_eq!(
        ironplc_sources::libraries::BUNDLED_DEFINITIONS,
        ironplc_analyzer::library_definition::BUNDLED
    );
}
