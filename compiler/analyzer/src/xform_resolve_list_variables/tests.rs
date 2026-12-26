//! Tests that a reference to a list's variable is recorded as one, whichever
//! way it is written. The conformance tests of
//! `specs/design/variable-binding.md`, section 6, cover each position through
//! the whole analysis.

use rstest::rstest;

use super::*;
use crate::library_files::LibraryFiles;
use crate::test_helpers::global_variable_list;
use ironplc_dsl::core::FileId;
use ironplc_dsl::visitor::Visitor;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;

/// The library of the list `GVL`, which declares `x` and the instance `fb`,
/// and of `source`, with the names it declares.
fn library(source: &str) -> (Library, ListNames) {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let list = global_variable_list("GVL", "VAR_GLOBAL x : INT; fb : FB; END_VAR", &options);
    let library = list.extend(parse_program(source, &FileId::default(), &options).unwrap());
    let names = ListNames::of_library(&library, &LibraryFiles::default(), Default::default());
    (library, names)
}

fn program(variables: &str, body: &str) -> String {
    format!("PROGRAM main VAR {variables} END_VAR {body} END_PROGRAM")
}

/// How many references of `library` are recorded as the list's `x` or `fb`.
fn recorded(library: &Library) -> usize {
    struct Count(usize);
    impl Visitor<Infallible> for Count {
        type Value = ();
        fn visit_list_variable(&mut self, node: &ListVariable) -> Result<(), Infallible> {
            assert_eq!(node.list, Id::from("GVL"));
            self.0 += 1;
            Ok(())
        }
        fn visit_constant_ref(&mut self, node: &ConstantRef) -> Result<(), Infallible> {
            self.0 += usize::from(node.list == Some(Id::from("GVL")));
            Ok(())
        }
    }
    let mut count = Count(0);
    let Ok(()) = count.walk(library);
    count.0
}

#[rstest]
#[case::expression("", "x := x + 1;", "GVL.x := GVL.x + 1;", 2)]
#[case::call("", "fb(i := x);", "GVL.fb(i := GVL.x);", 2)]
#[case::method("", "fb.M();", "GVL.fb.M();", 1)]
#[case::field("", "x := fb.o;", "GVL.x := GVL.fb.o;", 2)]
fn apply_when_name_written_alone_then_library_is_as_with_the_lists_name(
    #[case] variables: &str,
    #[case] bare: &str,
    #[case] qualified: &str,
    #[case] references: usize,
) {
    for body in [bare, qualified] {
        let (library, names) = library(&program(variables, body));

        let (library, diagnostics) = apply(library, &names).unwrap();

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(recorded(&library), references, "{body}");
    }
}

#[rstest]
#[case::string_length("s : STRING[x];")]
#[case::bound("a : ARRAY[0..x] OF INT;")]
#[case::bound_through_list("a : ARRAY[0..GVL.x] OF INT;")]
#[case::bound_expression("a : ARRAY[0..x - 1] OF INT;")]
#[case::initializer("v : INT := x + 1;")]
#[case::member("v : ST := (m := x);")]
fn apply_when_declaration_names_list_variable_then_recorded(#[case] variables: &str) {
    let (library, names) = library(&program(variables, ""));

    let (library, _) = apply(library, &names).unwrap();

    assert_eq!(recorded(&library), 1);
}

/// `GVL` is the local variable in each, and `x` its field.
#[rstest]
#[case::body("v : INT;", "v := GVL.x;")]
#[case::bound("a : ARRAY[0..GVL.x] OF INT;", "")]
#[case::call("", "GVL.fb();")]
fn apply_when_variable_hides_list_then_not_recorded(#[case] variables: &str, #[case] body: &str) {
    let (library, names) = library(&program(&format!("GVL : ST; {variables}"), body));

    let (library, diagnostics) = apply(library, &names).unwrap();

    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(recorded(&library), 0);
}

/// The stages run the pass a second time, on the initial values that a type
/// has made expressions.
#[test]
fn apply_when_applied_again_then_library_unchanged() {
    let (library, names) = library(&program(
        "s : STRING[x]; a : ARRAY[0..x - 1] OF INT; v : INT := x;",
        "x := GVL.x; fb(i := x); GVL.fb(); fb.M();",
    ));
    let (once, _) = apply(library, &names).unwrap();

    let (twice, diagnostics) = apply(once.clone(), &names).unwrap();

    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(once, twice);
}

#[test]
fn apply_when_library_has_no_list_then_library_unchanged() {
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let source = program("x : INT;", "x := x + 1;");
    let library = parse_program(&source, &FileId::default(), &options).unwrap();
    let names = ListNames::of_library(&library, &LibraryFiles::default(), Default::default());

    let (applied, _) = apply(library.clone(), &names).unwrap();

    assert_eq!(library, applied);
}
