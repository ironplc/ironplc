//! The number each type's values are drawn at
//! (`specs/design/variable-history.md` §2.1).

use std::time::Duration;

use ironplc_container::CharWidth;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_vm_variables::{CurrentValue, History, Point};
use spec_test_macro::spec_test;

use super::{numbers, scans, Strings};
use crate::common::{var_index, variable, with_running};

const PROGRAM: &str = "
TYPE
  Small : INT(-10..10);
  Level : (Low := 1, High := 5);
  Point : STRUCT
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
    s : STRING[10]; ws : WSTRING[10];
    point : Point;
    list : ARRAY[1..3] OF INT;
    timer : TON;
    target : REF_TO INT;
  END_VAR
  timer(IN := b, PT := T#1s);
END_PROGRAM
";

/// For each `(name, slot, number, text)` in `cases`, asserts that the variable
/// `name` has that number and text when its slot holds `slot`: in a recorded
/// scan and as the current value.
fn assert_values(cases: &[(&str, u64, Option<f64>, &str)]) {
    with_running(
        PROGRAM,
        CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
        |container, vm| {
            for (name, slot, number, text) in cases {
                vm.write_variable_raw(var_index(container, name), *slot)
                    .unwrap();
                let variable = variable(container, name);
                let mut history = History::new(container, History::DEFAULT_SCANS).unwrap();
                history.record(vm, 1, Duration::ZERO);

                let points: Vec<Point> = history.changes(&variable, None).collect();
                assert_eq!(
                    points,
                    [Point {
                        scan: 1,
                        number: *number,
                        text: text.to_string(),
                    }],
                    "{name}"
                );
                assert_eq!(
                    history.current(&variable, vm),
                    CurrentValue {
                        number: *number,
                        text: text.to_string(),
                    },
                    "{name}"
                );
            }
        },
    );
}

#[spec_test(REQ_VH_vm_variables_010)]
fn number_when_bool_then_zero_or_one() {
    assert_values(&[("b", 0, Some(0.0), "FALSE"), ("b", 1, Some(1.0), "TRUE")]);
}

#[spec_test(REQ_VH_vm_variables_011)]
fn number_when_integer_or_subrange_then_value() {
    assert_values(&[
        ("si", u64::MAX, Some(-1.0), "-1"),
        ("i", 0x8000, Some(-32768.0), "-32768"),
        ("di", 7, Some(7.0), "7"),
        ("usi", 0xFF, Some(255.0), "255"),
        ("ui", 0xFFFF, Some(65535.0), "65535"),
        ("udi", 0xFFFF_FFFF, Some(4_294_967_295.0), "4294967295"),
        ("small", 3, Some(3.0), "3"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_011)]
fn number_when_beyond_exact_range_then_nearest_and_text_exact() {
    assert_values(&[
        (
            "li",
            9_007_199_254_740_993,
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

#[spec_test(REQ_VH_vm_variables_011)]
fn number_when_bit_string_then_value() {
    assert_values(&[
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

#[spec_test(REQ_VH_vm_variables_012)]
fn number_when_real_then_value() {
    assert_values(&[
        (
            "r",
            u64::from(0.1f32.to_bits()),
            Some(f64::from(0.1f32)),
            "0.1",
        ),
        ("lr", (-2.5f64).to_bits(), Some(-2.5), "-2.5"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_012)]
fn number_when_real_not_finite_then_none() {
    assert_values(&[
        ("r", u64::from(f32::NAN.to_bits()), None, "NaN"),
        ("r", u64::from(f32::INFINITY.to_bits()), None, "inf"),
        ("lr", f64::NAN.to_bits(), None, "NaN"),
        ("lr", f64::NEG_INFINITY.to_bits(), None, "-inf"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_013)]
fn number_when_time_then_milliseconds_with_fraction() {
    assert_values(&[
        ("t", 1_500, Some(1_500.0), "T#1500ms"),
        ("lt", 1_500_250, Some(1.500_25), "LTIME#1.50025ms"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_014)]
fn number_when_enumeration_then_number_of_member() {
    assert_values(&[
        ("level", 1, Some(1.0), "LOW (1)"),
        ("level", 5, Some(5.0), "HIGH (5)"),
        ("level", 3, None, "3"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_015)]
fn number_when_date_then_seconds_since_1970() {
    assert_values(&[
        ("d", 86_400, Some(86_400.0), "D#1970-01-02"),
        ("ld", 86_400, Some(86_400.0), "LDATE#1970-01-02"),
        ("dt1", 86_461, Some(86_461.0), "DT#1970-01-02-00:01:01"),
        ("ldt1", 86_461, Some(86_461.0), "LDT#1970-01-02-00:01:01"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_015)]
fn number_when_date_beyond_last_day_of_calendar_then_none() {
    assert_values(&[
        ("ld", 253_402_300_800, None, "253402300800"),
        ("ldt1", 253_402_300_800, None, "253402300800"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_009)]
fn number_when_time_of_day_then_milliseconds_since_midnight() {
    assert_values(&[
        ("tod1", 3_600_250, Some(3_600_250.0), "TOD#01:00:00.250"),
        ("ltod1", 3_600_250, Some(3_600_250.0), "LTOD#01:00:00.250"),
        // An hour past midnight, after a sum passed it.
        ("tod1", 90_000_000, Some(3_600_000.0), "TOD#01:00:00"),
    ]);
}

#[spec_test(REQ_VH_vm_variables_016)]
fn number_when_string_then_stands_for_content() {
    assert_values(&[("s", 0, Some(0.0), "''"), ("ws", 0, Some(0.0), "\"\"")]);
}

#[spec_test(REQ_VH_vm_variables_016)]
fn number_when_wide_string_has_no_value_then_still_stands_for_content() {
    let mut strings = Strings::new(1, 10, CharWidth::Wide);
    let mut history = History::new(&strings.container, scans(5)).unwrap();
    strings.record(&mut history, 1);
    // A surrogate that is not part of a pair.
    strings.assign(0, &[0x00, 0xD8]);
    strings.record(&mut history, 2);

    assert_eq!(
        history
            .changes(&variable(&strings.container, "s0"), Some(1))
            .collect::<Vec<_>>(),
        [Point {
            scan: 2,
            number: Some(1.0),
            text: "\"$D800\"".into(),
        }]
    );
}

#[spec_test(REQ_VH_vm_variables_017)]
fn number_when_type_cannot_be_read_then_none_and_no_history() {
    with_running(
        PROGRAM,
        CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
        |container, vm| {
            let mut history = History::new(container, scans(5)).unwrap();
            history.record(vm, 1, Duration::ZERO);
            for name in ["point", "list", "timer", "target"] {
                let variable = variable(container, name);
                assert_eq!(history.changes(&variable, None).count(), 0, "{name}");
                assert_eq!(history.current(&variable, vm).number, None, "{name}");
            }
        },
    );
}

#[spec_test(REQ_VH_vm_variables_018)]
fn number_when_strings_change_then_order_first_seen_for_each_variable() {
    let mut strings = Strings::new(2, 10, CharWidth::Narrow);
    let mut history = History::new(&strings.container, scans(10)).unwrap();
    let contents = [("run", "x"), ("stop", "x"), ("run", "stop"), ("wait", "x")];
    for (scan, (first, second)) in (1..).zip(contents) {
        strings.assign(0, first.as_bytes());
        strings.assign(1, second.as_bytes());
        strings.record(&mut history, scan);
    }

    assert_eq!(
        numbers(&history, &strings.container, "s0", None),
        [(1, 0.0), (2, 1.0), (3, 0.0), (4, 2.0)]
    );
    assert_eq!(
        numbers(&history, &strings.container, "s1", None),
        [(1, 0.0), (3, 1.0), (4, 0.0)]
    );
}

#[spec_test(REQ_VH_vm_variables_019)]
fn number_when_no_recorded_scan_holds_content_then_forgotten() {
    let mut strings = Strings::new(1, 10, CharWidth::Narrow);
    let mut history = History::new(&strings.container, scans(2)).unwrap();
    // At scan 3 the content is in the oldest recorded scan, scan 1, so it
    // keeps its number. At scan 6 the recorded scans are 4 and 5.
    for (scan, content) in (1..).zip(["a", "b", "a", "b", "b", "a"]) {
        strings.assign(0, content.as_bytes());
        strings.record(&mut history, scan);
        let expected = [0.0, 1.0, 0.0, 1.0, 1.0, 2.0][scan as usize - 1];
        assert_eq!(
            history
                .current(&variable(&strings.container, "s0"), &strings.storage)
                .number,
            Some(expected),
            "scan {scan}"
        );
    }
    assert_eq!(
        numbers(&history, &strings.container, "s0", None),
        [(5, 1.0), (6, 2.0)]
    );
}
