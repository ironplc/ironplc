//! A history against a plain list of every value there ever was.

use std::time::Duration;

use ironplc_container::debug_section::iec_type_tag;
use ironplc_container::{CharWidth, Slot};
use ironplc_vm::VmBuffers;
use ironplc_vm_variables::{History, Point, RecordedScan};
use proptest::prelude::*;

use super::{scans, var_name, Strings};
use crate::common::variable;

/// What a program did up to the end of a scan that is recorded.
#[derive(Clone, Debug)]
struct Step {
    /// How many scans after the last recorded one it is.
    scans: u64,
    number: i32,
    label: String,
}

/// Few values, so that they repeat, stay the same and come back.
fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = (1u64..4, 0i32..3, "[ab]{0,2}").prop_map(|(scans, number, label)| Step {
        scans,
        number,
        label,
    });
    proptest::collection::vec(step, 0..40)
}

/// Every scan that was recorded, however long ago, with the number the label
/// has in it.
#[derive(Default)]
struct Model {
    all: Vec<(RecordedScan, Step, u64)>,
    contents: u64,
}

impl Model {
    /// Adds `step`, whose label has the number it has in one of the last
    /// `keep` scans, or else the next.
    fn record(&mut self, step: &Step, keep: usize) -> RecordedScan {
        let last = self.all.last().map_or(0, |(recorded, _, _)| recorded.scan);
        let scan = last + step.scans;
        let recorded = RecordedScan {
            scan,
            program_time: Duration::from_millis(scan * 10),
        };
        let held = self
            .kept(keep)
            .iter()
            .find(|(_, earlier, _)| earlier.label == step.label)
            .map(|(_, _, number)| *number);
        let number = held.unwrap_or(self.contents);
        self.contents += u64::from(held.is_none());
        self.all.push((recorded, step.clone(), number));
        recorded
    }

    /// The last `keep` scans.
    fn kept(&self, keep: usize) -> &[(RecordedScan, Step, u64)] {
        &self.all[self.all.len().saturating_sub(keep)..]
    }

    /// The points after `after` of the variable that has the number and the
    /// text `value` gives in each scan.
    fn points(
        &self,
        keep: usize,
        after: Option<u64>,
        value: impl Fn(&Step, u64) -> (f64, String),
    ) -> Vec<Point> {
        let points: Vec<Point> = self
            .kept(keep)
            .iter()
            .map(|(recorded, step, label)| {
                let (number, text) = value(step, *label);
                Point {
                    scan: recorded.scan,
                    number: Some(number),
                    text,
                }
            })
            .collect();
        points
            .iter()
            .enumerate()
            .filter(|(position, point)| *position == 0 || points[position - 1].text != point.text)
            .map(|(_, point)| point.clone())
            .filter(|point| after.is_none_or(|after| point.scan > after))
            .collect()
    }
}

proptest! {
    #[test]
    fn history_when_any_scans_recorded_then_same_as_list_of_every_value(
        steps in steps(),
        keep in 1usize..12,
        ask in 0u64..4,
    ) {
        let mut strings = Strings::new(1, 10, CharWidth::Narrow);
        strings.container.header.num_variables = 2;
        strings
            .container
            .debug_section
            .as_mut()
            .unwrap()
            .var_names
            .push(var_name(1, "number", iec_type_tag::DINT, "DINT"));
        strings.storage.vars = VmBuffers::from_container(&strings.container).vars;
        let label = variable(&strings.container, "s0");
        let number = variable(&strings.container, "number");

        let mut history = History::new(&strings.container, scans(keep)).unwrap();
        let mut model = Model::default();
        for step in &steps {
            strings.assign(0, step.label.as_bytes());
            strings.storage.vars[1] = Slot::from_i32(step.number);
            let before = history.current(&label, &strings.storage);
            let recorded = model.record(step, keep);
            history.record(&strings.storage, recorded.scan, recorded.program_time);

            // The number the content was about to take is the one it took.
            prop_assert_eq!(before.number, model.all.last().map(|(_, _, number)| *number as f64));
            for after in [None, recorded.scan.checked_sub(ask)] {
                let expected: Vec<RecordedScan> = model
                    .kept(keep)
                    .iter()
                    .map(|(recorded, _, _)| *recorded)
                    .filter(|recorded| after.is_none_or(|after| recorded.scan > after))
                    .collect();
                prop_assert_eq!(history.scans(after).collect::<Vec<_>>(), expected);
                prop_assert_eq!(
                    history.changes(&number, after).collect::<Vec<_>>(),
                    model.points(keep, after, |step, _| {
                        (f64::from(step.number), step.number.to_string())
                    })
                );
                prop_assert_eq!(
                    history.changes(&label, after).collect::<Vec<_>>(),
                    model.points(keep, after, |step, label| {
                        (label as f64, format!("'{}'", step.label))
                    })
                );
            }
        }
    }
}
