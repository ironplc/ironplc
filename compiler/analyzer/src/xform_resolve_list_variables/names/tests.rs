use super::*;
use crate::test_helpers::global_variable_list;
use ironplc_dsl::core::{FileId, SourceSpan};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_parser::parse_program;
use rstest::rstest;

const PLAIN: &str = "VAR_GLOBAL x : INT; END_VAR";

fn twincat() -> CompilerOptions {
    CompilerOptions {
        allow_program_methods: true,
        ..CompilerOptions::from_dialect(Dialect::TwinCat)
    }
}

fn parse(source: &str) -> Library {
    parse_program(source, &FileId::default(), &twincat()).unwrap()
}

/// The list `name` whose declaration is `declaration`.
fn list(name: &str, declaration: &str) -> Library {
    global_variable_list(name, declaration, &twincat())
}

/// The names of `libraries`, read as the files of one project.
fn names_of_project(libraries: Vec<Library>) -> ListNames {
    let library = libraries.into_iter().fold(Library::new(), Library::extend);
    ListNames::of_library(
        &library,
        &LibraryFiles::default(),
        LibraryGlobalConflict::default(),
    )
}

fn scope(path: &[&str]) -> ScopeKind {
    ScopeKind::Named(ScopePath::new(path.iter().map(|id| Id::from(id)).collect()))
}

/// What `x` means in the scope `path`, and in none when `path` is empty: the
/// name of its list, `-` when it is no list's, or `ambiguous`.
fn meaning(names: &ListNames, path: &[&str]) -> String {
    let from = if path.is_empty() {
        ScopeKind::Global
    } else {
        scope(path)
    };
    describe(names.resolve(&Id::from("x"), &from))
}

fn describe(name: BareName<'_>) -> String {
    match name {
        BareName::NotInList => "-".to_owned(),
        BareName::InList(list) => list.to_string(),
        BareName::Ambiguous(_) => "ambiguous".to_owned(),
    }
}

#[rstest]
#[case::global(&[])]
#[case::unit(&["main"])]
#[case::method(&["main", "M"])]
fn resolve_when_list_declares_name_then_in_list_from_every_scope(#[case] path: &[&str]) {
    let names = names_of_project(vec![list("GVL", PLAIN)]);

    assert_eq!(meaning(&names, path), "GVL");
}

#[test]
fn resolve_when_written_in_other_case_then_in_list() {
    let names = names_of_project(vec![list("GVL", PLAIN)]);

    let resolved = names.resolve(&Id::from("X"), &ScopeKind::Global);

    assert_eq!(describe(resolved), "GVL");
}

#[test]
fn resolve_when_list_is_qualified_only_then_not_in_list() {
    let qualified = format!("{{attribute 'qualified_only'}} {PLAIN}");
    let names = names_of_project(vec![list("GVL", &qualified)]);

    assert_eq!(meaning(&names, &["main"]), "-");
}

/// A `qualified_only` list takes no part, so the other list's variable is
/// the only one.
#[test]
fn resolve_when_other_list_is_qualified_only_then_not_ambiguous() {
    let qualified = format!("{{attribute 'qualified_only'}} {PLAIN}");
    let names = names_of_project(vec![list("GVL_A", &qualified), list("GVL_B", PLAIN)]);

    assert_eq!(meaning(&names, &["main"]), "GVL_B");
}

/// Two lists of one name share a scope, but `qualified_only` is each one's own.
#[test]
fn resolve_when_list_of_same_name_is_qualified_only_then_its_variable_not_in_list() {
    let qualified = "{attribute 'qualified_only'} VAR_GLOBAL x : INT; END_VAR";
    let names = names_of_project(vec![
        list("GVL", qualified),
        list("GVL", "VAR_GLOBAL y : INT; END_VAR"),
    ]);

    assert_eq!(meaning(&names, &["main"]), "-");
    let other = names.resolve(&Id::from("y"), &scope(&["main"]));
    assert_eq!(describe(other), "GVL");
}

#[test]
fn resolve_when_no_list_declares_name_then_not_in_list() {
    let names = names_of_project(vec![
        list("GVL", "VAR_GLOBAL y : INT; END_VAR"),
        parse("VAR_GLOBAL x : INT; END_VAR"),
    ]);

    assert_eq!(meaning(&names, &["main"]), "-");
}

// Each unit declares `x` in one of the places that come before the global
// variables. The symbol environment's tests cover the order of the scopes.
#[rstest]
#[case::variable("PROGRAM P VAR x : INT; END_VAR END_PROGRAM", &["P"])]
#[case::external("PROGRAM P VAR_EXTERNAL x : INT; END_VAR END_PROGRAM", &["P"])]
#[case::program_method("PROGRAM P METHOD x END_METHOD END_PROGRAM", &["P"])]
#[case::block_method("FUNCTION_BLOCK B METHOD x END_METHOD END_FUNCTION_BLOCK", &["B"])]
#[case::block_property(
    "FUNCTION_BLOCK B PROPERTY x : INT GET x := 1; END_GET END_PROPERTY END_FUNCTION_BLOCK",
    &["B"]
)]
#[case::field_from_method(
    "FUNCTION_BLOCK B VAR x : INT; END_VAR METHOD M END_METHOD END_FUNCTION_BLOCK",
    &["B", "M"]
)]
#[case::method_instance_variable(
    "FUNCTION_BLOCK B METHOD M VAR_INST x : INT; END_VAR END_METHOD END_FUNCTION_BLOCK",
    &["B", "M"]
)]
#[case::inherited_field(
    "FUNCTION_BLOCK A VAR x : INT; END_VAR END_FUNCTION_BLOCK
     FUNCTION_BLOCK B EXTENDS A END_FUNCTION_BLOCK
     FUNCTION_BLOCK C EXTENDS B METHOD M END_METHOD END_FUNCTION_BLOCK",
    &["C", "M"]
)]
#[case::inherited_method(
    "FUNCTION_BLOCK A METHOD x END_METHOD END_FUNCTION_BLOCK
     FUNCTION_BLOCK B EXTENDS A END_FUNCTION_BLOCK",
    &["B"]
)]
fn resolve_when_nearer_declaration_then_list_variable_hidden(
    #[case] source: &str,
    #[case] path: &[&str],
) {
    let names = names_of_project(vec![list("GVL", PLAIN), parse(source)]);

    assert_eq!(meaning(&names, path), "-");
    assert_eq!(
        meaning(&names, &["Other"]),
        "GVL",
        "hidden in another unit too"
    );
}

#[test]
fn resolve_when_only_method_declares_name_then_list_variable_in_block_body() {
    let names = names_of_project(vec![
        list("GVL", PLAIN),
        parse("FUNCTION_BLOCK B METHOD M VAR x : INT; END_VAR END_METHOD END_FUNCTION_BLOCK"),
    ]);

    assert_eq!(meaning(&names, &["B"]), "GVL");
}

/// The analyzer reports the cycle. The lookup only has to end.
#[test]
fn resolve_when_blocks_extend_each_other_then_in_list() {
    let names = names_of_project(vec![
        list("GVL", PLAIN),
        parse(
            "FUNCTION_BLOCK A EXTENDS B END_FUNCTION_BLOCK
             FUNCTION_BLOCK B EXTENDS A END_FUNCTION_BLOCK",
        ),
    ]);

    assert_eq!(meaning(&names, &["A"]), "GVL");
}

/// The names of POUs come after the global variables.
#[test]
fn resolve_when_function_has_name_then_in_list() {
    let names = names_of_project(vec![
        list("GVL", PLAIN),
        parse("FUNCTION x : INT x := 1; END_FUNCTION"),
    ]);

    assert_eq!(meaning(&names, &["main"]), "GVL");
}

#[rstest]
#[case::two_lists(list("GVL_B", PLAIN))]
#[case::top_level(parse("VAR_GLOBAL x : INT; END_VAR"))]
#[case::configuration(parse(
    "CONFIGURATION C
     VAR_GLOBAL x : INT; END_VAR
     RESOURCE R ON PLC TASK t(INTERVAL := T#1s, PRIORITY := 1); PROGRAM p WITH t : main; END_RESOURCE
     END_CONFIGURATION"
))]
#[case::resource(parse(
    "CONFIGURATION C
     RESOURCE R ON PLC
     VAR_GLOBAL x : INT; END_VAR
     TASK t(INTERVAL := T#1s, PRIORITY := 1); PROGRAM p WITH t : main; END_RESOURCE
     END_CONFIGURATION"
))]
fn resolve_when_other_global_of_project_has_name_then_ambiguous_under_each_policy(
    #[case] other: Library,
) {
    let library = list("GVL_A", PLAIN).extend(other);
    for conflict in [
        LibraryGlobalConflict::Ambiguous,
        LibraryGlobalConflict::ProjectFirst,
    ] {
        let names = ListNames::of_library(&library, &LibraryFiles::default(), conflict);

        assert_eq!(meaning(&names, &["main"]), "ambiguous");
    }
}

/// A list is the nearest scope of what is written in it.
#[test]
fn resolve_when_written_in_one_of_two_lists_then_that_list() {
    let names = names_of_project(vec![list("GVL_A", PLAIN), list("GVL_B", PLAIN)]);

    assert_eq!(meaning(&names, &["GVL_B"]), "GVL_B");
}

/// Repeating a name in one list is P4014, not an ambiguous use of it.
#[test]
fn resolve_when_list_declares_name_twice_then_in_list() {
    let names = names_of_project(vec![list("GVL", PLAIN), list("GVL", PLAIN)]);

    assert_eq!(meaning(&names, &["main"]), "GVL");
}

/// The file `file` whose declarations a test puts in the library `Lib`.
fn library_file() -> FileId {
    FileId::from_string("Lib.st")
}

/// A project with the list `GVL` and the library `Lib`, each declaring `x`,
/// under `conflict`.
fn names_with_library(conflict: LibraryGlobalConflict) -> ListNames {
    let in_library = parse_program(PLAIN, &library_file(), &twincat()).unwrap();
    let mut files = LibraryFiles::new();
    files.insert(library_file(), "Lib");
    ListNames::of_library(&in_library.extend(list("GVL", PLAIN)), &files, conflict)
}

/// The name `x` as the file `file` writes it.
fn written_in(file: &FileId) -> Id {
    Id::from("x").with_position(SourceSpan::range(0, 1).with_file_id(file))
}

// `project-first` reads the name where it is written: the library's own
// code means the library's variable.
#[rstest]
#[case::project_first(LibraryGlobalConflict::ProjectFirst, FileId::default(), "GVL")]
#[case::project_first_in_library(LibraryGlobalConflict::ProjectFirst, library_file(), "-")]
#[case::ambiguous(LibraryGlobalConflict::Ambiguous, FileId::default(), "ambiguous")]
fn resolve_when_library_declares_name_then_policy_decides(
    #[case] conflict: LibraryGlobalConflict,
    #[case] file: FileId,
    #[case] expected: &str,
) {
    let names = names_with_library(conflict);

    let resolved = names.resolve(&written_in(&file), &scope(&["main"]));

    assert_eq!(describe(resolved), expected);
}

/// A project that does not declare the name has nothing to put first.
#[test]
fn resolve_when_two_libraries_declare_name_then_ambiguous_under_project_first() {
    let other_file = FileId::from_string("Other.st");
    let mut files = LibraryFiles::new();
    files.insert(other_file.clone(), "Other");
    let other = parse_program(PLAIN, &other_file, &twincat()).unwrap();
    let names = ListNames::of_library(
        &list("GVL", PLAIN).extend(other),
        &files,
        LibraryGlobalConflict::ProjectFirst,
    );

    let resolved = names.resolve(&written_in(&library_file()), &scope(&["main"]));

    assert_eq!(describe(resolved), "GVL", "GVL is in the same project");

    files.insert(FileId::default(), "Lib");
    let names = ListNames::of_library(
        &list("GVL", PLAIN).extend(parse_program(PLAIN, &other_file, &twincat()).unwrap()),
        &files,
        LibraryGlobalConflict::ProjectFirst,
    );
    let resolved = names.resolve(&written_in(&library_file()), &scope(&["main"]));

    assert_eq!(describe(resolved), "ambiguous");
}

#[test]
fn diagnostic_when_ambiguous_then_names_each_declaration_and_a_qualified_name() {
    let names = names_with_library(LibraryGlobalConflict::Ambiguous);
    let name = written_in(&FileId::default());

    let resolved = names.resolve(&name, &ScopeKind::Global);

    let BareName::Ambiguous(ambiguous) = resolved else {
        panic!("expected an ambiguous name, got {resolved:?}");
    };
    let diagnostic = ambiguous.diagnostic(&name);
    assert_eq!(diagnostic.code, Problem::GlobalVariableAmbiguous.code());
    assert_eq!(
        diagnostic.primary.message,
        "Declared by a VAR_GLOBAL of Lib and the global variable list GVL"
    );
    assert_eq!(diagnostic.secondary.len(), 2);
    assert_eq!(diagnostic.described, ["variable=x"]);
    assert!(diagnostic.help()[0].contains("GVL.x"));
}

/// A bare name of a list, `GVL`, and not of a variable it declares.
fn is_list(names: &ListNames, path: &[&str]) -> bool {
    names.is_list(&Id::from("gvl"), &scope(path))
}

#[test]
fn is_list_when_nothing_hides_it_then_true() {
    let names = names_of_project(vec![list("GVL", PLAIN)]);

    assert!(is_list(&names, &["main"]));
    assert!(!names.is_list(&Id::from("x"), &ScopeKind::Global));
}

// A `qualified_only` list is named the same way.
#[test]
fn is_list_when_qualified_only_then_true() {
    let qualified = format!("{{attribute 'qualified_only'}} {PLAIN}");
    let names = names_of_project(vec![list("GVL", &qualified)]);

    assert!(is_list(&names, &["main"]));
}

#[rstest]
#[case::variable(parse("PROGRAM P VAR GVL : INT; END_VAR END_PROGRAM"))]
#[case::inherited_field(parse(
    "FUNCTION_BLOCK A VAR GVL : INT; END_VAR END_FUNCTION_BLOCK
     FUNCTION_BLOCK P EXTENDS A END_FUNCTION_BLOCK"
))]
#[case::top_level_global(parse("VAR_GLOBAL GVL : INT; END_VAR"))]
#[case::variable_of_other_list(list("GVL_B", "VAR_GLOBAL GVL : INT; END_VAR"))]
fn is_list_when_variable_has_its_name_then_false(#[case] other: Library) {
    let names = names_of_project(vec![list("GVL", PLAIN), other]);

    assert!(!is_list(&names, &["P"]));
    assert!(names.is_hidden_list(&Id::from("GVL"), &scope(&["P"])));
}

/// A method is no variable that a field could be read from.
#[test]
fn is_list_when_method_has_its_name_then_true() {
    let names = names_of_project(vec![
        list("GVL", PLAIN),
        parse("FUNCTION_BLOCK P METHOD GVL END_METHOD END_FUNCTION_BLOCK"),
    ]);

    assert!(is_list(&names, &["P"]));
}

/// Two top-level globals of one name are P4014, and no list's variable.
#[test]
fn resolve_when_only_top_level_globals_have_name_then_not_in_list() {
    let other_file = FileId::from_string("Other.st");
    let mut files = LibraryFiles::new();
    files.insert(other_file.clone(), "Other");
    let library = list("GVL", "VAR_GLOBAL y : INT; END_VAR")
        .extend(parse(PLAIN))
        .extend(parse_program(PLAIN, &other_file, &twincat()).unwrap());
    let names = ListNames::of_library(&library, &files, LibraryGlobalConflict::Ambiguous);

    assert_eq!(meaning(&names, &["main"]), "-");
}

#[test]
fn is_empty_when_library_has_no_list_then_true() {
    let names = names_of_project(vec![parse("VAR_GLOBAL x : INT; END_VAR")]);

    assert!(names.is_empty());
    assert_eq!(meaning(&names, &["main"]), "-");
}
