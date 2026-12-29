//! Tests that a global variable written with a library prefix is recorded as
//! one, and its prefix checked. The conformance tests of *A prefix on a
//! global variable* (`specs/design/compatibility-libraries.md`) cover each
//! position through the whole analysis.

use super::*;
use crate::library_files::LibraryFiles;
use crate::test_helpers::global_variable_list;
use crate::xform_resolve_list_variables;
use ironplc_dsl::core::FileId;
use ironplc_dsl::visitor::Visitor;
use ironplc_parser::options::Dialect;
use ironplc_parser::parse_program;

/// The library of the project `BROTLib`, which declares the global `LEN`,
/// and of `source` in a file of no library, with the names they declare.
fn library(source: &str) -> (Library, ListNames, CompilerOptions) {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let brot_file = FileId::from_string("BROTLib/GVL.st");
    let brot = parse_program(
        "VAR_GLOBAL CONSTANT LEN : UDINT := 255; END_VAR",
        &brot_file,
        &options,
    )
    .unwrap();
    let library = brot.extend(parse_program(source, &FileId::default(), &options).unwrap());
    let mut files = LibraryFiles::new();
    files.insert(brot_file, "BROTLib");
    let names = ListNames::of_library(&library, &files, Default::default());
    (library, names, options)
}

fn program(variables: &str, body: &str) -> String {
    format!("PROGRAM main VAR {variables} END_VAR {body} END_PROGRAM")
}

/// The prefix of each variable of `library` that carries one, and of each
/// list's variable that does.
fn prefixes(library: &Library) -> Vec<String> {
    struct Prefixes(Vec<String>);
    impl Visitor<Infallible> for Prefixes {
        type Value = ();
        fn visit_named_variable(&mut self, node: &NamedVariable) -> Result<(), Infallible> {
            self.0
                .extend(node.qualifier.iter().map(|q| format!("{q}.{}", node.name)));
            Ok(())
        }
        fn visit_list_variable(&mut self, node: &ListVariable) -> Result<(), Infallible> {
            self.0
                .extend(node.qualifier.iter().map(|q| format!("{q}.{}", node.name)));
            Ok(())
        }
    }
    let mut found = Prefixes(vec![]);
    let Ok(()) = found.walk(library);
    found.0
}

#[test]
fn apply_when_prefix_not_in_scope_and_name_is_global_then_prefixed_variable() {
    let (library, names, options) = library(&program(
        "s : STRING(BROTLib.LEN); n : UDINT;",
        "n := BROTLib.LEN;",
    ));

    let (applied, diagnostics) = apply(library, &names, &options).unwrap();

    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(prefixes(&applied), ["BROTLib.LEN", "BROTLib.LEN"]);
}

#[test]
fn apply_when_subrange_bound_has_prefix_then_prefixed_variable() {
    let (library, names, options) = library("TYPE T_Index : UDINT(0..BROTLib.LEN); END_TYPE");

    let (applied, diagnostics) = apply(library, &names, &options).unwrap();

    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(prefixes(&applied), ["BROTLib.LEN"]);
}

#[test]
fn apply_when_variable_has_prefix_name_then_field_unchanged() {
    let (library, names, options) = library(&program(
        "BROTLib : T_Brot; n : UDINT;",
        "n := BROTLib.LEN;",
    ));

    let (applied, diagnostics) = apply(library.clone(), &names, &options).unwrap();

    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(library, applied);
    assert!(prefixes(&applied).is_empty());
}

#[test]
fn apply_when_name_is_not_global_then_field_unchanged() {
    let (library, names, options) = library(&program("n : UDINT;", "n := BROTLib.other;"));

    let (applied, diagnostics) = apply(library, &names, &options).unwrap();

    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(prefixes(&applied).is_empty());
}

#[test]
fn apply_when_prefix_names_other_library_then_mismatch() {
    let (library, names, options) = library(&program("n : UDINT;", "n := Tc2_System.LEN;"));

    let (_, diagnostics) = apply(library, &names, &options).unwrap();

    let codes: Vec<_> = diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(
        codes,
        [Problem::QualifiedVariableNameLibraryMismatch.code()]
    );
}

/// The stages run the pass a second time, on the initial values that a type
/// has made expressions; a prefix is reported once.
#[test]
fn apply_when_applied_again_then_library_unchanged_and_not_reported_again() {
    let (library, names, mut options) = library(&program(
        "s : STRING(BROTLib.LEN); n : UDINT;",
        "n := BROTLib.LEN;",
    ));
    options.allow_qualified_names = false;
    let (once, diagnostics) = apply(library, &names, &options).unwrap();
    assert_eq!(diagnostics.len(), 2);

    let (twice, diagnostics) = apply(once.clone(), &names, &options).unwrap();

    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(once, twice);
}

#[test]
fn apply_when_name_is_list_variable_then_list_pass_keeps_prefix() {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let list = global_variable_list("GVL", "VAR_GLOBAL x : INT; END_VAR", &options);
    let source = program("n : INT;", "n := BROTLib.x;");
    let library = list.extend(parse_program(&source, &FileId::default(), &options).unwrap());
    let names = ListNames::of_library(&library, &LibraryFiles::default(), Default::default());

    let (prefixed, _) = apply(library, &names, &options).unwrap();
    let (listed, _) = xform_resolve_list_variables::apply(prefixed, &names).unwrap();

    assert_eq!(prefixes(&listed), ["BROTLib.x"]);
}
