//! A history against a plain list of every value there ever was.

use std::num::NonZeroUsize;
use std::time::Duration;

use ironplc_container::Container;
use ironplc_parser::options::CompilerOptions;
use ironplc_vm_variables::{ChartNumber, History, Point, RecordedScan, ScanNumber, Value};
use proptest::prelude::*;

use crate::common::{variable, with_running};

const PROGRAM: &str = "
PROGRAM main
  VAR
    number : DINT;
    label : STRING[10];
  END_VAR
  ;
END_PROGRAM
";

/// A recorded scan and what the two variables held at its end.
#[derive(Clone)]
struct Scan {
    recorded: RecordedScan,
    number: i32,
    label: String,
    /// The number the content of `label` has.
    label_number: u32,
}

/// The number and the text of a value.
type Shown = (f64, String);

/// The points after `after` of the variable that `value` gives the value of,
/// from the scans `kept`.
fn points(
    kept: &[Scan],
    after: Option<ScanNumber>,
    value: fn(&Scan) -> Shown,
) -> Vec<(ScanNumber, Shown)> {
    kept.iter()
        .enumerate()
        .filter(|(position, scan)| *position == 0 || value(&kept[position - 1]) != value(scan))
        .map(|(_, scan)| (scan.recorded.scan, value(scan)))
        .filter(|(scan, _)| after.is_none_or(|after| *scan > after))
        .collect()
}

/// `point` as [`points`] gives it.
fn shown(point: Point) -> (ScanNumber, Shown) {
    (
        point.scan,
        (point.number.map_or(f64::NAN, ChartNumber::get), point.text),
    )
}

/// The last `keep` of `all`.
fn last(all: &[Scan], keep: usize) -> &[Scan] {
    &all[all.len().saturating_sub(keep)..]
}

/// Asserts that `history` gives for the scans after `after` what the recorded
/// scans, `kept`, hold.
fn assert_same(history: &History, container: &Container, kept: &[Scan], after: Option<ScanNumber>) {
    let later = kept
        .iter()
        .map(|scan| scan.recorded)
        .filter(|recorded| after.is_none_or(|after| recorded.scan > after));
    assert!(history.scans(after).eq(later));

    let changes = |name: &str| -> Vec<_> {
        let variable = variable(container, name);
        history.changes(&variable, after).map(shown).collect()
    };
    assert_eq!(
        changes("number"),
        points(kept, after, |scan| (
            scan.number.into(),
            scan.number.to_string()
        ))
    );
    assert_eq!(
        changes("label"),
        points(kept, after, |scan| (
            scan.label_number.into(),
            format!("'{}'", scan.label)
        ))
    );
}

proptest! {
    /// The values are few, so that they repeat, stay the same and come back.
    #[test]
    fn history_when_any_scans_recorded_then_same_as_list_of_every_value(
        steps in proptest::collection::vec((1u64..4, 0i32..3, "[ab]{0,2}"), 0..40),
        keep in 1usize..12,
        ago in 0u64..4,
    ) {
        with_running(PROGRAM, CompilerOptions::default(), |container, vm| {
            let label_variable = variable(container, "label");
            let mut history = History::new(container, NonZeroUsize::new(keep).unwrap()).unwrap();
            let mut all: Vec<Scan> = Vec::new();
            let mut new_label_numbers = 0..;
            let mut scan = 0;
            for (scans, number, label) in steps {
                scan += scans;
                variable(container, "number").write(vm, &Value::Int(number.into())).unwrap();
                label_variable.write(vm, &Value::String(label.clone())).unwrap();
                let label_number = last(&all, keep)
                    .iter()
                    .find(|earlier| earlier.label == label)
                    .map(|earlier| earlier.label_number)
                    .or_else(|| new_label_numbers.next())
                    .unwrap();
                let current = history.current(&label_variable, &*vm).number.unwrap();
                assert_eq!(current.get(), f64::from(label_number));

                let recorded = RecordedScan {
                    scan: ScanNumber::new(scan),
                    program_time: Duration::from_millis(scan * 10),
                };
                history.record(&*vm, recorded.scan, recorded.program_time);
                all.push(Scan { recorded, number, label, label_number });
                let after = scan.checked_sub(ago).map(ScanNumber::new);
                assert_same(&history, container, last(&all, keep), None);
                assert_same(&history, container, last(&all, keep), after);
            }
        });
    }
}
