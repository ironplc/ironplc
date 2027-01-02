//! Recording what variables hold at the end of each scan, and reading it back
//! (`specs/design/variable-history.md` §2).

use std::num::NonZeroUsize;
use std::time::Duration;

use ironplc_container::debug_format::VariableRenderer;
use ironplc_container::debug_section::{function_id, iec_type_tag, var_section, VarNameEntry};
use ironplc_container::{Container, ContainerBuilder, Slot, VarIndex};
use ironplc_vm::{VariableView, VmBuffers};
use ironplc_vm_variables::{
    AccessError, ChartNumber, CurrentValue, History, RecordedScan, ScanNumber, Variables,
};
use spec_test_macro::spec_test;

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
    level : REAL;
    elapsed : TIME;
    timer : TON;
  END_VAR
  count := count + 1;
  half := count / 2;
  odd := count MOD 2 = 1;
  level := INT_TO_REAL(count) / 4.0;
  elapsed := elapsed + T#50ms;
  timer(IN := odd, PT := T#1s);
END_PROGRAM
";

/// `count` as a number of scans to keep.
fn scans(count: usize) -> NonZeroUsize {
    NonZeroUsize::new(count).unwrap()
}

/// Records the values `vm` holds as those at the end of the scan with the
/// number `scan`.
fn record(history: &mut History, vm: &impl VariableView, scan: u64) {
    history.record(vm, ScanNumber::new(scan), Duration::ZERO);
}

/// Runs [`PROGRAM`] for `count` scans, with a history that keeps `keep` of
/// them.
fn history_after(container: &Container, count: u64, keep: usize) -> History {
    let mut history = History::new(container, scans(keep)).unwrap();
    let mut bufs = VmBuffers::from_container(container);
    let mut vm = start(container, &mut bufs);
    for scan in 1..=count {
        vm.run_round(Duration::ZERO).unwrap();
        record(&mut history, &*vm, scan);
    }
    history
}

/// The scan and the text of each change of the variable `name` after `after`.
fn changes(
    history: &History,
    container: &Container,
    name: &str,
    after: Option<u64>,
) -> Vec<(u64, String)> {
    history
        .changes(&variable(container, name), after.map(ScanNumber::new))
        .map(|point| (point.scan.raw(), point.text))
        .collect()
}

/// `points` as [`changes`] gives them.
fn points(points: &[(u64, &str)]) -> Vec<(u64, String)> {
    points
        .iter()
        .map(|(scan, text)| (*scan, text.to_string()))
        .collect()
}

/// The numbers of the recorded scans.
fn recorded(history: &History) -> Vec<u64> {
    history
        .scans(None)
        .map(|recorded| recorded.scan.raw())
        .collect()
}

/// A container that declares `count` variables of type `DINT`, without the
/// program that would assign them.
fn dints(count: u16) -> Container {
    (0..count)
        .fold(
            ContainerBuilder::new().num_variables(count),
            |builder, index| {
                builder.add_var_name(VarNameEntry {
                    var_index: VarIndex::new(index),
                    function_id: function_id::GLOBAL_SCOPE,
                    var_section: var_section::VAR,
                    iec_type_tag: iec_type_tag::DINT,
                    name: format!("n{index}"),
                    type_name: "DINT".into(),
                })
            },
        )
        .build()
}

/// The variables `Variables::iter` lists, and no others.
#[spec_test(REQ_VH_vm_variables_001)]
fn changes_when_variable_not_listed_then_no_history() {
    let container = compile(instances::PROGRAM);
    let two = instances::two_instances(&container);
    let vars = Variables::new(&two).unwrap();
    // The split changes only the debug names and the task table, so the
    // storage of the compiled container is that of the split one.
    let bufs = VmBuffers::from_container(&container);
    let mut history = History::new(&two, scans(10)).unwrap();
    record(&mut history, &bufs, 1);

    let histories = vars
        .iter()
        .filter(|v| history.changes(v, None).count() == 1);
    assert_eq!(histories.count(), vars.iter().count());
    // `iter` lists the first `Eye` only, which is the first instance's.
    let second = vars.find_in(1, "Eye").unwrap();
    assert_eq!(history.changes(&second, None).count(), 0);
}

/// A point for the oldest scan and for each change.
#[spec_test(REQ_VH_vm_variables_002)]
fn changes_when_no_after_then_oldest_scan_and_each_change() {
    let container = compile(PROGRAM);
    let history = history_after(&container, 6, 10);

    assert_eq!(
        changes(&history, &container, "half", None),
        points(&[(1, "0"), (2, "1"), (4, "2"), (6, "3")])
    );
    assert_eq!(
        changes(&history, &container, "still", None),
        points(&[(1, "5")])
    );
}

/// A different value, not a different slot.
#[spec_test(REQ_VH_vm_variables_002)]
fn changes_when_slots_differ_but_value_does_not_then_no_point() {
    let container = compile(PROGRAM);
    let mut history = History::new(&container, scans(10)).unwrap();
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    // Two that are not a number, then a number.
    for (scan, bits) in [(1, 0x7FC0_0000), (2, 0x7FC0_0001), (3, 0)] {
        vm.write_variable_raw(var_index(&container, "level"), bits)
            .unwrap();
        record(&mut history, &*vm, scan);
    }

    assert_eq!(
        changes(&history, &container, "level", None),
        points(&[(1, "NaN"), (3, "0")])
    );
}

/// The text `VariableRenderer` gives.
#[spec_test(REQ_VH_vm_variables_003)]
fn changes_when_any_type_then_text_is_that_of_renderer() {
    let container = compile(PROGRAM);
    let renderer = VariableRenderer::new(&container);
    let mut history = History::new(&container, scans(10)).unwrap();
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    vm.run_round(Duration::ZERO).unwrap();
    record(&mut history, &*vm, 1);

    for name in ["count", "odd", "level", "elapsed"] {
        let index = var_index(&container, name);
        let slot = vm.read_variable_raw(index).unwrap();
        let expected = renderer.render(index.raw(), slot, vm.data_region()).text;
        assert_eq!(
            changes(&history, &container, name, None),
            [(1, expected)],
            "{name}"
        );
    }
}

/// Only the points of scans later than `after`.
#[spec_test(REQ_VH_vm_variables_004)]
fn changes_when_after_recorded_scan_then_only_later_points() {
    let container = compile(PROGRAM);
    let history = history_after(&container, 6, 10);

    for (name, after, expected) in [
        ("half", 3, points(&[(4, "2"), (6, "3")])),
        ("half", 4, points(&[(6, "3")])),
        ("half", 6, points(&[])),
        ("still", 1, points(&[])),
    ] {
        assert_eq!(
            changes(&history, &container, name, Some(after)),
            expected,
            "{name} after {after}"
        );
    }
}

/// Every point when the scan after `after` is gone.
#[spec_test(REQ_VH_vm_variables_004)]
fn changes_when_oldest_scan_later_than_after_then_every_point() {
    let container = compile(PROGRAM);
    // Scans 5 to 7 are left of the 7.
    let history = history_after(&container, 7, 3);

    for after in [Some(2), Some(4), None] {
        assert_eq!(
            changes(&history, &container, "half", after),
            points(&[(5, "2"), (6, "3")])
        );
        assert_eq!(
            changes(&history, &container, "still", after),
            points(&[(5, "5")])
        );
    }
}

/// Recording changes nothing in the VM.
#[spec_test(REQ_VH_vm_variables_005)]
fn record_when_vm_runs_then_changes_nothing_in_it() {
    let container = compile(PROGRAM);
    let mut history = History::new(&container, scans(2)).unwrap();
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    vm.run_round(Duration::ZERO).unwrap();
    let before = storage(&*vm);
    record(&mut history, &*vm, 1);
    assert_eq!(storage(&*vm), before);
}

/// Each recorded scan once, with its program time.
#[spec_test(REQ_VH_vm_variables_006)]
fn scans_when_recorded_with_gaps_then_each_once_with_its_time() {
    let container = dints(1);
    let bufs = VmBuffers::from_container(&container);
    let mut history = History::new(&container, scans(3)).unwrap();
    let all = [(0, 0), (1, 1_500), (4, 1_500), (9, 7_250)].map(|(scan, micros)| RecordedScan {
        scan: ScanNumber::new(scan),
        program_time: Duration::from_micros(micros),
    });
    for recorded in all {
        history.record(&bufs, recorded.scan, recorded.program_time);
    }

    let from = |after: Option<u64>| {
        history
            .scans(after.map(ScanNumber::new))
            .collect::<Vec<_>>()
    };
    assert_eq!(from(None), all[1..]);
    assert_eq!(from(Some(0)), all[1..]);
    assert_eq!(from(Some(3)), all[2..]);
    assert_eq!(from(Some(9)), []);
}

#[test]
fn record_when_scan_not_later_than_newest_then_left_out() {
    let container = dints(1);
    let mut bufs = VmBuffers::from_container(&container);
    let mut history = History::new(&container, scans(5)).unwrap();
    record(&mut history, &bufs, 3);
    bufs.vars[0] = Slot::from_i32(7);
    record(&mut history, &bufs, 3);
    record(&mut history, &bufs, 2);

    assert_eq!(
        changes(&history, &container, "n0", None),
        points(&[(3, "0")])
    );
    assert_eq!(recorded(&history), [3]);
}

/// The last scans asked for, or as many as fit in 16 MiB.
#[spec_test(REQ_VH_vm_variables_020)]
#[spec_test(REQ_VH_vm_variables_021)]
fn capacity_when_scans_do_not_fit_then_keeps_as_many_as_do() {
    for (variables, asked, expected) in [
        (2, 3, 3),
        (10_485, 200, 200),
        (10_486, 200, 199),
        (u16::MAX, 200, 32),
    ] {
        let container = dints(variables);
        let bufs = VmBuffers::from_container(&container);
        let mut history = History::new(&container, scans(asked)).unwrap();
        assert_eq!(history.capacity(), scans(expected), "{variables}");
        let last = expected as u64 + 5;
        for scan in 1..=last {
            record(&mut history, &bufs, scan);
        }
        assert_eq!(recorded(&history), (6..=last).collect::<Vec<_>>());
    }
}

/// What the VM holds now, not what was recorded.
#[spec_test(REQ_VH_vm_variables_007)]
fn current_when_no_scan_recorded_value_then_text_and_number() {
    let container = compile(PROGRAM);
    let renderer = VariableRenderer::new(&container);
    let mut history = History::new(&container, scans(5)).unwrap();
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    vm.run_round(Duration::ZERO).unwrap();
    record(&mut history, &*vm, 1);
    vm.run_round(Duration::ZERO).unwrap();

    for (name, number) in [
        ("count", Some(2.0)),
        ("odd", Some(0.0)),
        ("level", Some(0.5)),
        ("elapsed", Some(100.0)),
        ("timer", None),
    ] {
        let index = var_index(&container, name);
        let slot = vm.read_variable_raw(index).unwrap();
        let CurrentValue { number: now, text } = history.current(&variable(&container, name), &*vm);
        assert_eq!(now.map(ChartNumber::get), number, "{name}");
        let expected = renderer.render(index.raw(), slot, vm.data_region()).text;
        assert_eq!(text, expected, "{name}");
    }
    assert_eq!(recorded(&history), [1]);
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
