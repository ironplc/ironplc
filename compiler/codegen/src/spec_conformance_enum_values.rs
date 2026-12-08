//! Spec conformance tests for the values of enumeration members in the
//! debug section (`specs/design/enumeration-codegen.md`, section 7, Tag 12).
//!
//! Kept apart from `spec_conformance.rs`, which holds the rest of that
//! document's requirements, to keep both modules within the size limit.

use std::io::Cursor;

use ironplc_container::debug_format::VariableRenderer;
use ironplc_container::Container;
use ironplc_parser::options::{CompilerOptions, Dialect};
use spec_test_macro::spec_test;

use crate::spec_conformance::{compile_and_run_with, compile_only};

/// A program whose enumeration `E` gives its members explicit values: `A`
/// holds 1, `B` 5, and `C`, after `B`, 6. `a` holds `A`.
const EXPLICIT: &str = "
TYPE E : (A := 1, B := 5, C); END_TYPE
TYPE COLOR : (RED, GREEN, BLUE); END_TYPE
PROGRAM main
  VAR
    a : E := A;
    c : COLOR := GREEN;
  END_VAR
END_PROGRAM
";

/// `container` after writing it to bytes and reading it back.
fn round_trip(container: &Container) -> Container {
    let mut bytes = Vec::new();
    container.write_to(&mut bytes).unwrap();
    Container::read_from(&mut Cursor::new(bytes)).unwrap()
}

/// REQ-EN-codegen-069: the container records the value of each member as
/// the analyzer decided it, and a reader gets it back from the bytes.
#[spec_test(REQ_EN_codegen_069)]
fn enum_spec_req_en_069_member_values_recorded() {
    let options = CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3);
    let (container, _) = compile_and_run_with(EXPLICIT, &options);

    let read = round_trip(&container);
    let debug = read.debug_section.as_ref().unwrap();
    let ordinals = |type_name: &str| {
        debug
            .enum_defs
            .iter()
            .find(|entry| entry.type_name == type_name)
            .unwrap()
            .ordinals
            .clone()
    };
    assert_eq!(ordinals("E"), vec![1, 5, 6]);
    assert_eq!(ordinals("COLOR"), vec![0, 1, 2]);
}

/// REQ-EN-codegen-069: a member with an explicit value shows under its own
/// name, not the name at the position the value would be.
#[spec_test(REQ_EN_codegen_069)]
fn enum_spec_req_en_069_explicit_member_renders_its_own_name() {
    let options = CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3);
    let (container, bufs) = compile_and_run_with(EXPLICIT, &options);

    let read = round_trip(&container);
    let renderer = VariableRenderer::new(&read);
    let a = read
        .debug_section
        .as_ref()
        .unwrap()
        .program_variable("a")
        .unwrap()
        .var_index;
    let slot = bufs.vars[usize::from(a.raw())].as_u64();
    assert_eq!(renderer.render(a.raw(), slot, &[]).text, "A (1)");
}

/// REQ-EN-codegen-069: a program without explicit member values gives a
/// container with no Tag 12 (REQ-EN-container-066), every member at its
/// position.
#[spec_test(REQ_EN_codegen_069)]
fn enum_spec_req_en_069_positional_members_hold_positions() {
    let container = compile_only(
        "TYPE COLOR : (RED, GREEN, BLUE); END_TYPE PROGRAM main VAR c : COLOR; END_VAR END_PROGRAM",
    );

    let read = round_trip(&container);
    let debug = read.debug_section.as_ref().unwrap();
    assert!(debug.enum_defs.iter().all(|entry| entry.is_positional()));
}
