//! Tests for finding the names the debug section cannot hold: each is
//! written after a one-byte length (`REQ-CF-container-045`). See
//! `specs/design/bytecode-container-format.md`, Debug Section.

use std::io::Cursor;
use std::string::String;
use std::vec;
use std::vec::Vec;

use spec_test_macro::spec_test;

use crate::debug_section::{
    iec_type_tag, var_section, DebugSection, EnumDefEntry, FuncNameEntry, TaskNameEntry,
    VarNameEntry, MAX_NAME_BYTES,
};
use crate::debug_section_bytes::written;
use crate::id_types::{FunctionId, VarIndex};

/// A debug section that records each of `names` once, in a field the
/// section writes after a one-byte length: a variable's name, its type name,
/// a function's name, an enumeration's type name, its member name and a
/// task's name, in that order.
fn section_naming(names: [&str; 6]) -> DebugSection {
    let [variable, type_name, function, enumeration, member, task] = names;
    DebugSection {
        var_names: vec![VarNameEntry {
            var_index: VarIndex::new(0),
            function_id: FunctionId::GLOBAL_SCOPE,
            var_section: var_section::VAR,
            iec_type_tag: iec_type_tag::OTHER,
            name: String::from(variable),
            type_name: String::from(type_name),
        }],
        func_names: vec![FuncNameEntry {
            function_id: FunctionId::new(0),
            name: String::from(function),
        }],
        enum_defs: vec![EnumDefEntry::positional(
            enumeration,
            vec![String::from(member)],
        )],
        task_names: vec![TaskNameEntry {
            task_index: 0,
            name: String::from(task),
        }],
        ..DebugSection::default()
    }
}

/// A name of `bytes` bytes, each field's different from the others.
fn name_of(bytes: usize, first: char) -> String {
    core::iter::once(first)
        .chain(core::iter::repeat_n('x', bytes - 1))
        .collect()
}

#[spec_test(REQ_CF_container_045)]
fn long_names_when_every_name_fits_then_yields_nothing() {
    let names = ['v', 't', 'f', 'e', 'm', 'k'].map(|first| name_of(MAX_NAME_BYTES, first));
    let section = section_naming(names.each_ref().map(String::as_str));

    assert_eq!(section.long_names().count(), 0);
    let read = DebugSection::read_from(&mut Cursor::new(written(&section))).unwrap();
    assert_eq!(read.var_names, section.var_names);
    assert_eq!(read.func_names, section.func_names);
    assert_eq!(read.enum_defs, section.enum_defs);
    assert_eq!(read.task_names, section.task_names);
}

#[spec_test(REQ_CF_container_045)]
fn long_names_when_names_longer_than_255_bytes_then_yields_each_in_order() {
    let names = ['v', 't', 'f', 'e', 'm', 'k'].map(|first| name_of(MAX_NAME_BYTES + 1, first));
    let section = section_naming(names.each_ref().map(String::as_str));

    let long: Vec<&str> = section.long_names().collect();
    assert_eq!(long, names.each_ref().map(String::as_str));
}

#[spec_test(REQ_CF_container_045)]
fn long_names_when_one_name_too_long_then_yields_only_it() {
    let long = name_of(MAX_NAME_BYTES + 1, 'f');
    let section = section_naming(["v", "INT", &long, "E", "M", "k"]);

    assert_eq!(
        section.long_names().collect::<Vec<_>>(),
        vec![long.as_str()]
    );
}

#[spec_test(REQ_CF_container_045)]
fn long_names_when_name_counted_then_counts_utf8_bytes_not_characters() {
    // 128 characters of two bytes each: 256 bytes.
    let wide: String = core::iter::repeat_n('ö', 128).collect();
    // 127 of them and one ASCII character: 255 bytes.
    let fits: String = core::iter::repeat_n('ö', 127).chain(['a']).collect();
    let section = section_naming([&wide, &fits, "f", "E", "M", "k"]);

    assert_eq!(
        section.long_names().collect::<Vec<_>>(),
        vec![wide.as_str()]
    );
}
