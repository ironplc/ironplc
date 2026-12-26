//! Time-of-day and date-and-time literals that leave out the seconds
//! (`--allow-time-of-day-without-seconds`), such as `TOD#12:30` and
//! `DT#2000-01-01-00:00`.

use super::common::*;

fn options(allow: bool) -> CompilerOptions {
    CompilerOptions {
        allow_time_of_day_without_seconds: allow,
        ..CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3)
    }
}

/// Parses `declaration` as the only variable of a program and returns its
/// initial value.
fn initial_value(declaration: &str) -> ConstantKind {
    let program = format!("PROGRAM main\nVAR\n{declaration}\nEND_VAR\nEND_PROGRAM");
    let lib = parse_program(&program, &FileId::default(), &options(true))
        .unwrap_or_else(|e| panic!("{declaration}: {e:?}"));
    let prog = cast!(&lib.elements[0], LibraryElementKind::ProgramDeclaration);
    let init = cast!(
        &prog.variables[0].initializer,
        InitialValueAssignmentKind::Simple
    );
    init.initial_value.clone().unwrap()
}

#[rstest]
#[case::time_of_day("t : TIME_OF_DAY := TIME_OF_DAY#12:30;")]
#[case::tod("t : TOD := tod#12:30;")]
#[case::ltime_of_day("t : LTIME_OF_DAY := LTIME_OF_DAY#12:30;")]
#[case::ltod("t : LTOD := LTOD#12:30;")]
fn parse_program_when_time_of_day_without_seconds_then_seconds_are_zero(#[case] declaration: &str) {
    let constant = initial_value(declaration);
    let literal = cast!(constant, ConstantKind::TimeOfDay);
    assert_eq!(
        literal
            .stored_count(dsl::temporal_storage::TemporalPolicies::default())
            .count,
        45_000_000
    );
}

#[rstest]
#[case::date_and_time("d : DATE_AND_TIME := DATE_AND_TIME#2000-01-01-13:54;")]
#[case::dt("d : DT := DT#2000-01-01-13:54;")]
#[case::ldate_and_time("d : LDATE_AND_TIME := LDATE_AND_TIME#2000-01-01-13:54;")]
#[case::ldt("d : LDT := LDT#2000-01-01-13:54;")]
fn parse_program_when_date_and_time_without_seconds_then_seconds_are_zero(
    #[case] declaration: &str,
) {
    let constant = initial_value(declaration);
    let literal = cast!(constant, ConstantKind::DateAndTime);
    assert_eq!(literal.hmsm(), (13, 54, 0, 0));
}

#[rstest]
#[case::tod("t : TOD := TOD#12:30;")]
#[case::dt("d : DT := DT#2000-01-01-00:00;")]
fn parse_program_when_seconds_left_out_and_flag_off_then_p0014(#[case] declaration: &str) {
    let program = format!("PROGRAM main\nVAR\n{declaration}\nEND_VAR\nEND_PROGRAM");
    let result = parse_program(&program, &FileId::default(), &options(false));
    assert_eq!("P0014", result.unwrap_err().code);
}

/// A literal without seconds in the branches of a CASE, where the colons of
/// a literal must not be read as the colon that ends a label, also when
/// semicolons are left out (`--allow-missing-semicolon`).
#[test]
fn parse_program_when_case_branch_has_literal_without_seconds_then_branches_kept() {
    let program = "FUNCTION_BLOCK main
VAR
    t : TOD;
    d : DT;
    x : INT;
END_VAR
CASE x OF
    1: t := TOD#12:30;
    2: IF t >= TOD#12:30 THEN x := 2; END_IF
    3: d := DT#2000-01-01-00:00;
END_CASE
END_FUNCTION_BLOCK";
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);
    let lib = parse_program(program, &FileId::default(), &options).unwrap();
    let case = extract_case(&lib);
    let lengths: Vec<usize> = case
        .statement_groups
        .iter()
        .map(|g| g.statements.len())
        .collect();
    assert_eq!(vec![1, 1, 1], lengths);
}
