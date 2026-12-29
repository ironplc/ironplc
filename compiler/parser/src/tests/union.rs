//! `UNION ... END_UNION` type declarations (`--allow-union`): a structure
//! declaration whose members overlap.

use super::common::*;
use spec_test_macro::spec_test;

const UNION_TYPE: &str = "TYPE U :
UNION
    i : INT;
    r : REAL;
END_UNION;
END_TYPE";

fn declaration(library: &Library) -> &dsl::common::StructureDeclaration {
    let element = library.elements.first().unwrap();
    let data_type = cast!(element, LibraryElementKind::DataTypeDeclaration);
    cast!(data_type, DataTypeDeclarationKind::Structure)
}

#[spec_test(REQ_UN_parser_001)]
#[test]
fn parse_when_union_then_structure_with_overlapping_layout() {
    let library = parse_program(UNION_TYPE, &FileId::default(), &opts_with_union()).unwrap();

    let decl = declaration(&library);
    assert_eq!(decl.type_name, TypeName::from("U"));
    assert_eq!(decl.layout, MemberLayout::Overlapping);
    let names: Vec<String> = decl.elements.iter().map(|e| e.name.to_string()).collect();
    assert_eq!(names, vec!["i", "r"]);
}

#[spec_test(REQ_UN_parser_001)]
#[test]
fn parse_when_struct_then_structure_with_sequential_layout() {
    let source = "TYPE S : STRUCT i : INT; END_STRUCT; END_TYPE";
    let library = parse_program(source, &FileId::default(), &opts_with_union()).unwrap();

    assert_eq!(declaration(&library).layout, MemberLayout::Sequential);
}

#[spec_test(REQ_UN_parser_002)]
#[test]
fn parse_when_union_without_flag_then_error() {
    let result = parse_program(UNION_TYPE, &FileId::default(), &CompilerOptions::default());

    assert!(result.is_err());
}

#[spec_test(REQ_UN_parser_004)]
#[test]
fn parse_when_twincat_union_without_semicolon_after_end_union_then_ok() {
    // TwinCAT writes `END_UNION` directly before `END_TYPE`.
    let source = "TYPE U :
UNION
    i : INT;
END_UNION
END_TYPE";
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);

    let library = parse_program(source, &FileId::default(), &options).unwrap();

    assert_eq!(declaration(&library).layout, MemberLayout::Overlapping);
}

#[spec_test(REQ_UN_parser_002)]
#[test]
fn parse_when_union_without_flag_then_union_and_end_union_are_identifiers() {
    let source = "PROGRAM main
VAR
    union : INT;
    end_union : INT;
END_VAR
union := end_union + 1;
END_PROGRAM";

    let result = parse_program(source, &FileId::default(), &CompilerOptions::default());

    assert!(result.is_ok(), "{:?}", result.err());
}

#[spec_test(REQ_UN_parser_004)]
#[test]
fn parse_when_missing_semicolon_allowed_and_union_not_then_end_union_identifier_gets_no_semicolon()
{
    // Inserting statement terminators runs before keyword demotion, so
    // `END_UNION` must end a statement only when it is a keyword.
    let source = "PROGRAM main
VAR
    end_union : INT;
    x : INT;
END_VAR
x := end_union + 1;
END_PROGRAM";
    let options = CompilerOptions {
        allow_missing_semicolon: true,
        ..CompilerOptions::default()
    };

    let result = parse_program(source, &FileId::default(), &options);

    assert!(result.is_ok(), "{:?}", result.err());
}

#[spec_test(REQ_UN_parser_003)]
#[test]
fn from_dialect_when_codesys_or_twincat_then_only_they_allow_union() {
    let allowing: Vec<Dialect> = Dialect::ALL
        .iter()
        .copied()
        .filter(|dialect| CompilerOptions::from_dialect(*dialect).allow_union)
        .collect();

    assert_eq!(allowing, vec![Dialect::Codesys, Dialect::TwinCat]);
}
