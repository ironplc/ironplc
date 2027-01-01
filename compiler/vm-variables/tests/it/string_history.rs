//! The history of string variables
//! (`specs/design/variable-history.md` §2.1 and §2.2).

use std::num::NonZeroUsize;
use std::time::Duration;

use ironplc_container::debug_format::VariableRenderer;
use ironplc_container::Container;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_vm::VmRunning;
use ironplc_vm_variables::{History, ScanNumber, Value};
use spec_test_macro::spec_test;

use crate::common::{var_index, variable, with_running};

const PROGRAM: &str = "
PROGRAM main
  VAR
    name : STRING[10];
    other : STRING[10];
    wide : WSTRING[10];
  END_VAR
  ;
END_PROGRAM
";

/// The most characters a string holds.
const LONGEST: usize = 65_535;

/// A program, and a history of it that keeps `scans` scans.
struct Recording<'a, 'vm> {
    container: &'a Container,
    vm: &'a mut VmRunning<'vm>,
    history: History,
}

impl Recording<'_, '_> {
    /// Assigns `text` to the string `name`.
    fn assign(&mut self, name: &str, text: &str) {
        variable(self.container, name)
            .write(self.vm, &Value::String(text.into()))
            .unwrap();
    }

    /// Records the strings as they are, at the end of `scan`.
    fn record(&mut self, scan: u64) {
        self.history
            .record(&*self.vm, ScanNumber::new(scan), Duration::ZERO);
    }

    /// The scan, the number and the text of each change of the string `name`.
    fn changes(&self, name: &str) -> Vec<(u64, f64, String)> {
        self.history
            .changes(&variable(self.container, name), None)
            .map(|point| (point.scan.raw(), point.number.unwrap().get(), point.text))
            .collect()
    }

    /// The number and the text of what the string `name` holds now.
    fn current(&self, name: &str) -> (f64, String) {
        let string = variable(self.container, name);
        let current = self.history.current(&string, &*self.vm);
        (current.number.unwrap().get(), current.text)
    }

    /// The numbers of the recorded scans.
    fn scans(&self) -> Vec<u64> {
        let scans = self.history.scans(None);
        scans.map(|recorded| recorded.scan.raw()).collect()
    }
}

/// Hands `test` the program `source`, started, with a history that keeps
/// `scans` scans.
fn with_recording(source: &str, scans: usize, test: impl FnOnce(Recording<'_, '_>)) {
    let options = CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3);
    with_running(source, options, |container, vm| {
        let scans = NonZeroUsize::new(scans).unwrap();
        test(Recording {
            history: History::new(container, scans).unwrap(),
            container,
            vm,
        });
    });
}

/// A program with `count` strings of the longest length, `s0`, `s1` and so on.
/// Each content of that length takes 128 KiB less two bytes.
fn longest_strings(count: usize) -> String {
    let declarations: String = (0..count)
        .map(|index| format!("s{index} : WSTRING[{LONGEST}];\n"))
        .collect();
    format!("PROGRAM main\nVAR\n{declarations}END_VAR\n;\nEND_PROGRAM")
}

/// The text `VariableRenderer` gives.
#[spec_test(REQ_VH_vm_variables_003)]
fn changes_when_string_then_text_is_that_of_renderer() {
    with_recording(PROGRAM, 5, |mut recording| {
        for (name, text) in [("name", "it's"), ("wide", "5 € \"")] {
            recording.assign(name, text);
        }
        recording.record(1);

        let renderer = VariableRenderer::new(recording.container);
        for name in ["name", "wide", "other"] {
            let index = var_index(recording.container, name);
            let slot = recording.vm.read_variable_raw(index).unwrap();
            let expected = renderer.render(index.raw(), slot, recording.vm.data_region());
            assert_eq!(recording.changes(name), [(1, 0.0, expected.text)], "{name}");
        }
    });
}

#[spec_test(REQ_VH_vm_variables_016)]
#[spec_test(REQ_VH_vm_variables_018)]
fn number_when_strings_change_then_order_first_seen_for_each_variable() {
    with_recording(PROGRAM, 10, |mut recording| {
        let contents = [("run", "x"), ("stop", "x"), ("run", "stop"), ("wait", "x")];
        for (scan, (name, other)) in (1..).zip(contents) {
            recording.assign("name", name);
            recording.assign("other", other);
            recording.record(scan);
        }

        assert_eq!(
            recording.changes("name"),
            [
                (1, 0.0, "'run'".to_string()),
                (2, 1.0, "'stop'".to_string()),
                (3, 0.0, "'run'".to_string()),
                (4, 2.0, "'wait'".to_string()),
            ]
        );
        assert_eq!(
            recording.changes("other"),
            [
                (1, 0.0, "'x'".to_string()),
                (3, 1.0, "'stop'".to_string()),
                (4, 0.0, "'x'".to_string()),
            ]
        );
    });
}

#[spec_test(REQ_VH_vm_variables_019)]
fn number_when_no_recorded_scan_holds_content_then_forgotten() {
    with_recording(PROGRAM, 2, |mut recording| {
        // At scan 3 the content is that of the oldest recorded scan, scan 1,
        // so it keeps its number. At scan 6 the recorded scans are 4 and 5.
        for (scan, text, number) in [
            (1, "a", 0.0),
            (2, "b", 1.0),
            (3, "a", 0.0),
            (4, "b", 1.0),
            (5, "b", 1.0),
            (6, "a", 2.0),
            (7, "c", 3.0),
        ] {
            recording.assign("name", text);
            recording.record(scan);
            assert_eq!(
                recording.changes("name").last().map(|point| point.1),
                Some(number),
                "scan {scan}"
            );
        }
    });
}

/// The number the content has, or is about to take.
#[spec_test(REQ_VH_vm_variables_007)]
fn current_when_string_then_number_the_next_scan_gives_it() {
    // Keeping one scan, each recorded scan forgets the content of the last.
    with_recording(PROGRAM, 1, |mut recording| {
        for (scan, text, number) in [(1, "a", 0.0), (2, "b", 1.0), (3, "b", 1.0), (4, "a", 2.0)] {
            recording.assign("name", text);
            let expected = (number, format!("'{text}'"));
            // Asking again gives the same, so asking takes no number.
            assert_eq!(recording.current("name"), expected);
            assert_eq!(recording.current("name"), expected);
            recording.record(scan);
            assert_eq!(recording.current("name"), expected);
            assert_eq!(recording.changes("name"), [(scan, expected.0, expected.1)]);
        }
    });
}

/// A scan that is left out must not count as one that holds the content.
#[test]
fn record_when_scan_not_later_than_newest_then_string_left_out() {
    with_recording(PROGRAM, 5, |mut recording| {
        for (scan, text) in [(3, "first"), (3, "second"), (2, "third"), (4, "fourth")] {
            recording.assign("name", text);
            recording.record(scan);
        }
        assert_eq!(
            recording.changes("name"),
            [
                (3, 0.0, "'first'".to_string()),
                (4, 1.0, "'fourth'".to_string()),
            ]
        );
    });
}

/// The number of a string takes 8 bytes, as a slot does, so 16 MiB holds this
/// many scans of three strings.
#[spec_test(REQ_VH_vm_variables_021)]
fn capacity_when_strings_then_counts_their_numbers() {
    with_recording(PROGRAM, 1_000_000, |recording| {
        assert_eq!(recording.history.capacity().get(), 699_050);
    });
}

/// 16 MiB holds 128 of the contents, and not 129.
#[spec_test(REQ_VH_vm_variables_022)]
fn record_when_contents_do_not_fit_then_drops_oldest_scans() {
    with_recording(&longest_strings(1), 1_000, |mut recording| {
        let content = |scan: u64| format!("{scan:0LONGEST$}");
        for scan in 1..=128 {
            recording.assign("s0", &content(scan));
            recording.record(scan);
        }
        assert_eq!(recording.scans(), (1..=128).collect::<Vec<_>>());
        // The same content again takes no more room.
        recording.record(129);
        assert_eq!(recording.scans(), (1..=129).collect::<Vec<_>>());
        recording.assign("s0", &content(130));
        recording.record(130);
        assert_eq!(recording.scans(), (2..=130).collect::<Vec<_>>());
    });
}

/// As many scans as it takes, but never the newest.
#[spec_test(REQ_VH_vm_variables_022)]
fn record_when_contents_need_room_of_several_scans_then_drops_each() {
    with_recording(&longest_strings(129), 5, |mut recording| {
        // Scan 2 still holds the contents of scan 1. Scan 4 is over the limit
        // by itself.
        for (scan, changed, kept) in [
            (1, 0..60, vec![1]),
            (2, 60..120, vec![1, 2]),
            (3, 0..120, vec![3]),
            (4, 0..129, vec![4]),
        ] {
            let content = format!("{scan:0LONGEST$}");
            for index in changed {
                recording.assign(&format!("s{index}"), &content);
            }
            recording.record(scan);
            assert_eq!(recording.scans(), kept);
        }
    });
}
