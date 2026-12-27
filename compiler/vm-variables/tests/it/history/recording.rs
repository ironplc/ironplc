//! Which scans and which changes a history has.

use std::time::Duration;

use ironplc_container::debug_format::{VariableRenderer, VALUE_INVALID, VALUE_UNAVAILABLE};
use ironplc_container::{CharWidth, Container, ContainerBuilder};
use ironplc_vm::VmBuffers;
use ironplc_vm_variables::{AccessError, CurrentValue, History, Point, RecordedScan, Variables};
use spec_test_macro::spec_test;

use super::{dints, numbers, recorded, scans, texts, Strings};
use crate::common::{compile, start, storage, var_index, variable};
use crate::instances;

/// At the end of scan `n`, `count` is `n`, `half` is `n / 2` and `still` is 5.
const PROGRAM: &str = "
PROGRAM main
  VAR
    count : INT;
    half : INT;
    still : INT := 5;
    odd : BOOL;
    label : STRING[10];
    level : REAL;
    elapsed : TIME;
    timer : TON;
  END_VAR
  count := count + 1;
  half := count / 2;
  odd := count MOD 2 = 1;
  level := INT_TO_REAL(count) / 4.0;
  elapsed := elapsed + T#50ms;
  IF odd THEN
    label := 'it$'s odd';
  ELSE
    label := '';
  END_IF;
  timer(IN := odd, PT := T#1s);
END_PROGRAM
";

/// Runs `container` for `count` scans of 100 ms, with a history that keeps
/// `keep` of them.
fn history_after(container: &Container, count: u64, keep: usize) -> History {
    let mut history = History::new(container, scans(keep)).unwrap();
    let mut bufs = VmBuffers::from_container(container);
    let mut vm = start(container, &mut bufs);
    for scan in 1..=count {
        let program_time = Duration::from_millis(100 * scan);
        vm.run_round(program_time).unwrap();
        history.record(&*vm, scan, program_time);
    }
    history
}

#[spec_test(REQ_VH_vm_variables_001)]
fn changes_when_variable_listed_then_has_history() {
    let container = compile(instances::PROGRAM);
    let history = history_after(&container, 1, 10);
    let vars = Variables::new(&container).unwrap();

    let without: Vec<&str> = vars
        .iter()
        .filter(|variable| history.changes(variable, None).next().is_none())
        .map(|variable| variable.name())
        .collect();
    assert_eq!(vars.iter().count(), 6);
    assert_eq!(without, Vec::<&str>::new());
}

#[spec_test(REQ_VH_vm_variables_001)]
fn changes_when_variable_not_listed_then_no_history() {
    let container = compile(instances::PROGRAM);
    let two = instances::two_instances(&container);
    let vars = Variables::new(&two).unwrap();
    // The split changes only the debug names and the task table, so the
    // storage of the compiled container is that of the split one.
    let bufs = VmBuffers::from_container(&container);
    let mut history = History::new(&two, scans(10)).unwrap();
    history.record(&bufs, 1, Duration::ZERO);

    // `iter` lists the first `Eye` only, which is the first instance's.
    let first = vars.find_in(0, "Eye").unwrap();
    let second = vars.find_in(1, "Eye").unwrap();
    assert_eq!(history.changes(&first, None).count(), 1);
    assert_eq!(history.changes(&second, None).count(), 0);
}

#[spec_test(REQ_VH_vm_variables_002)]
fn changes_when_no_after_then_oldest_scan_and_each_change() {
    let container = compile(PROGRAM);
    let history = history_after(&container, 6, 10);

    assert_eq!(
        numbers(&history, &container, "half", None),
        [(1, 0.0), (2, 1.0), (4, 2.0), (6, 3.0)]
    );
    assert_eq!(
        numbers(&history, &container, "count", None),
        [(1, 1.0), (2, 2.0), (3, 3.0), (4, 4.0), (5, 5.0), (6, 6.0)]
    );
    assert_eq!(numbers(&history, &container, "still", None), [(1, 5.0)]);
}

#[spec_test(REQ_VH_vm_variables_002)]
fn changes_when_slots_differ_but_value_does_not_then_no_point() {
    let container = compile(PROGRAM);
    let mut history = History::new(&container, scans(10)).unwrap();
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    let slot = var_index(&container, "level");
    // Two that are not a number, then a number.
    for (scan, bits) in [(1, 0x7FC0_0000), (2, 0x7FC0_0001), (3, 0)] {
        vm.write_variable_raw(slot, bits).unwrap();
        history.record(&*vm, scan, Duration::ZERO);
    }

    assert_eq!(
        texts(history.changes(&variable(&container, "level"), None)),
        [(1, "NaN".to_string()), (3, "0".to_string())]
    );
}

#[spec_test(REQ_VH_vm_variables_003)]
fn changes_when_any_type_then_text_is_that_of_renderer() {
    let container = compile(PROGRAM);
    let renderer = VariableRenderer::new(&container);
    let mut history = History::new(&container, scans(10)).unwrap();
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    let changing = ["count", "odd", "label", "level", "elapsed"];
    for scan in 1..=3 {
        vm.run_round(Duration::from_millis(100 * scan)).unwrap();
        history.record(&*vm, scan, Duration::ZERO);
        for name in changing {
            let index = var_index(&container, name);
            let raw = vm.read_variable_raw(index).unwrap();
            let expected = renderer.render(index.raw(), raw, vm.data_region()).text;
            assert_eq!(
                texts(history.changes(&variable(&container, name), Some(scan - 1))),
                [(scan, expected)],
                "{name}"
            );
        }
    }
}

#[spec_test(REQ_VH_vm_variables_003)]
fn changes_when_read_then_point_has_scan_number_and_text() {
    let container = compile(PROGRAM);
    let history = history_after(&container, 2, 10);

    let points: Vec<Point> = history
        .changes(&variable(&container, "elapsed"), None)
        .collect();
    assert_eq!(
        points,
        [
            Point {
                scan: 1,
                number: Some(50.0),
                text: "T#50ms".into()
            },
            Point {
                scan: 2,
                number: Some(100.0),
                text: "T#100ms".into()
            },
        ]
    );
}

#[spec_test(REQ_VH_vm_variables_004)]
fn changes_when_after_recorded_scan_then_only_later_points() {
    let container = compile(PROGRAM);
    let history = history_after(&container, 6, 10);

    assert_eq!(
        numbers(&history, &container, "half", Some(3)),
        [(4, 2.0), (6, 3.0)]
    );
    assert_eq!(numbers(&history, &container, "half", Some(4)), [(6, 3.0)]);
    assert_eq!(numbers(&history, &container, "half", Some(6)), []);
    assert_eq!(numbers(&history, &container, "half", Some(99)), []);
    assert_eq!(numbers(&history, &container, "still", Some(1)), []);
}

#[spec_test(REQ_VH_vm_variables_004)]
fn changes_when_oldest_scan_later_than_after_then_every_point() {
    let container = compile(PROGRAM);
    // Scans 5 to 7 are left of the 7.
    let history = history_after(&container, 7, 3);

    for after in [Some(2), Some(4), None] {
        assert_eq!(
            numbers(&history, &container, "half", after),
            [(5, 2.0), (6, 3.0)]
        );
        assert_eq!(numbers(&history, &container, "still", after), [(5, 5.0)]);
    }
    assert_eq!(numbers(&history, &container, "still", Some(5)), []);
}

#[spec_test(REQ_VH_vm_variables_005)]
fn record_when_vm_runs_then_changes_nothing_in_it() {
    let container = compile(PROGRAM);
    let mut history = History::new(&container, scans(2)).unwrap();
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    for scan in 1..=5 {
        vm.run_round(Duration::from_millis(100 * scan)).unwrap();
        let before = storage(&*vm);
        history.record(&*vm, scan, Duration::ZERO);
        assert_eq!(storage(&*vm), before);
    }
}

#[spec_test(REQ_VH_vm_variables_005)]
fn record_when_vm_has_no_such_storage_then_still_records() {
    let container = compile(PROGRAM);
    let empty = VmBuffers::from_container(&ContainerBuilder::new().build());
    let mut history = History::new(&container, scans(2)).unwrap();
    history.record(&empty, 1, Duration::ZERO);
    history.record(&empty, 2, Duration::ZERO);

    assert_eq!(recorded(&history, None), [1, 2]);
    let label = variable(&container, "label");
    assert_eq!(
        history.changes(&label, None).collect::<Vec<_>>(),
        [Point {
            scan: 1,
            number: None,
            text: VALUE_INVALID.into()
        }]
    );
    assert_eq!(
        history.current(&label, &empty),
        CurrentValue {
            number: None,
            text: VALUE_UNAVAILABLE.into()
        }
    );
}

#[spec_test(REQ_VH_vm_variables_006)]
fn scans_when_recorded_with_gaps_then_each_once_with_its_time() {
    let container = dints(1);
    let bufs = VmBuffers::from_container(&container);
    let mut history = History::new(&container, scans(3)).unwrap();
    assert_eq!(history.scans(None).count(), 0);
    let at = |scan, micros| RecordedScan {
        scan,
        program_time: Duration::from_micros(micros),
    };
    let all = [at(0, 0), at(1, 1_500), at(4, 1_500), at(9, 7_250)];
    for recorded in all {
        history.record(&bufs, recorded.scan, recorded.program_time);
    }

    let from = |after| history.scans(after).collect::<Vec<_>>();
    assert_eq!(from(None), all[1..]);
    assert_eq!(from(Some(0)), all[1..]);
    assert_eq!(from(Some(1)), all[2..]);
    assert_eq!(from(Some(3)), all[2..]);
    assert_eq!(from(Some(9)), []);
}

#[spec_test(REQ_VH_vm_variables_006)]
fn record_when_scan_not_later_than_newest_then_left_out() {
    let mut strings = Strings::new(1, 10, CharWidth::Narrow);
    let mut history = History::new(&strings.container, scans(5)).unwrap();
    strings.assign(0, b"first");
    strings.record(&mut history, 3);
    strings.assign(0, b"second");
    strings.record(&mut history, 3);
    strings.record(&mut history, 2);

    assert_eq!(recorded(&history, None), [3]);
    assert_eq!(
        texts(history.changes(&variable(&strings.container, "s0"), None)),
        [(3, "'first'".to_string())]
    );
}

#[spec_test(REQ_VH_vm_variables_007)]
fn current_when_vm_holds_value_no_scan_recorded_then_that_value() {
    let container = compile(PROGRAM);
    let renderer = VariableRenderer::new(&container);
    let mut history = History::new(&container, scans(5)).unwrap();
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    vm.run_round(Duration::ZERO).unwrap();
    history.record(&*vm, 1, Duration::ZERO);
    vm.run_round(Duration::ZERO).unwrap();

    for (name, number) in [
        ("count", Some(2.0)),
        ("odd", Some(0.0)),
        ("level", Some(0.5)),
        ("elapsed", Some(100.0)),
        // Scan 1 recorded `'it$'s odd'` as 0.
        ("label", Some(1.0)),
        ("timer", None),
    ] {
        let index = var_index(&container, name);
        let raw = vm.read_variable_raw(index).unwrap();
        assert_eq!(
            history.current(&variable(&container, name), &*vm),
            CurrentValue {
                number,
                text: renderer.render(index.raw(), raw, vm.data_region()).text,
            },
            "{name}"
        );
    }
}

#[spec_test(REQ_VH_vm_variables_007)]
fn current_when_string_content_new_then_number_the_next_scan_gives_it() {
    let mut strings = Strings::new(1, 10, CharWidth::Narrow);
    let s0 = variable(&strings.container, "s0");
    // Keeping one scan, each recorded scan forgets the content of the last.
    let mut history = History::new(&strings.container, scans(1)).unwrap();
    for (scan, content, number) in [(1, "a", 0.0), (2, "b", 1.0), (3, "b", 1.0), (4, "a", 2.0)] {
        strings.assign(0, content.as_bytes());
        let before = history.current(&s0, &strings.storage);
        assert_eq!(history.current(&s0, &strings.storage), before);
        strings.record(&mut history, scan);
        assert_eq!(before.number, Some(number));
        assert_eq!(history.current(&s0, &strings.storage), before);
    }
}

#[test]
fn new_when_no_debug_section_then_error() {
    let mut container = compile(PROGRAM);
    container.debug_section = None;
    assert_eq!(
        History::new(&container, History::DEFAULT_SCANS).err(),
        Some(AccessError::NoDebugSection)
    );
}
