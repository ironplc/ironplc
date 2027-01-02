//! The number each type's values are drawn at
//! (`specs/design/variable-history.md` §2.1).

use std::time::Duration;

use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_vm_variables::{History, ScanNumber};
use spec_test_macro::spec_test;

use crate::common::{var_index, variable, with_running};

const PROGRAM: &str = "
TYPE
  Small : INT(-10..10);
  Level : (Low := 1, High := 5);
  Position : STRUCT
    x : INT;
  END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    b : BOOL;
    si : SINT; i : INT; di : DINT; li : LINT;
    usi : USINT; ui : UINT; udi : UDINT; uli : ULINT;
    bt : BYTE; w : WORD; dw : DWORD; lw : LWORD;
    small : Small;
    r : REAL; lr : LREAL;
    t : TIME; lt : LTIME;
    level : Level;
    d : DATE; ld : LDATE; dt1 : DATE_AND_TIME; ldt1 : LDT;
    tod1 : TIME_OF_DAY; ltod1 : LTOD;
    place : Position;
    list : ARRAY[1..3] OF INT;
    timer : TON;
    target : REF_TO INT;
  END_VAR
  timer(IN := b, PT := T#1s);
END_PROGRAM
";

/// The number and the text of the point that a history of [`PROGRAM`] has for
/// the variable `name` when its slot holds `slot`.
fn recorded(name: &str, slot: u64) -> Vec<(Option<f64>, String)> {
    let mut recorded = Vec::new();
    with_running(
        PROGRAM,
        CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
        |container, vm| {
            vm.write_variable_raw(var_index(container, name), slot)
                .unwrap();
            let mut history = History::new(container, History::DEFAULT_SCANS).unwrap();
            history.record(vm, ScanNumber::new(1), Duration::ZERO);
            recorded.extend(
                history
                    .changes(&variable(container, name), None)
                    .map(|point| (point.number.map(|number| number.get()), point.text)),
            );
        },
    );
    recorded
}

/// Asserts for each `(name, slot, number, text)` in `cases` that the variable
/// `name` has that number and text when its slot holds `slot`.
fn assert_numbers(cases: &[(&str, u64, Option<f64>, &str)]) {
    for (name, slot, number, text) in cases {
        assert_eq!(
            recorded(name, *slot),
            [(*number, text.to_string())],
            "{name} holding {slot}"
        );
    }
}

#[spec_test(REQ_VH_vm_variables_010)]
fn number_when_bool_then_zero_or_one() {
    assert_numbers(&[("b", 0, Some(0.0), "FALSE"), ("b", 1, Some(1.0), "TRUE")]);
}

#[spec_test(REQ_VH_vm_variables_011)]
fn number_when_integer_subrange_or_bit_string_then_value() {
    assert_numbers(&[
        ("si", u64::MAX, Some(-1.0), "-1"),
        ("i", 0x8000, Some(-32768.0), "-32768"),
        ("di", 7, Some(7.0), "7"),
        ("usi", 0xFF, Some(255.0), "255"),
        ("ui", 0xFFFF, Some(65535.0), "65535"),
        ("udi", 0xFFFF_FFFF, Some(4_294_967_295.0), "4294967295"),
        ("small", 3, Some(3.0), "3"),
        ("bt", 0xFF, Some(255.0), "16#FF"),
        ("w", 0x0100, Some(256.0), "16#0100"),
        ("dw", 1, Some(1.0), "16#00000001"),
        (
            "lw",
            1 << 40,
            Some(1_099_511_627_776.0),
            "16#0000010000000000",
        ),
    ]);
}

/// The number is the nearest one, the text is exact.
#[spec_test(REQ_VH_vm_variables_011)]
fn number_when_integer_beyond_exact_range_then_nearest() {
    let above_2_to_53 = 9_007_199_254_740_993;
    assert_numbers(&[
        (
            "li",
            above_2_to_53,
            Some(9_007_199_254_740_992.0),
            "9007199254740993",
        ),
        (
            "uli",
            u64::MAX,
            Some(18_446_744_073_709_551_616.0),
            "18446744073709551615",
        ),
    ]);
}

#[spec_test(REQ_VH_vm_variables_012)]
fn number_when_real_then_value_if_finite() {
    let tenth = 0.1f32;
    assert_numbers(&[
        ("r", tenth.to_bits().into(), Some(tenth.into()), "0.1"),
        ("r", f32::NAN.to_bits().into(), None, "NaN"),
        ("r", f32::INFINITY.to_bits().into(), None, "inf"),
        ("lr", (-2.5f64).to_bits(), Some(-2.5), "-2.5"),
        ("lr", f64::NAN.to_bits(), None, "NaN"),
        ("lr", f64::NEG_INFINITY.to_bits(), None, "-inf"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_013)]
fn number_when_time_then_milliseconds_with_fraction() {
    assert_numbers(&[
        ("t", 1_500, Some(1_500.0), "T#1500ms"),
        ("lt", 1_500_250, Some(1.500_25), "LTIME#1.50025ms"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_014)]
fn number_when_enumeration_then_that_of_member() {
    assert_numbers(&[
        ("level", 1, Some(1.0), "LOW (1)"),
        ("level", 5, Some(5.0), "HIGH (5)"),
        ("level", 3, None, "3"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_015)]
fn number_when_date_then_seconds_since_1970() {
    let day_after_calendar_ends = 253_402_300_800;
    assert_numbers(&[
        ("d", 86_400, Some(86_400.0), "D#1970-01-02"),
        ("ld", 86_400, Some(86_400.0), "LDATE#1970-01-02"),
        ("ld", day_after_calendar_ends, None, "253402300800"),
        ("dt1", 86_461, Some(86_461.0), "DT#1970-01-02-00:01:01"),
        ("ldt1", 86_461, Some(86_461.0), "LDT#1970-01-02-00:01:01"),
        ("ldt1", day_after_calendar_ends, None, "253402300800"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_009)]
fn number_when_time_of_day_then_milliseconds_since_midnight() {
    let one_o_clock_the_next_day = 90_000_000;
    assert_numbers(&[
        ("tod1", 3_600_250, Some(3_600_250.0), "TOD#01:00:00.250"),
        (
            "tod1",
            one_o_clock_the_next_day,
            Some(3_600_000.0),
            "TOD#01:00:00",
        ),
        ("ltod1", 3_600_250, Some(3_600_250.0), "LTOD#01:00:00.250"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_017)]
fn changes_when_type_cannot_be_read_then_no_history() {
    for name in ["place", "list", "timer", "target"] {
        assert_eq!(recorded(name, 0), [], "{name}");
    }
}
