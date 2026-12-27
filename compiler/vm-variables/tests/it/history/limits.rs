//! How much a history keeps (`specs/design/variable-history.md` §2.2).

use std::time::Duration;

use ironplc_container::CharWidth;
use ironplc_vm::VmBuffers;
use ironplc_vm_variables::History;
use spec_test_macro::spec_test;

use super::{dints, recorded, scans, Strings};

/// A content of `size` bytes that no other `seed` gives.
fn content(seed: u16, size: usize) -> Vec<u8> {
    let mut content = vec![b' '; size];
    content[..2].copy_from_slice(&seed.to_le_bytes());
    content
}

#[spec_test(REQ_VH_vm_variables_020)]
fn record_when_more_scans_than_asked_for_then_keeps_last() {
    let container = dints(2);
    let bufs = VmBuffers::from_container(&container);
    let mut history = History::new(&container, scans(3)).unwrap();
    assert_eq!(history.capacity(), scans(3));
    for scan in 1..=3 {
        history.record(&bufs, scan, Duration::ZERO);
    }
    assert_eq!(recorded(&history, None), [1, 2, 3]);
    history.record(&bufs, 4, Duration::ZERO);
    assert_eq!(recorded(&history, None), [2, 3, 4]);
}

#[spec_test(REQ_VH_vm_variables_021)]
fn capacity_when_scans_do_not_fit_then_as_many_as_do() {
    for (variables, expected) in [(10_485, 200), (10_486, 199), (u16::MAX, 32)] {
        let history = History::new(&dints(variables), History::DEFAULT_SCANS).unwrap();
        assert_eq!(history.capacity(), scans(expected), "{variables}");
    }
}

#[spec_test(REQ_VH_vm_variables_021)]
fn record_when_scans_do_not_fit_then_keeps_capacity() {
    let container = dints(u16::MAX);
    let bufs = VmBuffers::from_container(&container);
    let mut history = History::new(&container, History::DEFAULT_SCANS).unwrap();
    for scan in 1..=40 {
        history.record(&bufs, scan, Duration::ZERO);
    }
    assert_eq!(recorded(&history, None), (9..=40).collect::<Vec<u64>>());
}

#[spec_test(REQ_VH_vm_variables_022)]
fn record_when_contents_do_not_fit_then_drops_oldest_scans() {
    // 16 MiB holds 256 contents of 64 KiB less a byte, and not 257.
    let mut strings = Strings::new(1, u16::MAX, CharWidth::Narrow);
    let mut history = History::new(&strings.container, scans(1_000)).unwrap();
    for scan in 1..=256 {
        strings.assign(0, &content(scan, usize::from(u16::MAX)));
        strings.record(&mut history, scan.into());
    }
    assert_eq!(history.scans(None).count(), 256);
    // The same content again takes no more room.
    strings.record(&mut history, 257);
    assert_eq!(history.scans(None).count(), 257);
    strings.assign(0, &content(258, usize::from(u16::MAX)));
    strings.record(&mut history, 258);
    assert_eq!(recorded(&history, None), (2..=258).collect::<Vec<u64>>());
}

#[spec_test(REQ_VH_vm_variables_022)]
fn record_when_contents_need_room_of_several_scans_then_drops_each() {
    // 16 MiB holds 128 contents of 128 KiB less two bytes, and not 129.
    let size = usize::from(u16::MAX) * 2;
    let mut strings = Strings::new(120, u16::MAX, CharWidth::Wide);
    let mut history = History::new(&strings.container, scans(5)).unwrap();
    for (scan, changed) in [(1, 0..60), (2, 60..120)] {
        for index in changed {
            strings.assign(index, &content(scan, size));
        }
        strings.record(&mut history, scan.into());
    }
    assert_eq!(recorded(&history, None), [1, 2]);
    // Scan 2 still holds the 60 contents of scan 1.
    for index in 0..120 {
        strings.assign(index, &content(3, size));
    }
    strings.record(&mut history, 3);
    assert_eq!(recorded(&history, None), [3]);
}

#[spec_test(REQ_VH_vm_variables_022)]
fn record_when_one_scan_is_over_limit_then_keeps_newest() {
    // Each scan holds 129 contents of 128 KiB less two bytes.
    let mut strings = Strings::new(129, u16::MAX, CharWidth::Wide);
    let mut history = History::new(&strings.container, scans(5)).unwrap();
    for scan in 1..=3 {
        for index in 0..129 {
            strings.assign(index, &content(scan, usize::from(u16::MAX) * 2));
        }
        strings.record(&mut history, scan.into());
        assert_eq!(recorded(&history, None), [u64::from(scan)]);
    }
}
