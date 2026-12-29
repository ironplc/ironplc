//! End-to-end tests for `--ignore-library` (see
//! `specs/design/ignored-library-references.md`).

use assert_cmd::cargo;
use assert_cmd::prelude::*;
use ironplc_test::shared_resource_path;
use predicates::prelude::*;
use spec_test_macro::spec_test;
use std::{path::PathBuf, process::Command};
use tempfile::NamedTempFile;

/// Spec-conformance requirements generated from the design docs listed in
/// `ironplc-cli/build.rs`. Referenced by `#[spec_test(REQ_CL_cli_NNN)]`.
#[allow(dead_code)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}

/// Meta-test: every `cli`-owned requirement has a `#[spec_test]` somewhere in
/// this crate's src/ or tests/. The build script populates `UNTESTED`.
#[test]
fn all_spec_requirements_have_tests() {
    assert!(
        spec_requirements::UNTESTED.is_empty(),
        "Requirements in spec with no conformance test: {:?}",
        spec_requirements::UNTESTED
    );
}

/// A TwinCAT project whose `.plcproj` references two libraries IronPLC does
/// not bundle, `NotBundledOne` and `NotBundledTwo`, and uses nothing from
/// either.
fn unused_references_project() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("test")
        .join("twincat_unused_references_project")
}

/// REQ-CL-cli-001: `check` and `compile` accept a repeatable
/// `--ignore-library <name>` and pass every name given to reference
/// resolution. The fixture's `.plcproj` references two libraries IronPLC does
/// not bundle and uses nothing from either.
#[spec_test(REQ_CL_cli_001)]
fn cli_spec_req_cl_001_ignore_library_repeatable_on_check_and_compile(
) -> Result<(), Box<dyn std::error::Error>> {
    let project = unused_references_project();
    let ignore_both = [
        "--ignore-library",
        "NotBundledOne",
        "--ignore-library",
        "NotBundledTwo",
    ];

    Command::new(cargo::cargo_bin!("ironplcc"))
        .arg("check")
        .args(ignore_both)
        .arg(&project)
        .assert()
        .success()
        .stdout(predicate::str::is_empty());

    let output = NamedTempFile::new()?;
    Command::new(cargo::cargo_bin!("ironplcc"))
        .arg("compile")
        .args(ignore_both)
        .arg("--output")
        .arg(output.path())
        .arg(&project)
        .assert()
        .success();
    assert!(std::fs::metadata(output.path())?.len() > 0);

    Ok(())
}

/// Each `--ignore-library` names one reference: the reference not named is
/// still reported as P6011, and naming none reports both.
#[test]
fn check_when_one_of_two_unused_references_ignored_then_other_reported(
) -> Result<(), Box<dyn std::error::Error>> {
    let project = unused_references_project();

    Command::new(cargo::cargo_bin!("ironplcc"))
        .arg("check")
        .arg("--ignore-library")
        .arg("NotBundledOne")
        .arg(&project)
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("P6011")
                .and(predicate::str::contains("NotBundledTwo"))
                .and(predicate::str::contains("NotBundledOne").not()),
        );

    Command::new(cargo::cargo_bin!("ironplcc"))
        .arg("check")
        .arg(&project)
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("NotBundledOne")
                .and(predicate::str::contains("NotBundledTwo")),
        );

    Ok(())
}

/// `--ignore-library` applies only to project-file references: it does not
/// cancel an explicit `--library` request (`REQ-CL-sources-006`), which still
/// reports P6011 for a library IronPLC does not bundle.
#[test]
fn check_when_library_also_ignored_then_explicit_activation_still_reported(
) -> Result<(), Box<dyn std::error::Error>> {
    Command::new(cargo::cargo_bin!("ironplcc"))
        .arg("check")
        .arg("--library")
        .arg("NotBundledOne")
        .arg("--ignore-library")
        .arg("NotBundledOne")
        .arg(shared_resource_path("first_steps.st"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("P6011").and(predicate::str::contains("NotBundledOne")));

    Ok(())
}
