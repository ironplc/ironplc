//! `compile --output-format oip`
//! (`specs/design/oip-controller-module.md` §1, `REQ-OIP-cli-*`).

use std::path::PathBuf;

use ironplc_parser::options::{CompilerOptions, Profile};
use spec_test_macro::spec_test;

use super::{compile, OutputFormat, OutputOptions};

const PROGRAM: &str = "
PROGRAM Main
  VAR_INPUT a : INT; END_VAR
  VAR_OUTPUT b : INT; END_VAR
  b := a * 2;
END_PROGRAM
";

/// Writes `source` to `main.st` in `dir` and compiles it to `line.<ext>` in
/// `format`, returning the result and the output path given.
fn run(
    dir: &tempfile::TempDir,
    source: &str,
    format: OutputFormat,
    ext: &str,
) -> (Result<(), String>, PathBuf) {
    run_with_fuel(dir, source, format, ext, None)
}

/// [`run`], with `--oip-fuel-per-scan` set to `fuel`.
fn run_with_fuel(
    dir: &tempfile::TempDir,
    source: &str,
    format: OutputFormat,
    ext: &str,
    fuel: Option<u64>,
) -> (Result<(), String>, PathBuf) {
    let source_path = dir.path().join("main.st");
    std::fs::write(&source_path, source).unwrap();
    let output = dir.path().join(format!("line.{ext}"));
    let result = compile(
        &[source_path],
        &output,
        OutputOptions {
            format,
            oip_fuel_per_scan: fuel,
        },
        CompilerOptions::default(),
        &[],
        &[],
        true,
    );
    (result, output)
}

#[spec_test(REQ_OIP_cli_001)]
fn compile_when_oip_format_then_writes_wasm_and_json_and_no_iplc() {
    let dir = tempfile::tempdir().unwrap();
    let (result, _) = run(&dir, PROGRAM, OutputFormat::Oip, "wasm");
    result.unwrap();
    let wasm = std::fs::read(dir.path().join("line.wasm")).unwrap();
    assert_eq!(&wasm[..4], b"\0asm");
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join("line.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["oip"], 1);
    assert!(!dir.path().join("line.iplc").exists());
}

/// The output format is independent of the profile, `oip` included
/// (ADR-0075, decision 13).
#[test]
fn compile_when_oip_format_and_any_profile_then_writes_module() {
    for profile in Profile::ALL {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("main.st");
        std::fs::write(&source, PROGRAM).unwrap();
        compile(
            &[source],
            &dir.path().join("line.wasm"),
            OutputOptions {
                format: OutputFormat::Oip,
                oip_fuel_per_scan: None,
            },
            CompilerOptions::from_profile(*profile),
            &[],
            &[],
            true,
        )
        .unwrap_or_else(|error| panic!("{profile}: {error}"));
        assert!(dir.path().join("line.wasm").exists(), "{profile}");
    }
}

#[spec_test(REQ_OIP_cli_001)]
fn compile_when_oip_format_and_other_extension_then_named_by_stem() {
    let dir = tempfile::tempdir().unwrap();
    let (result, _) = run(&dir, PROGRAM, OutputFormat::Oip, "out");
    result.unwrap();
    assert!(dir.path().join("line.wasm").exists());
    assert!(dir.path().join("line.json").exists());
    assert!(!dir.path().join("line.out").exists());
}

#[spec_test(REQ_OIP_cli_002)]
fn compile_when_iplc_format_then_writes_container_only() {
    let dir = tempfile::tempdir().unwrap();
    let (result, output) = run(&dir, PROGRAM, OutputFormat::Iplc, "iplc");
    result.unwrap();
    let mut file = std::fs::File::open(&output).unwrap();
    assert!(ironplc_container::Container::read_from(&mut file).is_ok());
    assert!(!dir.path().join("line.wasm").exists());
    assert!(!dir.path().join("line.json").exists());
}

#[spec_test(REQ_OIP_cli_002)]
fn output_format_when_not_given_then_iplc() {
    assert_eq!(OutputFormat::default(), OutputFormat::Iplc);
}

#[spec_test(REQ_OIP_cli_003)]
fn compile_when_program_fails_then_writes_neither_file() {
    let dir = tempfile::tempdir().unwrap();
    let (result, _) = run(
        &dir,
        "PROGRAM Main\n  b := ;\nEND_PROGRAM\n",
        OutputFormat::Oip,
        "wasm",
    );
    assert!(result.is_err());
    assert!(!dir.path().join("line.wasm").exists());
    assert!(!dir.path().join("line.json").exists());
}

#[spec_test(REQ_OIP_cli_003)]
fn compile_when_oip_output_not_possible_then_p9005_and_neither_file() {
    let dir = tempfile::tempdir().unwrap();
    let (result, _) = run(
        &dir,
        "PROGRAM Main\n  VAR r : STRING[20000]; END_VAR\nEND_PROGRAM\n",
        OutputFormat::Oip,
        "wasm",
    );
    assert!(result.is_err());
    assert!(!dir.path().join("line.wasm").exists());
    assert!(!dir.path().join("line.json").exists());
}

/// The fuel budget in the payload of the module at `path`: the eight bytes
/// after the payload's magic and version, found by the payload's magic.
fn payload_fuel(path: &std::path::Path) -> u64 {
    let wasm = std::fs::read(path).unwrap();
    let at = wasm
        .windows(4)
        .rposition(|w| w == b"IOPL")
        .expect("the module holds a payload");
    u64::from_le_bytes(wasm[at + 6..at + 14].try_into().unwrap())
}

#[spec_test(REQ_OIP_cli_004)]
fn compile_when_fuel_option_then_payload_carries_that_budget() {
    let dir = tempfile::tempdir().unwrap();
    let (result, _) = run_with_fuel(&dir, PROGRAM, OutputFormat::Oip, "wasm", Some(4321));
    result.unwrap();
    assert_eq!(payload_fuel(&dir.path().join("line.wasm")), 4321);
}

#[spec_test(REQ_OIP_cli_004)]
fn compile_when_no_fuel_option_then_payload_carries_default() {
    let dir = tempfile::tempdir().unwrap();
    let (result, _) = run(&dir, PROGRAM, OutputFormat::Oip, "wasm");
    result.unwrap();
    assert_eq!(
        payload_fuel(&dir.path().join("line.wasm")),
        ironplc_oip::OipOptions::default().fuel_per_scan
    );
}

#[spec_test(REQ_OIP_cli_004)]
fn compile_when_fuel_option_without_oip_format_then_refused_and_nothing_written() {
    let dir = tempfile::tempdir().unwrap();
    let (result, output) = run_with_fuel(&dir, PROGRAM, OutputFormat::Iplc, "iplc", Some(10));
    assert!(result.is_err());
    assert!(!output.exists());
}
