//! Recording what variables hold at the end of each scan, and reading it back
//! (`specs/design/variable-history.md` §2).

mod limits;
mod model;
mod numbers;
mod recording;

use std::num::NonZeroUsize;
use std::time::Duration;

use ironplc_container::debug_section::{function_id, iec_type_tag, var_section, VarNameEntry};
use ironplc_container::{
    string_region_size, CharWidth, Container, ContainerBuilder, StringLayoutEntry, VarIndex,
    STRING_HEADER_BYTES,
};
use ironplc_vm::VmBuffers;
use ironplc_vm_variables::{History, Point};

use crate::common::variable;

/// `count` as a number of scans to keep.
fn scans(count: usize) -> NonZeroUsize {
    NonZeroUsize::new(count).unwrap()
}

/// The scan and the text of each of `points`.
fn texts(points: impl Iterator<Item = Point>) -> Vec<(u64, String)> {
    points.map(|point| (point.scan, point.text)).collect()
}

/// The scan and the number of each change of the variable `name` after
/// `after`.
fn numbers(
    history: &History,
    container: &Container,
    name: &str,
    after: Option<u64>,
) -> Vec<(u64, f64)> {
    history
        .changes(&variable(container, name), after)
        .map(|point| (point.scan, point.number.unwrap()))
        .collect()
}

/// The numbers of the recorded scans after `after`.
fn recorded(history: &History, after: Option<u64>) -> Vec<u64> {
    history.scans(after).map(|recorded| recorded.scan).collect()
}

/// The debug section's entry for a program variable.
fn var_name(index: u16, name: &str, tag: u8, type_name: &str) -> VarNameEntry {
    VarNameEntry {
        var_index: VarIndex::new(index),
        function_id: function_id::GLOBAL_SCOPE,
        var_section: var_section::VAR,
        iec_type_tag: tag,
        name: name.into(),
        type_name: type_name.into(),
    }
}

/// A container that declares `count` variables of type `DINT`, called `n0`,
/// `n1` and so on, without the program that would assign them.
fn dints(count: u16) -> Container {
    (0..count)
        .fold(
            ContainerBuilder::new().num_variables(count),
            |builder, index| {
                builder.add_var_name(var_name(
                    index,
                    &format!("n{index}"),
                    iec_type_tag::DINT,
                    "DINT",
                ))
            },
        )
        .build()
}

/// The storage of a program with only string variables, called `s0`, `s1` and
/// so on, and of one capacity.
struct Strings {
    container: Container,
    storage: VmBuffers,
    capacity: u16,
    char_width: CharWidth,
}

impl Strings {
    fn new(count: u16, capacity: u16, char_width: CharWidth) -> Strings {
        let (tag, type_name) = match char_width {
            CharWidth::Narrow => (iec_type_tag::STRING, "STRING"),
            CharWidth::Wide => (iec_type_tag::WSTRING, "WSTRING"),
        };
        let size = string_region_size(capacity, char_width);
        let container = (0..count)
            .fold(
                ContainerBuilder::new()
                    .num_variables(count)
                    .data_region_bytes(size * u32::from(count)),
                |builder, index| {
                    builder
                        .add_var_name(var_name(index, &format!("s{index}"), tag, type_name))
                        .add_string_layout(StringLayoutEntry {
                            var_index: VarIndex::new(index),
                            data_offset: size * u32::from(index),
                            max_length: capacity,
                        })
                },
            )
            .build();
        let mut strings = Strings {
            storage: VmBuffers::from_container(&container),
            container,
            capacity,
            char_width,
        };
        for index in 0..count {
            strings.assign(index, b"");
        }
        strings
    }

    /// Assigns the content with the bytes `content` to the string at `index`.
    fn assign(&mut self, index: u16, content: &[u8]) {
        let size = string_region_size(self.capacity, self.char_width) as usize;
        let string = &mut self.storage.data_region[size * usize::from(index)..][..size];
        let length = u16::try_from(content.len() / self.char_width.as_usize()).unwrap();
        string[..2].copy_from_slice(&self.capacity.to_le_bytes());
        string[2..4].copy_from_slice(&length.to_le_bytes());
        string[4..6].copy_from_slice(&u16::from(self.char_width.byte_width()).to_le_bytes());
        string[STRING_HEADER_BYTES..][..content.len()].copy_from_slice(content);
    }

    /// Records the strings as they are in `history`, at the end of `scan`.
    fn record(&self, history: &mut History, scan: u64) {
        history.record(&self.storage, scan, Duration::ZERO);
    }
}
