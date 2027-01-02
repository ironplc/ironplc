use assert_cmd::cargo;
use assert_cmd::prelude::*;
use ironplc_test::shared_resource_path;
use predicates::prelude::*;
use std::{path::PathBuf, process::Command};
use tempfile::NamedTempFile;

pub fn path_to_test_resource(name: &'static str) -> PathBuf {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("resources");
    path.push("test");
    path.push(name);
    path
}

#[test]
fn check_when_not_a_file_then_err() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check").arg("test/file/doesnt/exist");
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("error"));

    Ok(())
}

#[test]
fn check_when_trace_log_and_not_a_file_then_err() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("-v")
        .arg("-v")
        .arg("-v")
        .arg("-v")
        .arg("check")
        .arg("test/file/doesnt/exist");
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("error"));

    Ok(())
}

#[test]
fn check_when_valid_file_then_ok() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check").arg(shared_resource_path("first_steps.st"));
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

#[test]
fn check_when_valid_file_8859_encoded_then_ok() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg(path_to_test_resource("first_steps_8859.st"));
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

#[test]
fn check_when_binary_encoded_then_error() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg(path_to_test_resource("binary_file.st"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("Check failed"));

    Ok(())
}

#[test]
fn check_when_syntax_error_file_then_err() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg(shared_resource_path("first_steps_syntax_error.st"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("Syntax error"));

    Ok(())
}

#[test]
fn check_when_semantic_error_file_then_err() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg(shared_resource_path("first_steps_semantic_error.st"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("Enumeration uses value"));

    Ok(())
}

/// A program that reads the errors gets text without escape codes.
#[test]
fn check_when_stderr_is_piped_then_no_escape_codes() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.env_remove("NO_COLOR")
        .env("TERM", "xterm-256color")
        .arg("check")
        .arg(shared_resource_path("first_steps_semantic_error.st"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("error[P").and(predicate::str::contains("\u{1b}").not()));

    Ok(())
}

/// Bit-string arithmetic is a vendor extension (ADR-0053): the default
/// dialect reports it as P4049.
#[test]
fn check_when_bit_string_arithmetic_and_default_dialect_then_err(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg(shared_resource_path("bit_string_arithmetic.st"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("P4049"));

    Ok(())
}

/// The CODESYS dialect enables `--allow-bit-string-arithmetic`.
#[test]
fn check_when_bit_string_arithmetic_and_codesys_dialect_then_ok(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("codesys")
        .arg(shared_resource_path("bit_string_arithmetic.st"));
    cmd.assert().success();

    Ok(())
}

/// The flag enables bit-string arithmetic on top of the default dialect.
#[test]
fn check_when_bit_string_arithmetic_and_allow_flag_then_ok(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--allow-bit-string-arithmetic")
        .arg(shared_resource_path("bit_string_arithmetic.st"));
    cmd.assert().success();

    Ok(())
}

#[test]
fn echo_when_valid_file_then_ok() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("echo").arg(shared_resource_path("first_steps.st"));
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("END_CONFIGURATION"));

    Ok(())
}

#[test]
fn echo_when_syntax_error_file_then_err() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    // A source that fails to parse contributes nothing to the echoed
    // stream -- its diagnostics go to stderr like every other command's.
    cmd.arg("echo")
        .arg(shared_resource_path("first_steps_syntax_error.st"));
    cmd.assert()
        .failure()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("Expected"));

    Ok(())
}

#[test]
fn echo_when_semantic_error_file_then_ok() -> Result<(), Box<dyn std::error::Error>> {
    // For echo, we are only asking if we could parse, not if it is semantically
    // valid, so a semantic problem should not be an error.
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("echo")
        .arg(shared_resource_path("first_steps_semantic_error.st"));
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("END_CONFIGURATION"));

    Ok(())
}

#[test]
fn echo_when_types_then_writes_conversion_comment() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("main.st");
    std::fs::write(
        &source,
        "PROGRAM main VAR d : DINT; l : LINT; b : BOOL; END_VAR b := l > d; END_PROGRAM",
    )?;

    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));
    cmd.arg("echo").arg("--types").arg(&source);
    cmd.assert().success().stdout(predicate::str::contains(
        "b := ( l (* LINT *) > d (* DINT -> LINT *) ) (* BOOL *) ;",
    ));

    Ok(())
}

#[test]
fn echo_when_types_and_twincat_profile_then_base_set_declarations_not_rendered(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("main.st");
    std::fs::write(
        &source,
        "PROGRAM main VAR s : STRING; END_VAR s := BOOL_TO_STRING(TRUE); END_PROGRAM",
    )?;

    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));
    cmd.arg("echo")
        .arg("--types")
        .arg("--profile")
        .arg("twincat")
        .arg(&source);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains(
            "s := BOOL_TO_STRING ( IN := BOOL#TRUE (* CONSTANT BOOL *) ) (* STRING *) ;",
        ))
        .stdout(predicate::str::contains("FUNCTION BOOL_TO_STRING").not());

    Ok(())
}

#[test]
fn echo_when_types_and_library_then_library_declarations_not_rendered(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("main.st");
    std::fs::write(
        &source,
        "PROGRAM main VAR a : LREAL; END_VAR a := LTRUNC(2.8); END_PROGRAM",
    )?;

    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));
    cmd.arg("echo")
        .arg("--types")
        .arg("--library")
        .arg("Tc2_Math")
        .arg(&source);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("LTRUNC"))
        .stdout(predicate::str::contains("FUNCTION LTRUNC").not());

    Ok(())
}

#[test]
fn echo_when_types_and_semantic_error_then_renders_and_err(
) -> Result<(), Box<dyn std::error::Error>> {
    // An analysis problem is reported, and what was resolved is still shown.
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("main.st");
    std::fs::write(
        &source,
        "PROGRAM main VAR i : INT; s : STRING; END_VAR i := i + 1; i := s; END_PROGRAM",
    )?;

    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));
    cmd.arg("echo").arg("--types").arg(&source);
    cmd.assert().failure().stdout(predicate::str::contains(
        "i := ( i (* INT *) + 1 (* CONSTANT INT *) ) (* INT *) ;",
    ));

    Ok(())
}

#[test]
fn echo_when_library_without_types_then_err() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("echo")
        .arg("--library")
        .arg("Tc2_Math")
        .arg(shared_resource_path("first_steps.st"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("--types"));

    Ok(())
}

#[test]
fn tokenize_when_valid_file_then_ok() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("tokenize")
        .arg(shared_resource_path("first_steps.st"));
    cmd.assert().success().stdout(predicate::str::contains(
        "Type: EndConfiguration, Value: \'END_CONFIGURATION\', At: Ln 175,Col 0",
    ));

    Ok(())
}

#[test]
fn compile_when_valid_file_then_creates_output() -> Result<(), Box<dyn std::error::Error>> {
    let output = NamedTempFile::new()?;
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("compile")
        .arg(shared_resource_path("steel_thread.st"))
        .arg("--output")
        .arg(output.path());
    cmd.assert().success().stdout(predicate::str::is_empty());

    assert!(output.path().metadata()?.len() > 0);

    Ok(())
}

#[test]
fn compile_when_short_output_flag_then_creates_output() -> Result<(), Box<dyn std::error::Error>> {
    let output = NamedTempFile::new()?;
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("compile")
        .arg(shared_resource_path("steel_thread.st"))
        .arg("-o")
        .arg(output.path());
    cmd.assert().success().stdout(predicate::str::is_empty());

    assert!(output.path().metadata()?.len() > 0);

    Ok(())
}

#[test]
fn compile_when_output_is_input_then_fails_without_modifying_source(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("input.st");
    let original = std::fs::read(shared_resource_path("steel_thread.st"))?;
    std::fs::write(&source, &original)?;
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("compile").arg(&source).arg("--output").arg(&source);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("P6009"));

    // The source must be preserved byte-for-byte when the write is rejected.
    assert_eq!(std::fs::read(&source)?, original);

    Ok(())
}

#[test]
fn compile_when_output_is_input_via_relative_path_then_fails_without_modifying_source(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("input.st");
    let original = std::fs::read(shared_resource_path("steel_thread.st"))?;
    std::fs::write(&source, &original)?;
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    // Input is a relative path and output is the absolute path to the same
    // file. Canonicalization must recognize these as the same file.
    cmd.current_dir(temp.path())
        .arg("compile")
        .arg("input.st")
        .arg("--output")
        .arg(&source);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("P6009"));

    assert_eq!(std::fs::read(&source)?, original);

    Ok(())
}

#[test]
fn compile_when_syntax_error_then_err() -> Result<(), Box<dyn std::error::Error>> {
    let output = NamedTempFile::new()?;
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("compile")
        .arg(shared_resource_path("first_steps_syntax_error.st"))
        .arg("--output")
        .arg(output.path());
    cmd.assert().failure();

    Ok(())
}

#[test]
fn compile_when_missing_output_then_err() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("compile")
        .arg(shared_resource_path("steel_thread.st"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("--output"));

    Ok(())
}

/// Copies a directory tree, used to derive a modified variant of a checked-in
/// fixture without mutating the fixture itself.
fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// End-to-end validation of the compatibility-library mechanism against a
/// realistic TwinCAT solution layout (`.sln` -> `.tsproj` -> `.plcproj` ->
/// `POUs/*.TcPOU`), modeled on the minimal real project provided on issue
/// #1199 (same structure and `VAR CONSTANT ... := PI/180.0` shape,
/// independently authored logic). The `.plcproj` references `Tc2_System`
/// (`REQ-CL-sources-001`), so `PI` must resolve and fold in the constant
/// initializer (`REQ-CL-analyzer-003`) with no `--library` flag — activation
/// comes from the project file alone.
#[test]
fn check_when_twincat_solution_references_tc2_system_then_ok(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(path_to_test_resource("twincat_tc2_system_solution"));
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

/// Negative control for the test above: the identical solution with the
/// `<PlaceholderReference>` removed from the `.plcproj` must fail — the
/// `PI/180.0` initializer no longer reduces to a constant (P4038) because
/// `PI` is unknown. Libraries are dormant by default
/// (`REQ-CL-analyzer-001`), so this proves the passing test passes *because
/// of* the library reference, not because `PI` is a compiler builtin.
#[test]
fn check_when_twincat_solution_library_reference_removed_then_pi_undefined(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    copy_dir_recursive(
        &path_to_test_resource("twincat_tc2_system_solution"),
        temp.path(),
    )?;

    let plcproj = temp
        .path()
        .join("TurntableSolution")
        .join("PlcTurntable")
        .join("PlcTurntable.plcproj");
    let content = std::fs::read_to_string(&plcproj)?;
    let start = content
        .find("<PlaceholderReference")
        .expect("fixture .plcproj must contain a PlaceholderReference element");
    let end_tag = "</PlaceholderReference>";
    let end = content
        .find(end_tag)
        .expect("fixture .plcproj must close the PlaceholderReference element")
        + end_tag.len();
    std::fs::write(
        &plcproj,
        format!("{}{}", &content[..start], &content[end..]),
    )?;

    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(temp.path());
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("P4038").and(predicate::str::contains("PI")));

    Ok(())
}

/// The `twincat` base set end to end (REQ-BSD-project-001): a TwinCAT
/// solution whose `.plcproj` declares **no** library references, whose `MAIN`
/// calls `BOOL_TO_STRING`, a conversion operator TwinCAT has in every
/// project. The `twincat` profile selects the base set that declares it.
#[test]
fn check_when_twincat_solution_has_no_references_then_builtins_resolve(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(path_to_test_resource("twincat_builtins_solution"));
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

/// The same solution with an IEC base set: discovering the `.plcproj`
/// activates nothing it does not reference, so `BOOL_TO_STRING` is
/// undeclared (REQ-BSD-sources-005).
#[test]
fn check_when_twincat_solution_and_iec_profile_then_bool_to_string_undeclared(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("iec61131-3-ed2")
        .arg(path_to_test_resource("twincat_builtins_solution"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("BOOL_TO_STRING"));

    Ok(())
}

/// A single file with no project: `BOOL_TO_STRING` is declared with the
/// `twincat` profile and not without it (REQ-BSD-project-001), and
/// `--library Tc2_BuiltIns` names no bundled library (P6011).
#[test]
fn check_when_bare_source_calls_bool_to_string_then_requires_twincat_profile(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("main.st");
    std::fs::write(
        &source,
        "PROGRAM main VAR s : STRING; END_VAR s := BOOL_TO_STRING(TRUE); END_PROGRAM",
    )?;

    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));
    cmd.arg("check").arg(&source);
    cmd.assert().failure();

    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));
    cmd.arg("check")
        .arg("--library")
        .arg("Tc2_BuiltIns")
        .arg(&source);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("P6011"));

    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));
    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(&source);
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

/// A TwinCAT project whose `MAIN` initializes an `INT` and an alias of
/// `INT` from a constant of a `{attribute 'qualified_only'}` GVL, reached
/// through the GVL's name (`GVL.cLimit`). The GVL's name comes from its
/// `.TcGVL` object, so this goes through the whole path a project takes.
#[test]
fn check_when_twincat_initializer_names_gvl_constant_through_gvl_then_ok(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(path_to_test_resource("twincat_gvl_constant_project/PlcGvl"));
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

/// `Tc2_Math` activation from the project file alone: a realistic TwinCAT
/// solution whose `.plcproj` declares a `<PlaceholderReference>` to
/// `Tc2_Math`, whose `MAIN` calls all five library functions (`LTRUNC`,
/// `LMOD`, `MODABS`, `FRAC`, `FLOOR`). The check passes with no `--library` flag —
/// activation comes from the reference, matching how real TwinCAT projects
/// state their `Tc2_Math` dependency.
#[test]
fn check_when_twincat_solution_references_tc2_math_then_ok(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(path_to_test_resource("twincat_tc2_math_solution"));
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

/// Negative control for the test above: the identical solution with the
/// `<PlaceholderReference>` removed must fail — `Tc2_Math` is
/// reference-activated only (dormant by default, never implicit), so the
/// five function names no longer resolve.
#[test]
fn check_when_twincat_solution_tc2_math_reference_removed_then_undefined(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    copy_dir_recursive(
        &path_to_test_resource("twincat_tc2_math_solution"),
        temp.path(),
    )?;

    let plcproj = temp
        .path()
        .join("AxisSolution")
        .join("PlcAxis")
        .join("PlcAxis.plcproj");
    let content = std::fs::read_to_string(&plcproj)?;
    let start = content
        .find("<PlaceholderReference")
        .expect("fixture .plcproj must contain a PlaceholderReference element");
    let end_tag = "</PlaceholderReference>";
    let end = content
        .find(end_tag)
        .expect("fixture .plcproj must close the PlaceholderReference element")
        + end_tag.len();
    std::fs::write(
        &plcproj,
        format!("{}{}", &content[..start], &content[end..]),
    )?;

    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(temp.path());
    cmd.assert().failure();

    Ok(())
}

/// End-to-end coverage for TwinCAT `<Method>` elements: a realistic solution
/// whose `FB_Motor.TcPOU` declares `SetSpeed` and `Stop` as sibling
/// `<Method>` elements, and whose `MAIN` calls both. Before the method
/// elements were read, this reported P4046 against a method declared in the
/// very file being checked.
#[test]
fn check_when_twincat_solution_declares_pou_methods_then_ok(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(path_to_test_resource("twincat_method_solution"));
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

/// Copies `twincat_method_solution` into a temporary directory and gives its
/// `MAIN` program a `<Method>` and a `<Property>`, siblings after its
/// `<Implementation>` as TwinCAT stores them.
fn twincat_solution_with_program_members() -> Result<tempfile::TempDir, Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    copy_dir_recursive(
        &path_to_test_resource("twincat_method_solution"),
        temp.path(),
    )?;
    let main = temp
        .path()
        .join("MotorSolution")
        .join("PlcMotor")
        .join("POUs")
        .join("MAIN.TcPOU");
    let content = std::fs::read_to_string(&main)?;
    let members = r#"    <Method Name="Restart" Id="{e5a1c937-4d0b-4f28-86e3-2c9b7f1a0d54}">
      <Declaration><![CDATA[METHOD Restart
]]></Declaration>
      <Implementation>
        <ST><![CDATA[motor.Stop();]]></ST>
      </Implementation>
    </Method>
    <Property Name="Running" Id="{7b2f9e04-c816-4d3a-a057-f4e1b8d29c63}">
      <Declaration><![CDATA[PROPERTY Running : BOOL
]]></Declaration>
      <Get Name="Get" Id="{1f6d0a83-9e42-4b7c-8d15-a3c9e7f20b46}">
        <Declaration><![CDATA[VAR
END_VAR
]]></Declaration>
        <Implementation>
          <ST><![CDATA[Running := TRUE;]]></ST>
        </Implementation>
      </Get>
    </Property>
  </POU>"#;
    assert_eq!(
        content.matches("</POU>").count(),
        1,
        "fixture MAIN.TcPOU must close its POU once"
    );
    std::fs::write(&main, content.replace("  </POU>", members))?;
    Ok(temp)
}

/// End-to-end coverage for a TwinCAT PROGRAM with `<Method>` and
/// `<Property>` elements: the solution's `MAIN` declares both, and the
/// TwinCAT dialect allows members in a program.
#[test]
fn check_when_twincat_solution_program_declares_members_then_ok(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = twincat_solution_with_program_members()?;
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(temp.path());
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

/// The same solution compiles to a container: the program's members are
/// read and checked, and its body and the block's methods are compiled.
#[test]
fn compile_when_twincat_solution_program_declares_members_then_creates_output(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = twincat_solution_with_program_members()?;
    let output = temp.path().join("solution.iplc");
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("compile")
        .arg("--profile")
        .arg("twincat")
        .arg(temp.path())
        .arg("--output")
        .arg(&output);
    cmd.assert().success();
    assert!(output.exists());

    Ok(())
}

/// A PLCopen XML program with an instance of a function block from the same
/// file, which a `<derived>` type names, checks: the instance is resolved as
/// a function block instance, so the block is compiled.
#[test]
fn check_when_plcopen_program_instantiates_plcopen_block_then_ok(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check").arg(path_to_test_resource("simple.xml"));
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

/// The same file compiles to a container.
#[test]
fn compile_when_plcopen_program_instantiates_plcopen_block_then_creates_output(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let output = temp.path().join("simple.iplc");
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("compile")
        .arg(path_to_test_resource("simple.xml"))
        .arg("--output")
        .arg(&output);
    cmd.assert().success();
    assert!(output.exists());

    Ok(())
}

/// End-to-end coverage for methods and properties in a PLCopen XML file as
/// CODESYS exports them, in each POU's `<addData>`: the function block
/// declares a method, a PRIVATE method and a property, and the program a
/// method. The CODESYS dialect allows all of them.
#[test]
fn check_when_codesys_plcopen_members_and_codesys_dialect_then_ok(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("codesys")
        .arg(path_to_test_resource("codesys_members.xml"));
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

/// Without `--allow-fb-inheritance` each member read from the file is
/// reported (P4107) rather than silently dropped.
#[test]
fn check_when_codesys_plcopen_members_and_default_dialect_then_p4107(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg(path_to_test_resource("codesys_members.xml"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("P4107"));

    Ok(())
}

/// Edition 3 allows the function block's members but not the program's
/// method (P4108).
#[test]
fn check_when_codesys_plcopen_members_and_ed3_dialect_then_p4108(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("iec61131-3-ed3")
        .arg(path_to_test_resource("codesys_members.xml"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("P4108").and(predicate::str::contains("P4107").not()));

    Ok(())
}

/// End-to-end coverage for a real TwinCAT `.TcIO` interface file: a
/// realistic solution whose `I_Drivable.TcIO` declares a bare
/// `INTERFACE`, and whose `FB_Axis.TcPOU` `IMPLEMENTS` it. Both are
/// accepted, so the check passes: the `.TcIO` file is discovered and
/// parsed through the real CLI pipeline, and the interface resolves as the
/// type `FB_Axis` implements. Before `<Itf>` elements were read, `.TcIO`
/// files were only ever exercised via inline XML string literals, never a
/// real file discovered and parsed through the CLI.
#[test]
fn check_when_twincat_solution_declares_interface_then_ok() -> Result<(), Box<dyn std::error::Error>>
{
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(path_to_test_resource("twincat_interface_solution"));
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

/// `Tc2_Utilities` activation from the project file alone: a realistic
/// TwinCAT solution whose `.plcproj` declares `<PlaceholderReference>`s to
/// `Tc2_Standard`, `Tc2_System` and `Tc2_Utilities`, whose `MAIN` calls
/// `LREAL_TO_FMTSTR`, the four `*_TO_HEXSTR` functions, `F_LTrim` and
/// `F_RTrim` by name, as TcUnit does. The check passes
/// with no `--library` flag — activation comes from the reference, matching
/// how real TwinCAT projects state their `Tc2_Utilities` dependency.
#[test]
fn check_when_twincat_solution_references_tc2_utilities_then_ok(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(path_to_test_resource("twincat_tc2_utilities_solution"));
    cmd.assert().success().stdout(predicate::str::is_empty());

    Ok(())
}

/// Negative control for the test above: the identical solution with the
/// `Tc2_Utilities` `<PlaceholderReference>` removed (the other references
/// stay) must fail — `Tc2_Utilities` is reference-activated only (dormant
/// by default, never implicit), so its functions no longer resolve.
#[test]
fn check_when_twincat_solution_tc2_utilities_reference_removed_then_undefined(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    copy_dir_recursive(
        &path_to_test_resource("twincat_tc2_utilities_solution"),
        temp.path(),
    )?;

    let plcproj = temp
        .path()
        .join("FormatSolution")
        .join("PlcFormat")
        .join("PlcFormat.plcproj");
    let content = std::fs::read_to_string(&plcproj)?;
    let start = content
        .find("<PlaceholderReference Include=\"Tc2_Utilities\">")
        .expect("fixture .plcproj must reference Tc2_Utilities");
    let end_tag = "</PlaceholderReference>";
    let end = start
        + content[start..]
            .find(end_tag)
            .expect("fixture .plcproj must close the Tc2_Utilities reference")
        + end_tag.len();
    std::fs::write(
        &plcproj,
        format!("{}{}", &content[..start], &content[end..]),
    )?;

    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(temp.path());
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("P4017"))
        .stderr(predicate::str::contains("function=LREAL_TO_FMTSTR"))
        .stderr(predicate::str::contains("function=BYTE_TO_HEXSTR"));

    Ok(())
}

#[test]
fn version_then_ok() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("version");

    cmd.assert()
        .success()
        .stdout(predicate::str::starts_with("ironplcc version "));

    Ok(())
}

#[test]
fn check_when_array_element_type_undeclared_then_p2013() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg(path_to_test_resource("undeclared_array_element_type.st"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("P2013"));

    Ok(())
}

#[test]
fn check_when_twincat_pointer_target_undeclared_then_p2011(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("check")
        .arg("--profile")
        .arg("twincat")
        .arg(path_to_test_resource("undeclared_pointer_target_type.st"));
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("P2011"));

    Ok(())
}

#[test]
fn compile_when_twincat_array_element_type_undeclared_then_p2013(
) -> Result<(), Box<dyn std::error::Error>> {
    let output = NamedTempFile::new()?;
    let mut cmd = Command::new(cargo::cargo_bin!("ironplcc"));

    cmd.arg("compile")
        .arg("--profile")
        .arg("twincat")
        .arg(path_to_test_resource("undeclared_array_element_type.st"))
        .arg("--output")
        .arg(output.path());
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("P2013"));

    Ok(())
}
