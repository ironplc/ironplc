//! Tests of the command-line arguments.

use super::*;
use clap::ValueEnum;

#[test]
fn clap_dialect_value_variants_when_compared_then_matches_dialect_all() {
    let clap_variants: Vec<Dialect> = ClapDialect::value_variants().iter().map(|c| c.0).collect();
    assert_eq!(clap_variants.as_slice(), Dialect::ALL);
}

/// Guards the hand-maintained `FileArgs` flag list against drifting out of
/// sync with the compiler's `FEATURE_DESCRIPTORS`: every dialect flag must be
/// reachable via its `--allow-*` CLI form and wired through to
/// `CompilerOptions`. clap needs a static field per arg, so the list cannot
/// be derived — but this test makes an omission fail CI instead of shipping.
#[test]
fn file_args_when_each_dialect_flag_cli_form_passed_then_option_enabled() {
    #[derive(Parser)]
    struct TestCli {
        #[command(flatten)]
        file_args: FileArgs,
    }

    for fd in CompilerOptions::FEATURE_DESCRIPTORS {
        let cli = TestCli::try_parse_from(["ironplcc", fd.cli_flag]).unwrap_or_else(|e| {
            panic!(
                "CLI does not accept `{}` (for CompilerOptions.{}): {e}",
                fd.cli_flag, fd.option_key
            )
        });
        let options = cli.file_args.compiler_options();
        assert_eq!(
            options.get_flag_by_key(fd.option_key),
            Some(true),
            "`{}` parsed but did not enable CompilerOptions.{}",
            fd.cli_flag,
            fd.option_key
        );
    }
}

/// Guards the hand-maintained `FileArgs` policy list the same way: every
/// behavior policy must be settable to each of its alternatives via its
/// `--policy-*` CLI form, and a policy flag replaces the profile's own
/// selection rather than merely enabling.
#[test]
fn file_args_when_each_policy_alternative_passed_then_option_selected() {
    #[derive(Parser)]
    struct TestCli {
        #[command(flatten)]
        file_args: FileArgs,
    }

    for pd in CompilerOptions::POLICY_DESCRIPTORS {
        for alt in pd.alternatives {
            // `--dialect codesys` selects a non-default alternative for
            // every policy, so the flag is proven to replace it.
            let cli =
                TestCli::try_parse_from(["ironplcc", "--dialect", "codesys", pd.cli_flag, alt])
                    .unwrap_or_else(|e| {
                        panic!(
                            "CLI does not accept `{} {alt}` (for CompilerOptions.{}): {e}",
                            pd.cli_flag, pd.option_key
                        )
                    });
            let options = cli.file_args.compiler_options();
            assert_eq!(
                options.get_policy_by_key(pd.option_key),
                Some(*alt),
                "`{} {alt}` parsed but did not select it for CompilerOptions.{}",
                pd.cli_flag,
                pd.option_key
            );
        }
    }
}

#[test]
fn file_args_when_no_policy_flag_then_profile_selection_kept() {
    #[derive(Parser)]
    struct TestCli {
        #[command(flatten)]
        file_args: FileArgs,
    }
    let cli = TestCli::try_parse_from(["ironplcc", "--profile", "twincat"]).unwrap();
    let options = cli.file_args.compiler_options();
    assert_eq!(
        options.policy_string_to_num_non_numeric,
        StringToNumNonNumeric::IgnoreTrailing
    );
    assert_eq!(
        options.policy_string_to_num_failure,
        StringToNumFailure::Zero
    );
}

#[test]
fn file_args_when_unknown_policy_alternative_then_rejected() {
    #[derive(Parser)]
    struct TestCli {
        #[command(flatten)]
        file_args: FileArgs,
    }
    let result = TestCli::try_parse_from(["ironplcc", "--policy-string-to-num-failure", "wrap"]);
    assert!(result.is_err());
}

#[test]
fn file_args_when_default_string_length_passed_then_replaces_profile_selection() {
    #[derive(Parser)]
    struct TestCli {
        #[command(flatten)]
        file_args: FileArgs,
    }
    let cli = TestCli::try_parse_from([
        "ironplcc",
        "--profile",
        "twincat",
        CompilerOptions::DEFAULT_STRING_LENGTH_POLICY.cli_flag,
        "1000",
    ])
    .unwrap();
    assert_eq!(
        cli.file_args
            .compiler_options()
            .policy_default_string_length,
        1000
    );
}

#[test]
fn file_args_when_no_default_string_length_then_profile_selection_kept() {
    #[derive(Parser)]
    struct TestCli {
        #[command(flatten)]
        file_args: FileArgs,
    }
    let cli = TestCli::try_parse_from(["ironplcc", "--profile", "twincat"]).unwrap();
    assert_eq!(
        cli.file_args
            .compiler_options()
            .policy_default_string_length,
        80
    );
}

#[test]
fn file_args_when_default_string_length_out_of_range_then_rejected() {
    #[derive(Parser)]
    struct TestCli {
        #[command(flatten)]
        file_args: FileArgs,
    }
    let result = TestCli::try_parse_from(["ironplcc", "--policy-default-string-length", "65536"]);
    assert!(result.is_err());
}

/// Guards the hand-maintained VS Code `ironplc.dialect` settings schema
/// against drifting out of sync with `Dialect::ALL`. JSON cannot read the
/// Rust enum, so this test parses `integrations/vscode/package.json` and
/// compares its dialect picker back to the source of truth: the `enum`
/// array must match the `cli_name()` list in order, the three parallel
/// label/description arrays must stay index-aligned (same length), and
/// every dialect must be mentioned in the `markdownDescription`. Adding a
/// `Dialect` variant without updating the extension fails here.
/// Checks that the VS Code setting `key` lists exactly `names`, in order,
/// after the empty entry when `has_empty` is set, with index-aligned label
/// and description arrays.
fn assert_vscode_setting_lists(key: &str, has_empty: bool, names: &[&str]) {
    let package_json_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../integrations/vscode/package.json"
    );
    let text = std::fs::read_to_string(package_json_path).unwrap_or_else(|e| {
        panic!("failed to read {package_json_path}: {e}");
    });
    let package: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| {
        panic!("failed to parse {package_json_path} as JSON: {e}");
    });

    let setting = &package["contributes"]["configuration"]["properties"][key];
    assert!(
        setting.is_object(),
        "{key} setting not found in {package_json_path}"
    );

    let mut expected: Vec<&str> = Vec::new();
    if has_empty {
        expected.push("");
    }
    expected.extend_from_slice(names);

    let enum_values: Vec<&str> = setting["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(enum_values, expected, "{key}.enum in package.json is wrong");

    // The parallel label/description arrays must stay index-aligned with
    // `enum`, so a new entry cannot leave one array short.
    for array in ["enumItemLabels", "enumDescriptions"] {
        let len = setting[array]
            .as_array()
            .unwrap_or_else(|| panic!("{key}.{array} must be an array"))
            .len();
        assert_eq!(
            len,
            expected.len(),
            "{key}.{array} has {len} entries but the enum has {}",
            expected.len()
        );
    }
}

#[test]
fn vscode_dialect_setting_when_compared_then_matches_dialect_all() {
    let names: Vec<&str> = Dialect::ALL.iter().map(|d| d.cli_name()).collect();
    assert_vscode_setting_lists("ironplc.dialect", true, &names);

    // The prose description must mention every dialect by cli_name.
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../integrations/vscode/package.json"
    ))
    .unwrap();
    let package: serde_json::Value = serde_json::from_str(&text).unwrap();
    let markdown = package["contributes"]["configuration"]["properties"]["ironplc.dialect"]
        ["markdownDescription"]
        .as_str()
        .unwrap();
    for name in &names {
        assert!(
            markdown.contains(name),
            "ironplc.dialect.markdownDescription does not mention `{name}`"
        );
    }
}

#[test]
fn vscode_profile_setting_when_compared_then_matches_profile_all() {
    let names: Vec<&str> = Profile::ALL.iter().map(|p| p.cli_name()).collect();
    assert_vscode_setting_lists("ironplc.profile", false, &names);
}

#[test]
fn vscode_base_set_setting_when_compared_then_matches_base_set_all() {
    let names: Vec<&str> = BaseSetName::ALL.iter().map(|b| b.as_str()).collect();
    assert_vscode_setting_lists("ironplc.baseSet", true, &names);
}

/// Parses `args` as the shared file arguments and builds their options.
fn options_from(args: &[&str]) -> Result<CompilerOptions, clap::Error> {
    #[derive(Parser)]
    struct TestCli {
        #[command(flatten)]
        file_args: FileArgs,
    }
    let mut argv = vec!["ironplcc"];
    argv.extend_from_slice(args);
    TestCli::try_parse_from(argv).map(|cli| cli.file_args.compiler_options())
}

#[test]
fn clap_profile_value_variants_when_compared_then_matches_profile_all() {
    let clap_variants: Vec<Profile> = ClapProfile::value_variants().iter().map(|c| c.0).collect();
    assert_eq!(clap_variants.as_slice(), Profile::ALL);
}

#[test]
fn file_args_when_no_selection_then_default_profile() {
    let options = options_from(&[]).unwrap();

    assert_eq!(options.base_set, BaseSetName::Iec61131_3Ed2);
    assert!(!options.allow_pointer_to);
}

#[test]
fn file_args_when_profile_then_selects_its_dialect_policies_and_base_set() {
    let options = options_from(&["--profile", "twincat"]).unwrap();

    assert_eq!(options.base_set, BaseSetName::TwinCat);
    assert!(options.allow_pointer_to);
    assert_eq!(options.policy_f_trig_first_call, FTrigFirstCall::NoEdge);
}

#[test]
fn file_args_when_profile_and_dialect_then_dialect_replaces_only_flags() {
    let options = options_from(&["--profile", "twincat", "--dialect", "iec61131-3-ed3"]).unwrap();

    assert!(!options.allow_pointer_to);
    assert_eq!(options.base_set, BaseSetName::TwinCat);
    assert_eq!(options.policy_f_trig_first_call, FTrigFirstCall::NoEdge);
}

#[test]
fn file_args_when_dialect_without_profile_then_default_policies_and_base_set() {
    let options = options_from(&["--dialect", "twincat"]).unwrap();

    assert!(options.allow_pointer_to);
    assert_eq!(options.base_set, BaseSetName::Iec61131_3Ed2);
    assert_eq!(options.policy_f_trig_first_call, FTrigFirstCall::Edge);
}

#[test]
fn file_args_when_base_set_then_replaces_profile_selection() {
    let options = options_from(&["--profile", "twincat", "--base-set", "codesys"]).unwrap();

    assert_eq!(options.base_set, BaseSetName::Codesys);
    assert!(options.allow_pointer_to);
}

// REQ-BSD-base-sets-004
#[test]
fn file_args_when_unknown_base_set_then_rejected_with_names() {
    let error = options_from(&["--base-set", "Tc2_Standard"]).unwrap_err();

    let message = error.to_string();
    assert!(
        message.contains("iec61131-3-ed2, iec61131-3-ed3, rusty, codesys, twincat, oip"),
        "{message}"
    );
}

// REQ-BSD-base-sets-004
#[test]
fn file_args_when_base_set_differs_in_case_then_rejected() {
    assert!(options_from(&["--base-set", "TwinCAT"]).is_err());
}

#[test]
fn file_args_when_unknown_profile_then_rejected() {
    assert!(options_from(&["--profile", "beckhoff"]).is_err());
}

#[test]
fn args_when_profiles_command_then_parses_profiles_action() {
    let args = Args::try_parse_from(["ironplcc", "profiles"]).unwrap();
    assert!(matches!(args.action, Action::Profiles));
}
