//! A library prefix before a type name (`BROTLib.E_Blink`), where a type is
//! referenced. Whether the prefix names the right library is the analyzer's
//! check; these tests pin where the parser records it.

use crate::options::{CompilerOptions, Dialect};
use crate::parse_program;
use dsl::common::*;
use dsl::core::FileId;
use dsl::visitor::Visitor;
use rstest::rstest;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

fn parse(source: &str) -> Result<Library, dsl::diagnostic::Diagnostic> {
    parse_program(source, &FileId::default(), &twincat())
}

/// Every type name written with a prefix, as `(prefix, name)`.
fn prefixed_type_names(library: &Library) -> Vec<(String, String)> {
    struct Collect(Vec<(String, String)>);
    impl Visitor<()> for Collect {
        type Value = ();
        fn visit_type_name(&mut self, node: &TypeName) -> Result<(), ()> {
            if let Some(prefix) = &node.qualifier {
                self.0.push((
                    prefix.original().to_string(),
                    node.id.original().to_string(),
                ));
            }
            node.recurse_visit(self)
        }
    }
    let mut collect = Collect(vec![]);
    collect.walk(library).unwrap();
    collect.0
}

#[rstest]
#[case::variable_type("PROGRAM main VAR x : BROTLib.E_Blink; END_VAR END_PROGRAM", "E_Blink")]
#[case::call_style_initializer(
    "PROGRAM main VAR t : BROTLib.FB_Timer(PT := T#1S); END_VAR END_PROGRAM",
    "FB_Timer"
)]
#[case::structure_initializer(
    "PROGRAM main VAR s : BROTLib.ST_Pos := (x := 1); END_VAR END_PROGRAM",
    "ST_Pos"
)]
#[case::array_element(
    "PROGRAM main VAR a : ARRAY[1..2] OF BROTLib.E_Blink; END_VAR END_PROGRAM",
    "E_Blink"
)]
#[case::pointer_target(
    "PROGRAM main VAR p : POINTER TO BROTLib.E_Blink; END_VAR END_PROGRAM",
    "E_Blink"
)]
#[case::reference_target(
    "PROGRAM main VAR r : REFERENCE TO BROTLib.E_Blink; END_VAR END_PROGRAM",
    "E_Blink"
)]
#[case::global("VAR_GLOBAL log : BROTLib.FB_EventLog; END_VAR", "FB_EventLog")]
#[case::return_type("FUNCTION F : BROTLib.E_Blink F := off; END_FUNCTION", "E_Blink")]
#[case::structure_field("TYPE S : STRUCT b : BROTLib.E_Blink; END_STRUCT; END_TYPE", "E_Blink")]
#[case::type_alias_base("TYPE E_Alias : BROTLib.E_Blink; END_TYPE", "E_Blink")]
#[case::extends(
    "FUNCTION_BLOCK FB_A EXTENDS BROTLib.FB_Base END_FUNCTION_BLOCK",
    "FB_Base"
)]
#[case::implements(
    "FUNCTION_BLOCK FB_A IMPLEMENTS I_Local, BROTLib.I_Comm END_FUNCTION_BLOCK",
    "I_Comm"
)]
#[case::interface_extends("INTERFACE I_A EXTENDS BROTLib.I_Comm END_INTERFACE", "I_Comm")]
#[case::dotted_initial_value(
    "PROGRAM main VAR e : E_Blink := BROTLib.E_Blink.slow; END_VAR END_PROGRAM",
    "E_Blink"
)]
#[case::dotted_case_label(
    "PROGRAM main VAR e : E_Blink; END_VAR CASE e OF BROTLib.E_Blink.slow: ; END_CASE; END_PROGRAM",
    "E_Blink"
)]
fn parse_when_referenced_type_has_library_prefix_then_type_name_records_prefix(
    #[case] source: &str,
    #[case] name: &str,
) {
    let library = parse(source).unwrap_or_else(|d| panic!("Parse failed: {d:?}"));

    assert_eq!(
        prefixed_type_names(&library),
        [("BROTLib".to_string(), name.to_string())]
    );
}

#[test]
fn parse_when_dotted_value_has_prefix_then_value_is_dotted_with_prefixed_type() {
    let library = parse(
        "PROGRAM main VAR e : E_Blink; END_VAR CASE e OF BROTLib.E_Blink.slow: ; END_CASE; END_PROGRAM",
    )
    .unwrap();

    struct Find(Vec<EnumeratedValue>);
    impl Visitor<()> for Find {
        type Value = ();
        fn visit_enumerated_value(&mut self, node: &EnumeratedValue) -> Result<(), ()> {
            self.0.push(node.clone());
            Ok(())
        }
    }
    let mut find = Find(vec![]);
    find.walk(&library).unwrap();

    let [value] = find.0.as_slice() else {
        panic!("expected one enumerated value, got {:?}", find.0);
    };
    assert!(value.dotted);
    assert_eq!(value.value.original(), "slow");
    let type_name = value.type_name.as_ref().unwrap();
    assert_eq!(type_name.qualifier.as_ref().unwrap().original(), "BROTLib");
    assert_eq!(type_name.id.original(), "E_Blink");
}

// The prefix equals nothing in lookup: a prefixed name equals the bare name.
#[test]
fn type_name_when_prefixed_then_equals_unprefixed_name() {
    let prefixed = TypeName::qualified(
        dsl::core::Id::from("BROTLib"),
        dsl::core::Id::from("E_Blink"),
    );
    assert_eq!(prefixed, TypeName::from("E_Blink"));
}

// A declaration names a type of its own, so its name takes no prefix.
#[rstest]
#[case::enumeration("TYPE BROTLib.E_Blink : (off, slow); END_TYPE")]
#[case::alias("TYPE BROTLib.T_Count : INT; END_TYPE")]
#[case::structure("TYPE BROTLib.ST_Pos : STRUCT x : INT; END_STRUCT; END_TYPE")]
#[case::array("TYPE BROTLib.T_Arr : ARRAY[1..2] OF INT; END_TYPE")]
#[case::function_block("FUNCTION_BLOCK BROTLib.FB_A END_FUNCTION_BLOCK")]
fn parse_when_declared_type_name_has_prefix_then_syntax_error(#[case] source: &str) {
    // Without the prefix the source parses, so the error is about the prefix.
    parse(&source.replace("BROTLib.", "")).unwrap();

    assert_eq!(parse(source).unwrap_err().code, "P0002");
}

// No real target is known to write two prefixes, so the prefix is one name.
#[rstest]
#[case::variable_type("PROGRAM main VAR x : A.BROTLib.E_Blink; END_VAR END_PROGRAM")]
#[case::dotted_case_label(
    "PROGRAM main VAR e : E_Blink; END_VAR CASE e OF A.BROTLib.E_Blink.slow: ; END_CASE; END_PROGRAM"
)]
fn parse_when_type_name_has_two_prefixes_then_syntax_error(#[case] source: &str) {
    parse(&source.replace("A.", "")).unwrap();

    assert_eq!(parse(source).unwrap_err().code, "P0002");
}
