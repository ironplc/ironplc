//! The manifest's header, tasks and variable fields.

use ironplc_oip::manifest::{sha256_hex, write, ManifestInputs};
use serde_json::Value;
use spec_test_macro::spec_test;

use crate::common::{compile, listing, Compiled, BARE, LINE};

const IMAGE_BASE: u32 = 4096;
const WASM: &[u8] = b"\0asm stand-in";

fn manifest(compiled: &Compiled) -> Value {
    let listing = listing(compiled);
    let text = write(&ManifestInputs {
        wasm: WASM,
        container_bytes: &compiled.container_bytes,
        container: &compiled.container,
        listing: &listing,
        image_base: IMAGE_BASE,
        version: "1.2.3",
    });
    serde_json::from_str(&text).unwrap()
}

fn variable<'a>(manifest: &'a Value, name: &str) -> &'a Value {
    manifest["variables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == name)
        .unwrap_or_else(|| panic!("{name} is not in the manifest"))
}

#[spec_test(REQ_OIP_oip_001)]
fn write_when_program_then_header_names_module_and_source() {
    let compiled = compile(LINE);
    let manifest = manifest(&compiled);
    assert_eq!(manifest["oip"], 1);
    assert_eq!(manifest["module"], sha256_hex(WASM));
    assert_eq!(manifest["producer"], "IronPLC 1.2.3");
    assert_eq!(
        manifest["source"]["sha256"],
        sha256_hex(&compiled.container_bytes)
    );
}

#[spec_test(REQ_OIP_oip_001)]
fn sha256_hex_when_empty_then_known_digest() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[spec_test(REQ_OIP_oip_010)]
fn write_when_one_task_then_one_entry_per_task_table_entry() {
    let compiled = compile(LINE);
    let manifest = manifest(&compiled);
    assert_eq!(
        manifest["tasks"].as_array().unwrap().len(),
        compiled.container.task_table.tasks.len()
    );
}

#[spec_test(REQ_OIP_oip_011)]
fn write_when_named_task_then_task_name() {
    assert_eq!(manifest(&compile(LINE))["tasks"][0]["name"], "Fast");
}

#[spec_test(REQ_OIP_oip_011)]
fn write_when_implicit_task_then_named_default() {
    assert_eq!(manifest(&compile(BARE))["tasks"][0]["name"], "Default");
}

#[spec_test(REQ_OIP_oip_012)]
fn write_when_cyclic_task_then_periodic_with_interval_in_nanoseconds() {
    let task = &manifest(&compile(LINE))["tasks"][0];
    assert_eq!(task["kind"], "periodic");
    assert_eq!(task["intervalNs"], 10_000_000);
    assert_eq!(task["priority"], 1);
}

#[spec_test(REQ_OIP_oip_013)]
fn write_when_freewheeling_task_then_step_without_interval() {
    let task = &manifest(&compile(BARE))["tasks"][0];
    assert_eq!(task["kind"], "step");
    assert!(task.get("intervalNs").is_none());
    assert_eq!(task["priority"], 0);
}

#[spec_test(REQ_OIP_oip_014)]
fn write_when_instance_under_task_then_programs_names_it() {
    assert_eq!(
        manifest(&compile(LINE))["tasks"][0]["programs"],
        serde_json::json!(["Line"])
    );
    assert_eq!(
        manifest(&compile(BARE))["tasks"][0]["programs"],
        serde_json::json!(["Main"])
    );
}

#[spec_test(REQ_OIP_oip_022)]
fn write_when_variable_then_iec_type_name() {
    let manifest = manifest(&compile(LINE));
    assert_eq!(variable(&manifest, "Line.Eye")["type"], "BOOL");
    assert_eq!(variable(&manifest, "Line.Count")["type"], "DINT");
}

#[spec_test(REQ_OIP_oip_023)]
fn write_when_variable_then_at_is_image_base_plus_offset() {
    let compiled = compile(LINE);
    let listing = listing(&compiled);
    let manifest = manifest(&compiled);
    for listed in &listing.variables {
        assert_eq!(
            variable(&manifest, &listed.manifest_name)["at"],
            u64::from(IMAGE_BASE + listed.offset)
        );
    }
}

#[spec_test(REQ_OIP_oip_024)]
fn write_when_no_dir_then_field_absent() {
    let manifest = manifest(&compile(LINE));
    assert_eq!(variable(&manifest, "Line.Eye")["dir"], "in");
    assert!(variable(&manifest, "Line.Speed").get("dir").is_none());
}

#[spec_test(REQ_OIP_oip_025)]
fn write_when_unlocated_then_no_address() {
    let manifest = manifest(&compile(LINE));
    assert_eq!(variable(&manifest, "Line.Start")["address"], "%IX0.3");
    assert!(variable(&manifest, "Line.Eye").get("address").is_none());
}

#[spec_test(REQ_OIP_oip_026)]
fn write_when_any_variable_then_hold_false() {
    let manifest = manifest(&compile(LINE));
    for v in manifest["variables"].as_array().unwrap() {
        assert_eq!(v["hold"], false, "{}", v["name"]);
    }
}

#[spec_test(REQ_OIP_oip_027)]
fn write_when_read_only_then_constant() {
    let source = LINE.replace(
        "Label : STRING[10];",
        "Label : STRING[10]; END_VAR VAR CONSTANT Cap : INT := 10;",
    );
    let manifest = manifest(&compile(&source));
    assert_eq!(variable(&manifest, "Line.Cap")["constant"], true);
    assert!(variable(&manifest, "Line.Eye").get("constant").is_none());
}

#[spec_test(REQ_OIP_oip_028)]
fn write_when_string_then_length_and_no_form() {
    let manifest = manifest(&compile(LINE));
    let label = variable(&manifest, "Line.Label");
    assert_eq!(label["type"], "STRING");
    assert_eq!(label["length"], 20);
    assert!(label.get("form").is_none());
    assert!(variable(&manifest, "Line.Eye").get("length").is_none());
}

const TIMES: &str = "
PROGRAM Main
  VAR
    v_time : TIME; v_ltime : LTIME; v_tod : TOD; v_ltod : LTOD;
    v_date : DATE; v_ldate : LDATE; v_dt : DT; v_ldt : LDT;
  END_VAR
END_PROGRAM
";

#[spec_test(REQ_OIP_oip_036)]
fn write_when_time_and_date_types_then_ironplc_units_and_sizes() {
    let compiled = crate::common::compile_with(
        TIMES,
        ironplc_parser::options::CompilerOptions::from_dialect(
            ironplc_parser::options::Dialect::Iec61131_3Ed3,
        ),
    );
    let manifest = manifest(&compiled);
    for (name, unit, size) in [
        ("Main.v_time", "ms", 4),
        ("Main.v_ltime", "ms", 8),
        ("Main.v_tod", "ms", 4),
        ("Main.v_ltod", "ms", 8),
        ("Main.v_date", "d", 8),
        ("Main.v_ldate", "d", 8),
        ("Main.v_dt", "s", 8),
        ("Main.v_ldt", "s", 8),
    ] {
        let v = variable(&manifest, name);
        assert_eq!(v["unit"], unit, "{name}");
        assert_eq!(v["size"], size, "{name}");
    }
    assert!(variable(&manifest, "Main.v_time").get("length").is_none());
}

#[spec_test(REQ_OIP_oip_036)]
fn write_when_not_time_type_then_no_unit_or_size() {
    let manifest = manifest(&compile(LINE));
    assert!(variable(&manifest, "Line.Count").get("unit").is_none());
    assert!(variable(&manifest, "Line.Count").get("size").is_none());
}
