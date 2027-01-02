//! Conformance tests for the configuration file
//! (`specs/design/project-configuration.md`).

use std::fs;

use ironplc_parser::options::{FTrigFirstCall, StringToNumFailure};
use rstest::rstest;
use spec_test_macro::spec_test;
use tempfile::TempDir;

use super::*;

/// A folder holding a configuration file with `text`.
fn folder_with(text: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join(CONFIGURATION_FILE), text).unwrap();
    dir
}

/// A folder holding a `.plcproj` that lists no files.
fn twincat_folder() -> TempDir {
    let dir = TempDir::new().unwrap();
    let plcproj = r#"<Project xmlns="http://schemas.microsoft.com/developer/msbuild/2003" />"#;
    fs::write(dir.path().join("Plc.plcproj"), plcproj).unwrap();
    dir
}

/// REQ-PC-sources-001: The nearest file, at the path or above it, is used.
#[spec_test(REQ_PC_sources_001)]
fn sources_spec_req_pc_001_nearest_file_is_used() {
    let dir = folder_with("profile = \"codesys\"");
    let inner = dir.path().join("inner");
    let deep = inner.join("deep");
    fs::create_dir_all(&deep).unwrap();
    let source = deep.join("main.st");
    fs::write(&source, "").unwrap();

    for path in [dir.path(), deep.as_path(), source.as_path()] {
        let configuration = Configuration::for_paths(&[path]).unwrap();
        assert_eq!(configuration.selection.profile, Some(Profile::Codesys));
    }

    fs::write(inner.join(CONFIGURATION_FILE), "profile = \"rusty\"").unwrap();
    let configuration = Configuration::for_paths(&[&source]).unwrap();
    assert_eq!(configuration.selection.profile, Some(Profile::Rusty));
}

/// REQ-PC-sources-002: Each key is a command-line option's name.
#[spec_test(REQ_PC_sources_002)]
fn sources_spec_req_pc_002_keys_are_command_line_options() {
    let selection = parse(
        r#"
profile = "twincat"
dialect = "iec61131-3-ed2"
base-set = "codesys"
allow-c-style-comments = true
policy-f-trig-first-call = "edge"
policy-default-string-length = 12
ignore-library = ["Tc3_Module"]
"#,
    )
    .unwrap();
    let configuration = Configuration {
        file: None,
        selection,
    };

    assert_eq!(configuration.selection.profile, Some(Profile::TwinCat));
    assert_eq!(
        configuration.ignored_libraries(vec![LibraryName::from("Given")]),
        [LibraryName::from("Tc3_Module"), LibraryName::from("Given")]
    );
    let options = configuration.compiler_options(Profile::TwinCat, None);
    assert!(options.allow_c_style_comments);
    assert!(!options.allow_pointer_to);
    assert_eq!(options.base_set, BaseSetName::Codesys);
    assert_eq!(options.policy_f_trig_first_call, FTrigFirstCall::Edge);
    assert_eq!(options.policy_default_string_length, 12);
    // What the file does not name stays the profile's.
    assert_eq!(
        options.policy_string_to_num_failure,
        StringToNumFailure::Zero
    );

    // The caller's dialect replaces the file's.
    let options = configuration.compiler_options(Profile::TwinCat, Some(Dialect::TwinCat));
    assert!(options.allow_pointer_to);
}

/// Every flag and policy has a key, so a new one cannot be left out.
#[test]
fn parse_when_each_flag_and_policy_then_accepted() {
    for flag in CompilerOptions::FEATURE_DESCRIPTORS {
        let text = format!("{} = true", flag.cli_flag.trim_start_matches('-'));
        assert_eq!(parse(&text).unwrap().flags, [flag.option_key], "{text}");
    }
    for policy in CompilerOptions::POLICY_DESCRIPTORS {
        for alternative in policy.alternatives {
            let key = policy.cli_flag.trim_start_matches('-');
            let text = format!("{key} = \"{alternative}\"");
            assert!(parse(&text).is_ok(), "{text}");
        }
    }
}

/// REQ-PC-sources-003: A file that cannot be used is P6014 on the file.
#[spec_test(REQ_PC_sources_003)]
fn sources_spec_req_pc_003_unusable_file_is_reported() {
    let dir = folder_with("profile = \"beckhoff\"");

    let error = Configuration::for_paths(&[dir.path()]).unwrap_err();

    assert_eq!(error.code, Problem::ProjectConfigurationInvalid.code());
    let file = dir.path().join(CONFIGURATION_FILE);
    assert_eq!(error.primary.file_id, FileId::from_path(&file));
    assert!(error.primary.message.contains("beckhoff"));
}

#[rstest]
#[case::syntax("profile =", "")]
#[case::unknown_key("proflie = \"twincat\"", "`proflie` is not an option")]
#[case::not_a_string("profile = 1", "`profile` must be a string")]
#[case::flag_disabled("allow-pointer-to = false", "can only be true")]
#[case::policy("policy-f-trig-first-call = \"maybe\"", "must be one of")]
#[case::length("policy-default-string-length = 65536", "from 0 to 65535")]
#[case::libraries("ignore-library = \"Tc3_Module\"", "array of library names")]
fn parse_when_invalid_then_says_why(#[case] text: &str, #[case] reason: &str) {
    let error = parse(text).unwrap_err();

    assert!(error.contains(reason), "{error}");
}

/// REQ-PC-sources-004: Paths share one configuration, and two files that
/// differ are reported.
#[spec_test(REQ_PC_sources_004)]
fn sources_spec_req_pc_004_paths_share_one_configuration() {
    let codesys = folder_with("profile = \"codesys\"");
    let same = folder_with("# The same options.\nprofile = \"codesys\"");
    let rusty = folder_with("profile = \"rusty\"");
    let none = TempDir::new().unwrap();

    let shared = Configuration::for_paths(&[none.path(), codesys.path(), same.path()]).unwrap();
    assert_eq!(shared.selection.profile, Some(Profile::Codesys));

    let error = Configuration::for_paths(&[codesys.path(), rusty.path()]).unwrap_err();
    assert_eq!(error.code, Problem::ProjectConfigurationInvalid.code());

    let absent = Configuration::for_paths(&[none.path()]).unwrap();
    assert_eq!(absent, Configuration::default());
}

/// REQ-PC-sources-005: A TwinCAT project with no file gets one that names
/// `twincat`, and no other folder or file is changed.
#[spec_test(REQ_PC_sources_005)]
fn sources_spec_req_pc_005_file_created_for_twincat_project_only() {
    let project = twincat_folder();
    let other = TempDir::new().unwrap();
    create_for_projects(&[project.path(), other.path()]);

    let created = Configuration::for_paths(&[project.path()]).unwrap();
    assert_eq!(created.selection.profile, Some(Profile::TwinCat));
    assert!(!other.path().join(CONFIGURATION_FILE).exists());

    // Naming the manifest puts the file beside it.
    let project = twincat_folder();
    create_for_projects(&[project.path().join("Plc.plcproj")]);
    assert!(project.path().join(CONFIGURATION_FILE).is_file());

    // The user's file stays as it is.
    let file = project.path().join(CONFIGURATION_FILE);
    fs::write(&file, "profile = \"codesys\"").unwrap();
    create_for_projects(&[project.path()]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "profile = \"codesys\"");
}
