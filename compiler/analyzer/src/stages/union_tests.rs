//! A `UNION` (`--allow-union`) is a type: its members are named and typed
//! as a structure's are, and they share one storage
//! (specs/design/union-types.md).

use crate::stages::analyze;
use crate::test_helpers::diagnostic_codes;
use ironplc_dsl::common::TypeName;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::CompilerOptions;
use ironplc_parser::parse_program;
use ironplc_problems::Problem;
use spec_test_macro::spec_test;

const UNION_TYPES: &str = "
TYPE
    U_Value :
    UNION
        i : INT;
        r : REAL;
    END_UNION;
    S_Holder :
    STRUCT
        value : U_Value;
        values : ARRAY[0..1] OF U_Value;
    END_STRUCT;
END_TYPE
";

fn union() -> CompilerOptions {
    CompilerOptions {
        allow_union: true,
        ..CompilerOptions::default()
    }
}

/// The codes of the problems analyzing the union types and `program` reports.
fn analysis_codes(program: &str) -> Vec<String> {
    let source = format!("{UNION_TYPES}{program}");
    let library = parse_program(&source, &FileId::default(), &union()).unwrap();
    let diagnostics = match analyze(&[&library], &union()) {
        Ok((_, context)) => context.diagnostics().to_vec(),
        Err(diagnostics) => diagnostics,
    };
    diagnostic_codes(&diagnostics)
        .into_iter()
        .map(String::from)
        .collect()
}

fn code(problem: Problem) -> String {
    problem.code().to_string()
}

#[spec_test(REQ_UN_analyzer_001)]
#[test]
fn analyze_when_union_variable_field_and_array_element_then_ok() {
    let codes = analysis_codes(
        "
PROGRAM main
VAR
    u : U_Value;
    s : S_Holder;
    a : ARRAY[0..2] OF U_Value;
    i : INT;
    r : REAL;
END_VAR
u.i := 1;
r := u.r;
s.value.r := r;
i := s.values[1].i;
a[2].i := i;
END_PROGRAM",
    );

    assert!(codes.is_empty(), "{codes:?}");
}

#[spec_test(REQ_UN_analyzer_001)]
#[test]
fn analyze_when_union_member_read_as_other_type_then_member_type_applies() {
    // `u.r` is a REAL, which does not convert implicitly to an INT.
    let codes = analysis_codes(
        "
PROGRAM main
VAR
    u : U_Value;
    i : INT;
END_VAR
i := u.r;
END_PROGRAM",
    );

    assert_eq!(codes, vec![code(Problem::AssignmentTypeMismatch)]);
}

#[spec_test(REQ_UN_analyzer_002)]
#[test]
fn analyze_when_union_member_not_declared_then_p4084() {
    let codes = analysis_codes(
        "
PROGRAM main
VAR
    u : U_Value;
END_VAR
u.missing := 1;
END_PROGRAM",
    );

    assert_eq!(codes, vec![code(Problem::FieldNotFound)]);
}

#[spec_test(REQ_UN_analyzer_003)]
#[test]
fn analyze_when_union_member_names_duplicated_then_p2001() {
    let codes = analysis_codes(
        "
TYPE
    U_Twice :
    UNION
        i : INT;
        I : REAL;
    END_UNION;
END_TYPE",
    );

    assert_eq!(codes, vec![code(Problem::StructureDuplicatedElement)]);
}

#[spec_test(REQ_UN_analyzer_004)]
#[test]
fn analyze_when_constant_union_without_value_then_p4008() {
    let codes = analysis_codes(
        "
PROGRAM main
VAR CONSTANT
    c : U_Value;
END_VAR
END_PROGRAM",
    );

    assert_eq!(codes, vec![code(Problem::ConstantMustHaveInitializer)]);
}

#[spec_test(REQ_UN_analyzer_004)]
#[test]
fn analyze_when_constant_union_initializes_one_member_then_ok() {
    let codes = analysis_codes(
        "
PROGRAM main
VAR CONSTANT
    c : U_Value := (i := 1);
END_VAR
END_PROGRAM",
    );

    assert!(codes.is_empty(), "{codes:?}");
}

#[spec_test(REQ_UN_analyzer_004)]
#[test]
fn analyze_when_constant_union_one_member_has_default_then_ok() {
    let codes = analysis_codes(
        "
TYPE
    U_Default :
    UNION
        i : INT := 1;
        r : REAL;
    END_UNION;
END_TYPE
PROGRAM main
VAR CONSTANT
    c : U_Default;
END_VAR
END_PROGRAM",
    );

    assert!(codes.is_empty(), "{codes:?}");
}

#[spec_test(REQ_UN_analyzer_005)]
#[test]
fn analyze_when_union_then_storage_of_largest_member() {
    let source = format!(
        "{UNION_TYPES}
TYPE
    U_Wide :
    UNION
        i : INT;
        pair : ARRAY[0..1] OF LREAL;
    END_UNION;
    S_Wide :
    STRUCT
        i : INT;
        pair : ARRAY[0..1] OF LREAL;
    END_STRUCT;
END_TYPE"
    );
    let library = parse_program(&source, &FileId::default(), &union()).unwrap();
    let (_, context) = analyze(&[&library], &union()).unwrap();
    let slots = |name: &str| {
        let attrs = context.types().get(&TypeName::from(name)).unwrap();
        attrs
            .representation
            .slot_count(ironplc_container::DEFAULT_STRING_MAX_LENGTH)
            .unwrap()
    };

    assert_eq!(slots("U_Wide"), 2);
    assert_eq!(slots("S_Wide"), 3);
}
