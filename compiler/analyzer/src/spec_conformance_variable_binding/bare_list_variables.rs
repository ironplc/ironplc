//! Spec conformance tests for a variable of a named global variable list
//! (a TwinCAT `.TcGVL`), reached by its name alone: section 6.2 of
//! `specs/design/variable-binding.md`.
//!
//! The order of the lookup has unit tests of its own in `bare_names`. These
//! tests go through the whole analysis, because three stages look a bare
//! name up and must agree.

use ironplc_dsl::common::{
    ConstantKind, InitialValueAssignmentKind, IntegerRef, Library, LibraryElementKind, VarDecl,
};
use ironplc_dsl::core::{FileId, Id};
use ironplc_parser::options::{CompilerOptions, Dialect, LibraryGlobalConflict};
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use ironplc_test::cast;
use rstest::rstest;
use spec_test_macro::spec_test;

use super::list_variables::{codes, list_variables};
use super::{decl, scope};
use crate::library_files::LibraryFiles;
use crate::semantic_context::SemanticContext;
use crate::stages::{analyze, analyze_with_library_files};
use crate::symbol_environment::{Resolution, ScopeKind};
use crate::test_helpers::global_variable_list;

/// The TwinCAT dialect, with a program that may declare methods.
fn twincat() -> CompilerOptions {
    CompilerOptions {
        allow_program_methods: true,
        ..CompilerOptions::from_dialect(Dialect::TwinCat)
    }
}

/// What every list here declares.
const LIST: &str = "VAR_GLOBAL
    Counter : INT := 5;
    Queue : FB_Queue;
    Queues : ARRAY[0..1] OF FB_Queue;
END_VAR
VAR_GLOBAL CONSTANT
    Limit : INT := 10;
END_VAR";

/// The types the lists and the programs here use.
const TYPES: &str = "
TYPE ST_S : STRUCT Counter : INT; Other : INT; END_STRUCT; END_TYPE
FUNCTION_BLOCK FB_Queue
VAR_INPUT n : INT; END_VAR
VAR_OUTPUT total : INT; END_VAR
METHOD Clear : INT
total := 0;
END_METHOD
total := total + n;
END_FUNCTION_BLOCK
";

fn list(name: &str) -> Library {
    global_variable_list(name, LIST, &twincat())
}

fn qualified_only_list(name: &str) -> Library {
    let declaration = format!("{{attribute 'qualified_only'}}\n{LIST}");
    global_variable_list(name, &declaration, &twincat())
}

/// `source`, with [`TYPES`], analyzed with `lists`.
fn analyzed_with(lists: &[Library], source: &str) -> (Library, SemanticContext) {
    let program =
        parse_program(&format!("{TYPES}{source}"), &FileId::default(), &twincat()).unwrap();
    let mut sources: Vec<&Library> = lists.iter().collect();
    sources.push(&program);
    analyze(&sources, &twincat()).unwrap()
}

/// `source` analyzed with the list `GVL_A`, without problems.
fn analyzed(source: &str) -> (Library, SemanticContext) {
    let (library, context) = analyzed_with(&[list("GVL_A")], source);
    assert!(codes(&context).is_empty(), "{:?}", context.diagnostics());
    (library, context)
}

/// A program `main` that declares `variables` and runs `body`.
fn program(variables: &str, body: &str) -> String {
    format!("PROGRAM main VAR {variables} END_VAR {body} END_PROGRAM")
}

/// The declaration of the variable `name` in the program `main`.
fn declaration<'a>(library: &'a Library, name: &str) -> &'a VarDecl {
    library
        .elements
        .iter()
        .find_map(|element| match element {
            LibraryElementKind::ProgramDeclaration(program) => program
                .variables
                .iter()
                .find(|variable| variable.identifier.symbolic_id() == Some(&Id::from(name))),
            _ => None,
        })
        .unwrap()
}

/// The integer that the variable `name` of the program `main` starts at.
fn initial_value(library: &Library, name: &str) -> u128 {
    let simple = cast!(
        &declaration(library, name).initializer,
        InitialValueAssignmentKind::Simple
    );
    let literal = cast!(
        simple.initial_value.as_ref().unwrap(),
        ConstantKind::IntegerLiteral
    );
    literal.value.value.value
}

/// REQ-VB-analyzer-074: each stage that looks a bare name up rejects the
/// variable of a `qualified_only` list, with the code it has for a name
/// nothing declares.
#[spec_test(REQ_VB_analyzer_074)]
#[rstest]
#[case::body("r : INT;", "r := Counter;", Problem::VariableUndefined)]
#[case::string_length("s : STRING[Limit];", "", Problem::UndefinedConstantReference)]
#[case::array_bound("a : ARRAY[0..Limit] OF INT;", "", Problem::UndefinedConstantReference)]
#[case::initializer("r : INT := Limit;", "", Problem::InitializerNotConstantExpression)]
fn analyzer_spec_req_vb_074_bare_name_of_qualified_only_list_is_rejected(
    #[case] variables: &str,
    #[case] body: &str,
    #[case] expected: Problem,
) {
    let (_, context) = analyzed_with(&[qualified_only_list("GVL_A")], &program(variables, body));

    assert_eq!(codes(&context), [expected.code()]);
}

/// REQ-VB-analyzer-075: from every scope, in any case, the bare name is the
/// list's declaration.
#[spec_test(REQ_VB_analyzer_075)]
#[rstest]
#[case::program(&["main"], "Counter")]
#[case::other_case(&["main"], "COUNTER")]
#[case::function(&["F"], "Counter")]
#[case::block(&["FB_B"], "Counter")]
#[case::method(&["FB_B", "M"], "counter")]
fn analyzer_spec_req_vb_075_bare_name_resolves_to_list_declaration(
    #[case] path: &[&str],
    #[case] name: &str,
) {
    let (library, context) = analyzed(&format!(
        "
FUNCTION F : INT F := {name}; END_FUNCTION
FUNCTION_BLOCK FB_B
METHOD M {name} := {name} + 1; END_METHOD
{name} := 1;
END_FUNCTION_BLOCK
{}",
        program("r : INT;", &format!("r := {name};"))
    ));

    let (variables, _) = list_variables(&library);
    assert_eq!(variables, vec![format!("GVL_A.{name}"); 5]);
    let resolution = context
        .symbols()
        .resolve_variable(&Id::from(name), &scope(path));
    assert!(
        matches!(&resolution, Resolution::Variable { decl: found, .. }
            if *found == decl(&scope(&["GVL_A"]), "Counter")
                && found.name.original() == "Counter"),
        "{resolution:?}"
    );
}

/// REQ-VB-analyzer-075: each position in a body holds the same reference
/// for the bare name as for the qualified one.
#[spec_test(REQ_VB_analyzer_075)]
#[rstest]
#[case::read("r := @Counter + @Limit;")]
#[case::write("@Counter := @Counter + 1;")]
#[case::argument("r := MAX(@Counter, @Limit);")]
#[case::subscript("a[@Counter] := 1;")]
#[case::field_of_instance("r := @Queue.total;")]
#[case::instance("@Queue(n := @Counter);")]
#[case::instance_element("@Queues[@Counter](n := 1);")]
#[case::output_argument("q(total => @Counter);")]
#[case::receiver("r := @Queue.Clear();")]
#[case::receiver_statement("@Queue.Clear();")]
#[case::receiver_element("r := @Queues[1].Clear();")]
#[case::loop_bounds("FOR r := @Counter TO @Limit DO ; END_FOR;")]
#[case::selector("CASE @Counter OF 1: r := 1; END_CASE;")]
#[case::condition("WHILE @Counter < 3 DO @Counter := 4; END_WHILE;")]
fn analyzer_spec_req_vb_075_bare_name_is_the_qualified_reference(#[case] body: &str) {
    let source = |prefix: &str| {
        program(
            "r : INT; a : ARRAY[0..9] OF INT; q : FB_Queue;",
            &body.replace('@', prefix),
        )
    };

    let (bare, _) = analyzed(&source(""));
    let (qualified, _) = analyzed(&source("GVL_A."));

    assert_ne!(list_variables(&bare).0, Vec::<String>::new());
    assert_eq!(list_variables(&bare), list_variables(&qualified));
}

/// REQ-VB-analyzer-075: a loop holds its control variable as a name, not as
/// a reference, so the qualified form cannot be written there.
#[spec_test(REQ_VB_analyzer_075)]
fn analyzer_spec_req_vb_075_loop_counts_with_list_variable() {
    analyzed(&program(
        "r : INT;",
        "FOR Counter := 0 TO 3 DO r := r + 1; END_FOR;",
    ));
}

/// REQ-VB-analyzer-075: what the list says about the variable holds for the
/// bare name too (REQ-VB-analyzer-073).
#[spec_test(REQ_VB_analyzer_075)]
#[rstest]
#[case::constant_written("Limit := 3;", Problem::ConstantVariableWritten)]
#[case::other_type("b := Counter;", Problem::AssignmentTypeMismatch)]
fn analyzer_spec_req_vb_075_bare_name_has_the_lists_type_and_qualifier(
    #[case] body: &str,
    #[case] expected: Problem,
) {
    let (_, context) = analyzed_with(&[list("GVL_A")], &program("b : BOOL;", body));

    assert_eq!(codes(&context), [expected.code()]);
}

/// REQ-VB-analyzer-075: a misspelled name suggests the list's variable, as
/// it does a local one.
#[spec_test(REQ_VB_analyzer_075)]
fn analyzer_spec_req_vb_075_misspelled_name_suggests_list_variable() {
    let (_, context) = analyzed_with(&[list("GVL_A")], &program("r : INT;", "r := Countr;"));

    assert_eq!(codes(&context), [Problem::VariableUndefined.code()]);
    assert!(context.diagnostics()[0]
        .described
        .contains(&"did you mean=Counter".to_owned()));
}

/// REQ-VB-analyzer-076: an initializer has the constant's value.
#[spec_test(REQ_VB_analyzer_076)]
#[rstest]
#[case::name("Limit", 10)]
#[case::other_case("LIMIT", 10)]
#[case::expression("Limit * 2 + 1", 21)]
fn analyzer_spec_req_vb_076_initializer_has_constants_value(
    #[case] initializer: &str,
    #[case] expected: u128,
) {
    let (library, _) = analyzed(&program(&format!("r : INT := {initializer};"), ""));

    assert_eq!(initial_value(&library, "r"), expected);
}

/// REQ-VB-analyzer-076: a `STRING` is as long as the constant says.
#[spec_test(REQ_VB_analyzer_076)]
#[rstest]
#[case::brackets("s : STRING[Limit];")]
#[case::parentheses("s : STRING(limit);")]
fn analyzer_spec_req_vb_076_string_length_is_constants_value(#[case] variables: &str) {
    let (library, _) = analyzed(&program(variables, ""));

    let string = cast!(
        &declaration(&library, "s").initializer,
        InitialValueAssignmentKind::String
    );
    let length = cast!(string.length.as_ref().unwrap(), IntegerRef::Literal);
    assert_eq!(length.value, 10);
}

/// REQ-VB-analyzer-076: a function's return type takes the constant too.
#[spec_test(REQ_VB_analyzer_076)]
fn analyzer_spec_req_vb_076_return_type_length_names_constant() {
    analyzed("FUNCTION F : STRING(Limit) F := 'a'; END_FUNCTION");
}

/// REQ-VB-analyzer-076: a subscript is checked against the bound the
/// constant gives.
#[spec_test(REQ_VB_analyzer_076)]
#[rstest]
#[case::name("0..Limit", 10, 11)]
#[case::expression("0..Limit - 1", 9, 10)]
#[case::lower("Limit..12", 10, 9)]
fn analyzer_spec_req_vb_076_array_bound_is_constants_value(
    #[case] bounds: &str,
    #[case] inside: u32,
    #[case] outside: u32,
) {
    let variables = format!("a : ARRAY[{bounds}] OF INT;");
    analyzed(&program(&variables, &format!("a[{inside}] := 1;")));

    let (_, context) = analyzed_with(
        &[list("GVL_A")],
        &program(&variables, &format!("a[{outside}] := 1;")),
    );
    assert_eq!(codes(&context), [Problem::ArrayIndexOutOfBounds.code()]);
}

/// REQ-VB-analyzer-076: a list variable that is not `CONSTANT` has no value
/// before the program runs.
#[spec_test(REQ_VB_analyzer_076)]
fn analyzer_spec_req_vb_076_variable_is_no_constant() {
    let (_, context) = analyzed_with(&[list("GVL_A")], &program("r : INT := Counter;", ""));

    assert_eq!(
        codes(&context),
        [Problem::InitializerNotConstantExpression.code()]
    );
}

/// REQ-VB-analyzer-077: a nearer declaration is the one the body uses, and
/// hiding the list's variable is no error.
#[spec_test(REQ_VB_analyzer_077)]
#[rstest]
#[case::local("PROGRAM main VAR Counter : INT; END_VAR Counter := 1; END_PROGRAM")]
#[case::field_from_method(
    "FUNCTION_BLOCK B VAR Counter : INT; END_VAR
     METHOD M Counter := 1; END_METHOD END_FUNCTION_BLOCK"
)]
#[case::inherited_field(
    "FUNCTION_BLOCK A VAR Counter : INT; END_VAR END_FUNCTION_BLOCK
     FUNCTION_BLOCK B EXTENDS A Counter := 1; END_FUNCTION_BLOCK"
)]
fn analyzer_spec_req_vb_077_nearer_variable_hides_list_variable(#[case] source: &str) {
    let (library, _) = analyzed(source);

    assert!(list_variables(&library).0.is_empty());
}

/// REQ-VB-analyzer-077: the passes before the symbol environment take the
/// local constant too.
#[spec_test(REQ_VB_analyzer_077)]
fn analyzer_spec_req_vb_077_local_constant_hides_list_constant_in_declarations() {
    let source = |subscript: u32| {
        format!(
            "PROGRAM main
             VAR CONSTANT Limit : INT := 3; END_VAR
             VAR a : ARRAY[0..Limit] OF INT; r : INT := Limit; END_VAR
             a[{subscript}] := r;
             END_PROGRAM"
        )
    };

    let (library, _) = analyzed(&source(3));

    assert_eq!(initial_value(&library, "r"), 3);
    let (_, context) = analyzed_with(&[list("GVL_A")], &source(4));
    assert_eq!(codes(&context), [Problem::ArrayIndexOutOfBounds.code()]);
}

/// REQ-VB-analyzer-077: a call by the bare name of the block's own method is
/// that method's, not one on the list's instance.
#[spec_test(REQ_VB_analyzer_077)]
fn analyzer_spec_req_vb_077_own_method_hides_list_instance() {
    let (library, _) = analyzed(
        "FUNCTION_BLOCK B
         METHOD Queue END_METHOD
         Queue();
         END_FUNCTION_BLOCK",
    );

    assert_eq!(list_variables(&library), (vec![], vec![]));
}

/// REQ-VB-analyzer-078: `GVL_B` is the structure the list `GVL_A` declares,
/// so the list `GVL_B` is hidden, in a body and in a declaration.
#[spec_test(REQ_VB_analyzer_078)]
fn analyzer_spec_req_vb_078_list_variable_hides_list_of_its_name() {
    let lists = [
        global_variable_list("GVL_A", "VAR_GLOBAL GVL_B : ST_S; END_VAR", &twincat()),
        global_variable_list(
            "GVL_B",
            "VAR_GLOBAL CONSTANT Counter : INT := 3; END_VAR",
            &twincat(),
        ),
    ];

    let (library, context) = analyzed_with(&lists, &program("r : INT;", "r := GVL_B.Counter;"));
    assert!(codes(&context).is_empty(), "{:?}", context.diagnostics());
    assert_eq!(list_variables(&library).0, ["GVL_A.GVL_B"]);

    for (variables, expected) in [
        (
            "r : INT := GVL_B.Counter;",
            Problem::InitializerNotConstantExpression,
        ),
        (
            "a : ARRAY[0..GVL_B.Counter] OF INT;",
            Problem::UndefinedConstantReference,
        ),
    ] {
        let (_, context) = analyzed_with(&lists, &program(variables, ""));
        assert_eq!(codes(&context), [expected.code()], "{variables}");
    }
}

/// REQ-VB-analyzer-078: a list's variable is found before an enumerated
/// value of its name, as any other variable is.
#[spec_test(REQ_VB_analyzer_078)]
fn analyzer_spec_req_vb_078_list_variable_hides_enumerated_value() {
    let (library, _) = analyzed(&format!(
        "TYPE E_State : (Idle, Counter); END_TYPE {}",
        program("r : INT;", "r := Counter;")
    ));

    assert_eq!(list_variables(&library).0, ["GVL_A.Counter"]);
}

/// REQ-VB-analyzer-078: a list's variable is found before a function of its
/// name, so a call statement of the name invokes the list's instance.
#[spec_test(REQ_VB_analyzer_078)]
fn analyzer_spec_req_vb_078_list_instance_hides_function_of_its_name() {
    let (library, _) = analyzed(&format!(
        "FUNCTION Queue : INT VAR_INPUT n : INT; END_VAR Queue := n; END_FUNCTION {}",
        program("r : INT;", "Queue(n := 1);")
    ));

    assert_eq!(list_variables(&library).1, ["GVL_A.Queue"]);
}

/// REQ-VB-analyzer-079: two lists that declare the same names are no error,
/// and each list's name reaches its own.
#[spec_test(REQ_VB_analyzer_079)]
fn analyzer_spec_req_vb_079_declarations_of_ambiguous_name_are_no_error() {
    let (_, context) = analyzed_with(
        &[list("GVL_A"), list("GVL_B")],
        &program(
            "r : INT := GVL_A.Limit; a : ARRAY[0..GVL_B.Limit] OF INT;",
            "r := GVL_A.Counter + GVL_B.Counter;",
        ),
    );

    assert!(codes(&context).is_empty(), "{:?}", context.diagnostics());
}

/// REQ-VB-analyzer-079: the use is P4132 once, whichever stage looks the
/// name up.
#[spec_test(REQ_VB_analyzer_079)]
#[rstest]
#[case::string_length("s : STRING[Limit];", "")]
#[case::array_bound("a : ARRAY[0..Limit] OF INT;", "")]
#[case::bound_expression("a : ARRAY[0..Limit - 1] OF INT;", "")]
#[case::subrange("r : INT(0..Limit);", "")]
#[case::initializer("r : INT := Limit;", "")]
#[case::initializer_expression("r : INT := Limit + 1;", "")]
#[case::read("r : INT;", "r := Counter;")]
#[case::write("r : INT;", "Counter := r;")]
#[case::loop_control("r : INT;", "FOR Counter := 0 TO 3 DO r := 1; END_FOR;")]
#[case::instance("r : INT;", "Queue(n := 1);")]
#[case::instance_element("r : INT;", "Queues[0](n := 1);")]
#[case::receiver("r : INT;", "r := Queue.Clear();")]
#[case::receiver_statement("r : INT;", "Queue.Clear();")]
#[case::receiver_element("r : INT;", "r := Queues[0].Clear();")]
#[case::field("r : INT;", "r := Queue.total;")]
fn analyzer_spec_req_vb_079_use_of_ambiguous_name_is_p4132(
    #[case] variables: &str,
    #[case] body: &str,
) {
    let (_, context) = analyzed_with(&[list("GVL_A"), list("GVL_B")], &program(variables, body));

    assert_eq!(
        codes(&context),
        [Problem::GlobalVariableAmbiguous.code()],
        "{:?}",
        context.diagnostics()
    );
}

/// REQ-VB-analyzer-079: a `VAR_GLOBAL` that no list holds and a list's
/// variable are ambiguous too, and a `VAR_EXTERNAL` still names the former.
#[spec_test(REQ_VB_analyzer_079)]
fn analyzer_spec_req_vb_079_list_and_top_level_global_are_ambiguous() {
    let global = "VAR_GLOBAL Counter : INT; END_VAR ";
    let (_, context) = analyzed_with(
        &[list("GVL_A")],
        &format!("{global}{}", program("r : INT;", "r := Counter;")),
    );
    assert_eq!(codes(&context), [Problem::GlobalVariableAmbiguous.code()]);

    let (library, _) = analyzed(&format!(
        "{global} PROGRAM main VAR_EXTERNAL Counter : INT; END_VAR Counter := 1; END_PROGRAM"
    ));
    assert!(list_variables(&library).0.is_empty());
}

/// A program and the list `GVL_A` of one project, with a library whose
/// `VAR_GLOBAL` declares the names of the list. The function `F_Lib` of the
/// library uses the name too.
fn with_library(conflict: LibraryGlobalConflict) -> (Library, SemanticContext) {
    let options = CompilerOptions {
        policy_library_global_conflict: conflict,
        ..twincat()
    };
    let library_file = FileId::from_string("Lib.st");
    let in_library = parse_program(
        "VAR_GLOBAL Counter : INT; END_VAR
         VAR_GLOBAL CONSTANT Limit : INT := 2; END_VAR
         FUNCTION F_Lib : INT F_Lib := Counter; END_FUNCTION",
        &library_file,
        &options,
    )
    .unwrap();
    let project = parse_program(
        &format!(
            "{TYPES}{}",
            program(
                "r : INT := Limit; a : ARRAY[0..Limit] OF INT;",
                "r := Counter; a[10] := 1;",
            )
        ),
        &FileId::default(),
        &options,
    )
    .unwrap();
    let mut files = LibraryFiles::new();
    files.insert(library_file, "Lib");
    analyze_with_library_files(&[&in_library, &list("GVL_A"), &project], &files, &options).unwrap()
}

/// REQ-VB-analyzer-080: under `project-first` the project's own list is the
/// one its code means, in every stage: `a` has the element 10. The
/// library's function still means the library's variable.
#[spec_test(REQ_VB_analyzer_080)]
fn analyzer_spec_req_vb_080_project_first_takes_declaration_of_references_project() {
    let (library, context) = with_library(LibraryGlobalConflict::ProjectFirst);

    assert!(codes(&context).is_empty(), "{:?}", context.diagnostics());
    assert_eq!(list_variables(&library).0, ["GVL_A.Counter"]);
    assert_eq!(initial_value(&library, "r"), 10);
}

/// REQ-VB-analyzer-080: under `ambiguous` each of the four uses is P4132:
/// two in the declarations, one in the body and one in the library.
#[spec_test(REQ_VB_analyzer_080)]
fn analyzer_spec_req_vb_080_ambiguous_reports_each_use() {
    let (_, context) = with_library(LibraryGlobalConflict::Ambiguous);

    let ambiguous = codes(&context)
        .iter()
        .filter(|code| *code == Problem::GlobalVariableAmbiguous.code())
        .count();
    assert_eq!(ambiguous, 4, "{:?}", context.diagnostics());
}

/// REQ-VB-analyzer-080: neither alternative chooses between two lists of one
/// project.
#[spec_test(REQ_VB_analyzer_080)]
#[rstest]
#[case::ambiguous(LibraryGlobalConflict::Ambiguous)]
#[case::project_first(LibraryGlobalConflict::ProjectFirst)]
fn analyzer_spec_req_vb_080_two_lists_of_one_project_are_ambiguous(
    #[case] conflict: LibraryGlobalConflict,
) {
    let options = CompilerOptions {
        policy_library_global_conflict: conflict,
        ..twincat()
    };
    let source = format!("{TYPES}{}", program("r : INT;", "r := Counter;"));
    let project = parse_program(&source, &FileId::default(), &options).unwrap();

    let (_, context) = analyze(&[&list("GVL_A"), &list("GVL_B"), &project], &options).unwrap();

    assert_eq!(codes(&context), [Problem::GlobalVariableAmbiguous.code()]);
}

/// REQ-VB-analyzer-081: `Limit` in the list `GVL_B` is its own, although
/// `GVL_A` declares it too.
#[spec_test(REQ_VB_analyzer_081)]
fn analyzer_spec_req_vb_081_list_reaches_its_own_constant_first() {
    let own = global_variable_list(
        "GVL_B",
        "VAR_GLOBAL CONSTANT Limit : INT := 3; END_VAR
         VAR_GLOBAL Values : ARRAY[0..Limit] OF INT; Next : INT := Limit + 1; END_VAR",
        &twincat(),
    );

    let (_, context) = analyzed_with(
        &[list("GVL_A"), own.clone()],
        &program("r : INT;", "Values[3] := Next;"),
    );
    assert!(codes(&context).is_empty(), "{:?}", context.diagnostics());
    let (_, context) = analyzed_with(
        &[list("GVL_A"), own],
        &program("r : INT;", "Values[4] := 1;"),
    );
    assert_eq!(codes(&context), [Problem::ArrayIndexOutOfBounds.code()]);

    assert!(matches!(
        context
            .symbols()
            .resolve_variable(&Id::from("Limit"), &scope(&["GVL_B"])),
        Resolution::Variable { decl: found, .. } if found.scope == scope(&["GVL_B"])
    ));
    assert!(matches!(
        context
            .symbols()
            .resolve_variable(&Id::from("Limit"), &ScopeKind::Global),
        Resolution::Ambiguous(_)
    ));
}
