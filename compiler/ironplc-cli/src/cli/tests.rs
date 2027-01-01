//! Tests of the command-line actions in `cli.rs`.

use std::ffi::OsStr;

use codespan_reporting::term::termcolor::{Buffer, ColorChoice};
use ironplc_test::shared_resource_path;
use rstest::rstest;

use ironplc_parser::options::CompilerOptions;

use crate::{
    cli::check, cli::compile, cli::tokenize, cli::OutputOptions, test_helpers::resource_path,
};

// The plain valid/syntax-error/semantic-error outcomes of check, echo,
// tokenize, and compile against the shared fixtures are asserted by the
// subprocess suite in tests/cli.rs, which pins the exit-code and
// stdout/stderr contract as well. The tests here cover what that suite
// cannot reach: directory input, the diagnostic-accumulation contract
// (the `problem_count` cases below), XML tokenize, container round-trip,
// and help-URL formatting.

/// Extracts the problem count from a command's failure message
/// (`"<Command> failed with N problem(s)"`). The count is the observable
/// that proves how many stages contributed diagnostics: a
/// discovery-only failure reports 1, while discovery + a real
/// analysis finding reports 2 or more.
fn problem_count(err: &str) -> usize {
    err.rsplit_once(" failed with ")
        .and_then(|(_, rest)| rest.strip_suffix(" problem(s)"))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("not a command failure message: {err}"))
}

#[test]
fn problem_help_url_when_diagnostic_then_url_tagged_for_cli() {
    use ironplc_dsl::core::SourceSpan;
    use ironplc_dsl::diagnostic::{Diagnostic, Label};
    use ironplc_problems::Problem;

    let diag = Diagnostic::problem(
        Problem::SyntaxError,
        Label::span(SourceSpan::default(), "some error".to_string()),
    )
    .with_source("compiler/analyzer/src/rule_example.rs", 42);

    let url = super::problem_help_url(&diag);
    assert!(url.contains("/reference/compiler/problems/"));
    assert!(url.contains("?version="));
    assert!(url.contains("&channel=cli"));
    assert!(url.contains("&file=compiler/analyzer/src/rule_example.rs"));
    assert!(url.contains("&line=42"));
}

/// Color needs a terminal that can show it and a user who has not refused it.
#[rstest]
#[case::terminal(true, None, Some("xterm"), ColorChoice::Always)]
#[case::terminal_without_term(true, None, None, ColorChoice::Always)]
#[case::empty_no_color(true, Some(""), Some("xterm"), ColorChoice::Always)]
#[case::no_color(true, Some("1"), Some("xterm"), ColorChoice::Never)]
#[case::dumb_terminal(true, None, Some("dumb"), ColorChoice::Never)]
#[case::not_a_terminal(false, None, Some("xterm"), ColorChoice::Never)]
fn color_choice_when_environment_then_expected(
    #[case] is_terminal: bool,
    #[case] no_color: Option<&str>,
    #[case] term: Option<&str>,
    #[case] expected: ColorChoice,
) {
    let choice = super::color_choice(is_terminal, no_color.map(OsStr::new), term.map(OsStr::new));
    assert_eq!(choice, expected);
}

#[rstest]
#[case::color(Buffer::ansi(), true)]
#[case::no_color(Buffer::no_color(), false)]
fn write_diagnostics_when_writer_then_escapes_only_with_color(
    #[case] mut writer: Buffer,
    #[case] expect_escapes: bool,
) {
    use ironplc_dsl::core::FileId;
    use ironplc_dsl::diagnostic::{Diagnostic, Label};
    use ironplc_problems::Problem;

    let diagnostic = Diagnostic::problem(
        Problem::SyntaxError,
        Label::file(FileId::from_string("main.st"), "some error"),
    );
    super::write_diagnostics(&mut writer, &[diagnostic], None);

    let text = String::from_utf8(writer.into_inner()).unwrap();
    assert!(text.contains("main.st"));
    assert_eq!(text.contains('\u{1b}'), expect_escapes);
}

#[test]
fn check_first_steps_dir_when_valid_syntax_then_ok() {
    let paths = vec![resource_path("set")];
    let result = check(&paths, CompilerOptions::default(), &[], &[], true);
    assert!(result.is_ok())
}

#[test]
fn check_when_plcproj_references_missing_file_then_error() {
    // Maintainer feedback on the PR that introduced discovery
    // continuing past one bad `.plcproj` entry: the missing
    // reference itself must still fail the overall command, even
    // though discovery no longer aborts because of it.
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("project.plcproj"),
        r#"<Project>
  <ItemGroup>
<Compile Include="MISSING.TcPOU" />
  </ItemGroup>
</Project>"#,
    )
    .unwrap();

    let paths = vec![dir.path().to_path_buf()];
    let result = check(&paths, CompilerOptions::default(), &[], &[], true);
    assert!(result.is_err())
}

#[test]
fn check_when_plcproj_named_as_file_argument_then_loads_its_sources() {
    // A manifest given by name resolves as a project rather than
    // being read as source text -- this is how a user says which
    // project they mean when a directory holds more than one.
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("A.st"),
        "PROGRAM A\nVAR\n    x : INT;\nEND_VAR\n    x := UNDECLARED_VAR;\nEND_PROGRAM",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("project.plcproj"),
        r#"<Project>
  <ItemGroup>
<Compile Include="A.st" />
  </ItemGroup>
</Project>"#,
    )
    .unwrap();

    let paths = vec![dir.path().join("project.plcproj")];
    let err = check(&paths, CompilerOptions::default(), &[], &[], true).unwrap_err();

    // Exactly the semantic error in A.st: the .plcproj resolved to
    // its sources instead of being parsed as Structured Text, which
    // would have produced a syntax error against the XML itself.
    assert_eq!(problem_count(&err), 1, "{err}");
}

#[test]
fn check_when_ambiguous_plcproj_directory_then_naming_one_resolves_it() {
    // Two .plcproj in one folder name no single project, so the
    // folder is enumerated as loose sources -- MISSING.TcPOU is never
    // looked for, because no project file was followed. Naming one
    // resolves that project, and its missing entry then fails.
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(dir.path().join("A.st"), "PROGRAM A\nEND_PROGRAM").unwrap();
    for name in ["AAA.plcproj", "ZZZ.plcproj"] {
        std::fs::write(
            dir.path().join(name),
            r#"<Project>
  <ItemGroup>
<Compile Include="A.st" />
<Compile Include="MISSING.TcPOU" />
  </ItemGroup>
</Project>"#,
        )
        .unwrap();
    }

    assert!(check(
        &[dir.path().to_path_buf()],
        CompilerOptions::default(),
        &[],
        &[],
        true
    )
    .is_ok());

    let named = vec![dir.path().join("ZZZ.plcproj")];
    let err = check(&named, CompilerOptions::default(), &[], &[], true).unwrap_err();
    assert_eq!(problem_count(&err), 1, "{err}");
}

#[test]
fn check_when_plcproj_has_valid_and_missing_entries_then_semantic_error_still_surfaces() {
    // The valid entry must still be loaded and checked -- not just
    // that the overall command fails (which a discovery-time-only
    // failure would also produce), but specifically that
    // project.semantic() actually ran against it. A.st here has a
    // real semantic error (an undeclared variable): if analysis
    // never ran, the failure message would report only the single
    // discovery problem -- a count of 2 or more is what
    // distinguishes "aborted before checking" from "checked, and
    // found a real bug".
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("A.st"),
        "PROGRAM A\nVAR\n    x : INT;\nEND_VAR\n    x := UNDECLARED_VAR;\nEND_PROGRAM",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("project.plcproj"),
        r#"<Project>
  <ItemGroup>
<Compile Include="A.st" />
<Compile Include="MISSING.TcPOU" />
  </ItemGroup>
</Project>"#,
    )
    .unwrap();

    let paths = vec![dir.path().to_path_buf()];
    let result = check(&paths, CompilerOptions::default(), &[], &[], true);
    let err = result.unwrap_err();
    assert!(
        problem_count(&err) >= 2,
        "expected the discovery problem AND a semantic problem, got: {err}"
    );
}

#[test]
fn check_when_plcproj_references_unbundled_library_then_still_runs_analysis() {
    // A project referencing a library IronPLC doesn't bundle (P6011)
    // must not prevent analysis of the project's own files -- same
    // reasoning as the missing-.plcproj-entry case above, for the
    // other kind of discovery-time diagnostic.
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("A.st"),
        "PROGRAM A\nVAR\n    x : INT;\nEND_VAR\n    x := UNDECLARED_VAR;\nEND_PROGRAM",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("project.plcproj"),
        r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
<Compile Include="A.st" />
<PlaceholderReference Include="NotBundled" />
  </ItemGroup>
</Project>"#,
    )
    .unwrap();

    let paths = vec![dir.path().to_path_buf()];
    let result = check(&paths, CompilerOptions::default(), &[], &[], true);
    let err = result.unwrap_err();
    assert!(
        problem_count(&err) >= 2,
        "expected the P6011 discovery problem AND a semantic problem, got: {err}"
    );
}

fn write_project(dir: &std::path::Path, name: &str, body: &str, references: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("A.st"), body).unwrap();
    std::fs::write(
        dir.join(format!("{name}.plcproj")),
        format!(
            r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <PropertyGroup><Name>{name}</Name></PropertyGroup>
  <ItemGroup>
<Compile Include="A.st" />
{references}
  </ItemGroup>
</Project>"#
        ),
    )
    .unwrap();
}

#[test]
fn check_when_referenced_project_also_named_then_no_missing_library_and_types_resolve() {
    let root = tempfile::TempDir::new().unwrap();
    let lib = root.path().join("lib");
    let app = root.path().join("app");
    write_project(
        &lib,
        "SiblingLib",
        "FUNCTION_BLOCK FB_Shared\nEND_FUNCTION_BLOCK",
        "",
    );
    write_project(
        &app,
        "App",
        "PROGRAM Main\nVAR\n    x : FB_Shared;\nEND_VAR\nEND_PROGRAM",
        r#"<PlaceholderReference Include="SiblingLib" />"#,
    );

    let result = check(
        &[app.clone(), lib],
        CompilerOptions::default(),
        &[],
        &[],
        true,
    );
    assert!(result.is_ok(), "{result:?}");

    // Without the sibling, the reference is reported as unbundled.
    let err = check(&[app], CompilerOptions::default(), &[], &[], true).unwrap_err();
    assert!(problem_count(&err) >= 1, "{err}");
}

#[test]
fn create_project_when_two_projects_then_analysis_knows_each_files_project() {
    use ironplc_dsl::core::{FileId, Id};
    use ironplc_project::project::Project;

    let root = tempfile::TempDir::new().unwrap();
    let lib = root.path().join("lib");
    let app = root.path().join("app");
    write_project(
        &lib,
        "SiblingLib",
        "FUNCTION_BLOCK FB_Shared\nEND_FUNCTION_BLOCK",
        "",
    );
    write_project(
        &app,
        "App",
        "PROGRAM Main\nVAR\n    x : FB_Shared;\nEND_VAR\nEND_PROGRAM",
        r#"<PlaceholderReference Include="SiblingLib" />"#,
    );

    let (mut project, _) = super::create_project(
        &[app.clone(), lib.clone()],
        CompilerOptions::default(),
        &[],
        &[],
    );
    project.semantic();

    let files = project.semantic_context().unwrap().library_files();
    let library_of = |dir: &std::path::Path| {
        let path = std::fs::canonicalize(dir.join("A.st")).unwrap();
        files.library_of(&FileId::from_path(&path)).cloned()
    };
    assert_eq!(library_of(&lib), Some(Id::from("SiblingLib")));
    assert_eq!(library_of(&app), Some(Id::from("App")));
}

#[test]
fn check_when_type_prefix_names_project_loaded_alongside_then_ok_else_error() {
    use ironplc_parser::options::Dialect;

    let root = tempfile::TempDir::new().unwrap();
    let lib = root.path().join("lib");
    write_project(
        &lib,
        "SiblingLib",
        "FUNCTION_BLOCK FB_Shared\nEND_FUNCTION_BLOCK",
        "",
    );
    let app_with = |name: &str, prefix: &str| {
        let app = root.path().join(name);
        write_project(
            &app,
            "App",
            &format!("PROGRAM Main\nVAR\n    x : {prefix}.FB_Shared;\nEND_VAR\nEND_PROGRAM"),
            r#"<PlaceholderReference Include="SiblingLib" />"#,
        );
        app
    };
    let options = CompilerOptions::from_dialect(Dialect::TwinCat);

    let named = app_with("named", "SiblingLib");
    let result = check(&[named, lib.clone()], options, &[], &[], true);
    assert!(result.is_ok(), "{result:?}");

    let unknown = app_with("unknown", "Nonsense");
    let (mut project, _) = super::create_project(&[unknown, lib], options, &[], &[]);
    let codes: Vec<String> = ironplc_project::project::Project::semantic(&mut project)
        .into_iter()
        .map(|diagnostic| diagnostic.code)
        .collect();
    assert_eq!(codes, ["P2046"]);
}

#[test]
fn tokenize_xml_when_valid_syntax_then_ok() {
    let paths = vec![resource_path("simple.xml")];
    let result = tokenize(&paths, CompilerOptions::default(), true);
    assert!(result.is_ok())
}

#[test]
fn compile_when_plcproj_references_unbundled_library_then_error_and_no_container() {
    // Codegen runs only on a project with no problems at all. A
    // discovery-time diagnostic (P6011, unbundled library) fails the
    // command AND suppresses the container: a failing command must
    // not leave behind a deployable artifact, even when the program
    // never calls anything from the unbundled library. (If P6011
    // should ever stop blocking compilation, the fix is diagnostic
    // severities -- make it a warning -- not a codegen exception.)
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("A.st"),
        "PROGRAM A\nVAR\n    x : INT;\nEND_VAR\n    x := 1;\nEND_PROGRAM",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("project.plcproj"),
        r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
  <ItemGroup>
<Compile Include="A.st" />
<PlaceholderReference Include="NotBundled" />
  </ItemGroup>
</Project>"#,
    )
    .unwrap();

    let paths = vec![dir.path().to_path_buf()];
    let output = tempfile::NamedTempFile::new().unwrap();
    let result = compile(
        &paths,
        output.path(),
        OutputOptions::default(),
        CompilerOptions::default(),
        &[],
        &[],
        true,
    );

    assert!(result.is_err());
    assert_eq!(output.path().metadata().unwrap().len(), 0);
}

#[test]
fn compile_when_output_is_valid_container_then_roundtrips() {
    let paths = vec![shared_resource_path("steel_thread.st")];
    let output = tempfile::NamedTempFile::new().unwrap();
    compile(
        &paths,
        output.path(),
        OutputOptions::default(),
        CompilerOptions::default(),
        &[],
        &[],
        true,
    )
    .unwrap();

    // Verify the output is a valid container by reading it back
    let mut file = std::fs::File::open(output.path()).unwrap();
    let container = ironplc_container::Container::read_from(&mut file).unwrap();
    assert_eq!(container.header.num_variables, 2);
    assert_eq!(container.header.num_functions, 2);
}

#[test]
fn compile_when_structured_variable_then_error() {
    use std::io::Write;

    let mut source = tempfile::NamedTempFile::new().unwrap();
    write!(
        source,
        "FUNCTION MY_FUNC : BOOL
  VAR_INPUT
  x : BYTE;
  END_VAR
  IF setup.EXTENDED_ASCII THEN
      MY_FUNC := TRUE;
  ELSE
      MY_FUNC := FALSE;
  END_IF;
  END_FUNCTION
  PROGRAM main
  VAR
  result : BOOL;
  END_VAR
  result := MY_FUNC(x := BYTE#65);
  END_PROGRAM"
    )
    .unwrap();

    let output = tempfile::NamedTempFile::new().unwrap();
    let result = compile(
        &[source.path().to_path_buf()],
        output.path(),
        OutputOptions::default(),
        CompilerOptions::default(),
        &[],
        &[],
        true,
    );
    assert!(result.is_err());
}
