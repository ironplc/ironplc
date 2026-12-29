//! Unit tests for `options`.

use super::*;
use rstest::rstest;
use spec_test_macro::spec_test;

/// Collect the dialect-flag `option_key`s that `from_dialect(dialect)`
/// turns on, sorted for order-independent comparison.
fn enabled_flags(dialect: Dialect) -> Vec<&'static str> {
    let options = CompilerOptions::from_dialect(dialect);
    let mut enabled: Vec<&'static str> = CompilerOptions::FEATURE_DESCRIPTORS
        .iter()
        .filter(|f| options.get_flag_by_key(f.option_key) == Some(true))
        .map(|f| f.option_key)
        .collect();
    enabled.sort_unstable();
    enabled
}

/// Assert that a dialect enables *exactly* the given set of dialect flags --
/// no more, no less. This is the guard against a newly added option
/// silently leaking into a dialect it should not belong to: adding an
/// option to a dialect's macro tags forces a matching update here, and an
/// accidental extra tag makes that dialect's expected set mismatch.
fn assert_enabled_flags(dialect: Dialect, expected: &[&str]) {
    let mut expected_sorted = expected.to_vec();
    expected_sorted.sort_unstable();
    assert_eq!(
        enabled_flags(dialect),
        expected_sorted,
        "dialect {dialect} does not enable exactly the expected dialect flags"
    );
}

/// IEC 61131-3 Ed. 2 (the default) enables no flag at all.
#[test]
fn ed2_dialect_enables_no_flags() {
    assert_enabled_flags(Dialect::Iec61131_3Ed2, &[]);
}

/// The default options are the default dialect's preset, so code that builds
/// options without naming a dialect gets strict Edition 2.
#[test]
fn default_when_called_then_ed2_preset() {
    let defaults = CompilerOptions::default();
    let ed2 = CompilerOptions::from_dialect(Dialect::Iec61131_3Ed2);
    for fd in CompilerOptions::FEATURE_DESCRIPTORS {
        assert_eq!(
            defaults.get_flag_by_key(fd.option_key),
            ed2.get_flag_by_key(fd.option_key),
            "{}",
            fd.option_key
        );
    }
}

/// IEC 61131-3 Ed. 3 is a preset assembled from the descriptors tagged with
/// `Iec61131_3Ed3`: the long-time-type keywords, the `REF_TO`/`REF`/`NULL`
/// reference keywords, partial-access syntax, explicit enumeration member
/// values, the `CONTINUE` statement, variable-length arrays, the `us` and
/// `ns` duration units, and the object-oriented syntax
/// (`allow_fb_inheritance`) that is the headline addition of the 2013
/// edition.
#[test]
fn ed3_dialect_enables_edition3_descriptors() {
    assert_enabled_flags(
        Dialect::Iec61131_3Ed3,
        &[
            "allow_long_time_types",
            "allow_ref_to",
            "allow_partial_access_syntax",
            "allow_fb_inheritance",
            "allow_property",
            "allow_this_pointer",
            "allow_enum_explicit_values",
            "allow_continue",
            "allow_variable_length_arrays",
            "allow_sub_millisecond_units",
        ],
    );
}

/// The RuSTy dialect stays on the Edition-2 keyword base and enables every
/// extension. Listed explicitly (not derived) so a new option that
/// is meant to be Rusty-only, or accidentally left off Rusty, is caught.
#[test]
fn rusty_dialect_enables_exactly_these_flags() {
    assert_enabled_flags(
        Dialect::Rusty,
        &[
            "allow_c_style_comments",
            "allow_missing_semicolon",
            "allow_top_level_var_global",
            "allow_constant_type_params",
            "allow_empty_var_blocks",
            "allow_time_as_function_name",
            "allow_ref_to",
            "allow_ref_arithmetic",
            "allow_ref_stack_variables",
            "allow_ref_type_punning",
            "allow_sizeof",
            "allow_system_uptime_global",
            "allow_system_time_of_day_global",
            "allow_cross_family_widening",
            "allow_cross_family_conversion",
            "allow_untyped_int_to_bit_string",
            "allow_bit_string_arithmetic",
            "allow_integer_bit_shift",
            "allow_partial_access_syntax",
            "allow_pragmas",
            "allow_short_circuit_operators",
            "allow_mixed_located_var_declarations",
            "allow_structure_member_address",
            "allow_constant_initializer_expressions",
            "allow_radix_case_labels",
            "allow_typed_case_labels",
            "allow_paren_string_length",
            "allow_string_length_expression",
            "allow_struct_initializer_expressions",
            "allow_fb_inheritance",
            "allow_property",
            "allow_this_pointer",
            "allow_enum_explicit_values",
            "allow_enum_base_type",
            "allow_continue",
            "allow_keywords_as_names",
            "allow_radix_subrange_bounds",
            "allow_typed_subrange_default",
            "allow_var_temp_fb_instances",
            "allow_program_methods",
        ],
    );
}

/// The Open Industry Project (OIP) dialect is Edition 3 plus the forms OIP's
/// documentation says it reads. Each flag beyond Edition 3's names a form that
/// documentation describes; the ones left off are not documented, or are
/// refused by name.
#[test]
fn oip_dialect_enables_exactly_these_flags() {
    assert_enabled_flags(
        Dialect::Oip,
        &[
            "allow_missing_semicolon",
            "allow_top_level_var_global",
            "allow_constant_type_params",
            "allow_long_time_types",
            "allow_ref_to",
            "allow_persistent_var",
            "allow_ref_stack_variables",
            "allow_partial_access_syntax",
            "allow_pragmas",
            "allow_mixed_located_var_declarations",
            "allow_structure_member_address",
            "allow_constant_initializer_expressions",
            "allow_typed_case_labels",
            "allow_paren_string_length",
            "allow_string_length_expression",
            "allow_fb_inheritance",
            "allow_enum_explicit_values",
            "allow_continue",
            "allow_enum_base_type",
            "allow_keywords_as_names",
            "allow_at_as_name",
            "allow_typed_subrange_default",
            "allow_omitted_call_argument",
            "allow_dotted_enum_value",
            "allow_qualified_names",
            "allow_in_out_constant",
            "allow_input_constant",
            "allow_array_element_fb_call",
            "allow_variable_length_arrays",
            "allow_sub_millisecond_units",
        ],
    );
}

/// OIP refuses these forms by name (`docs/st-conformance.md`, "Vendor
/// extensions"), so its dialect must never enable them.
#[test]
fn oip_dialect_when_form_is_refused_by_oip_then_flag_off() {
    let options = CompilerOptions::from_dialect(Dialect::Oip);
    for flag in [
        "allow_pointer_to",
        "allow_reference_to",
        "allow_var_inst",
        "allow_short_circuit_operators",
        "allow_property",
        "allow_this_pointer",
        "allow_bit_string_arithmetic",
        "allow_integer_bit_shift",
    ] {
        assert_eq!(options.get_flag_by_key(flag), Some(false), "{flag}");
    }
}

/// The CODESYS dialect is close to RuSTy, with two differences: it does
/// *not* bind the `__SYSTEM_UP_TIME` globals (`allow_system_uptime_global`),
/// which are an IronPLC/RuSTy runtime convention rather than a CODESYS
/// feature, and it *does* enable `allow_long_time_types` (CODESYS supports
/// the LTIME/LDATE/LTOD/LDT keywords, whereas RuSTy keeps them as
/// identifiers for OSCAT). Listed explicitly so each divergence is asserted
/// rather than assumed.
#[test]
fn codesys_dialect_enables_exactly_these_flags() {
    assert_enabled_flags(
        Dialect::Codesys,
        &[
            "allow_c_style_comments",
            "allow_missing_semicolon",
            "allow_top_level_var_global",
            "allow_constant_type_params",
            "allow_empty_var_blocks",
            "allow_time_as_function_name",
            "allow_long_time_types",
            "allow_ref_to",
            "allow_reference_to",
            "allow_pointer_to",
            "allow_adr",
            "allow_persistent_var",
            "allow_var_inst",
            "allow_var_stat",
            "allow_ref_arithmetic",
            "allow_ref_stack_variables",
            "allow_ref_type_punning",
            "allow_sizeof",
            "allow_cross_family_widening",
            "allow_cross_family_conversion",
            "allow_untyped_int_to_bit_string",
            "allow_bit_string_arithmetic",
            "allow_integer_bit_shift",
            "allow_partial_access_syntax",
            "allow_pragmas",
            "allow_short_circuit_operators",
            "allow_mixed_located_var_declarations",
            "allow_constant_initializer_expressions",
            "allow_radix_case_labels",
            "allow_typed_case_labels",
            "allow_bit_string_case_selector",
            "allow_paren_string_length",
            "allow_struct_initializer_expressions",
            "allow_fb_inheritance",
            "allow_property",
            "allow_this_pointer",
            "allow_enum_explicit_values",
            "allow_enum_base_type",
            "allow_continue",
            "allow_keywords_as_names",
            "allow_radix_subrange_bounds",
            "allow_typed_subrange_default",
            "allow_conditional_return",
            "allow_omitted_call_argument",
            "allow_trailing_call_comma",
            "allow_positional_prefix_call",
            "allow_dotted_enum_value",
            "allow_qualified_names",
            "allow_var_temp_fb_instances",
            "allow_program_methods",
            "allow_unary_plus",
            "allow_function_call_statement",
            "allow_union",
            "allow_function_without_return_type",
            "allow_array_subrange_element",
            "allow_subrange_return_type",
            "allow_in_out_constant",
            "allow_input_constant",
            "allow_bit_type",
            "allow_variable_length_arrays",
            "allow_time_of_day_without_seconds",
            "allow_sub_millisecond_units",
        ],
    );
}

/// The TwinCAT dialect is close to CODESYS (TwinCAT 3 runs on the CODESYS
/// V3 runtime) but does *not* enable the `REF_TO` reference extensions.
/// TwinCAT spells references `REFERENCE TO` (not the CODESYS `REF_TO` /
/// `REF()` / `NULL`), so it enables `allow_reference_to` and
/// `allow_pointer_to` instead, and none of `allow_ref_to`,
/// `allow_ref_arithmetic`, `allow_ref_stack_variables`, or
/// `allow_ref_type_punning` are enabled -- enabling those would accept
/// `REF_TO` code that TwinCAT itself rejects. It does enable
/// `allow_long_time_types`, since TwinCAT supports the
/// LTIME/LDATE/LTOD/LDT keywords. Listed explicitly so an accidental
/// divergence from the intended set is caught.
#[test]
fn twincat_dialect_enables_exactly_these_flags() {
    assert_enabled_flags(
        Dialect::TwinCat,
        &[
            "allow_c_style_comments",
            "allow_missing_semicolon",
            "allow_top_level_var_global",
            "allow_constant_type_params",
            "allow_empty_var_blocks",
            "allow_time_as_function_name",
            "allow_long_time_types",
            "allow_reference_to",
            "allow_pointer_to",
            "allow_adr",
            "allow_persistent_var",
            "allow_var_inst",
            "allow_var_stat",
            "allow_sizeof",
            "allow_cross_family_widening",
            "allow_cross_family_conversion",
            "allow_untyped_int_to_bit_string",
            "allow_bit_string_arithmetic",
            "allow_integer_bit_shift",
            "allow_partial_access_syntax",
            "allow_pragmas",
            "allow_short_circuit_operators",
            "allow_mixed_located_var_declarations",
            "allow_structure_member_address",
            "allow_constant_initializer_expressions",
            "allow_radix_case_labels",
            "allow_typed_case_labels",
            "allow_bit_string_case_selector",
            "allow_paren_string_length",
            "allow_struct_initializer_expressions",
            "allow_fb_inheritance",
            "allow_property",
            "allow_this_pointer",
            "allow_enum_explicit_values",
            "allow_enum_base_type",
            "allow_continue",
            "allow_keywords_as_names",
            "allow_radix_subrange_bounds",
            "allow_typed_subrange_default",
            "allow_conditional_return",
            "allow_pou_header_semicolon",
            "allow_omitted_call_argument",
            "allow_trailing_call_comma",
            "allow_positional_prefix_call",
            "allow_positional_after_named_call",
            "allow_dotted_enum_value",
            "allow_qualified_names",
            "allow_var_temp_fb_instances",
            "allow_program_methods",
            "allow_unary_plus",
            "allow_function_call_statement",
            "allow_union",
            "allow_function_without_return_type",
            "allow_array_subrange_element",
            "allow_subrange_return_type",
            "allow_in_out_constant",
            "allow_input_constant",
            "allow_bit_type",
            "allow_array_element_fb_call",
            "allow_array_element_for_control",
            "allow_function_fb_instances",
            "allow_variable_length_arrays",
            "allow_time_of_day_without_seconds",
            "allow_sub_millisecond_units",
        ],
    );
}

/// REQ-PAB-parser-051: The `rusty` dialect preset enables partial-access syntax.
#[spec_test(REQ_PAB_parser_051)]
fn options_spec_req_pab_051_rusty_dialect_enables_partial_access_syntax() {
    let options = CompilerOptions::from_dialect(Dialect::Rusty);
    assert!(options.allow_partial_access_syntax);
}

/// REQ-PAB-parser-052: The `iec61131-3-ed3` dialect preset enables partial-access syntax.
#[spec_test(REQ_PAB_parser_052)]
fn options_spec_req_pab_052_ed3_dialect_enables_partial_access_syntax() {
    let options = CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3);
    assert!(options.allow_partial_access_syntax);
}

/// REQ-PAB-parser-141: The `codesys` and `twincat` dialect presets enable
/// partial-access syntax.
#[spec_test(REQ_PAB_parser_141)]
#[rstest]
#[case::codesys(Dialect::Codesys)]
#[case::twincat(Dialect::TwinCat)]
fn options_spec_req_pab_141_vendor_dialects_enable_partial_access_syntax(#[case] dialect: Dialect) {
    let options = CompilerOptions::from_dialect(dialect);
    assert!(options.allow_partial_access_syntax);
}

/// Assert that a profile selects exactly the given policy alternatives,
/// keyed by `option_key`. Like `assert_enabled_flags`, this is the guard
/// against a preset silently changing: every policy is listed for every
/// profile, so a new policy forces a matching update here.
fn assert_selected_policies(profile: Profile, expected: &[(&str, &str)]) {
    let options = CompilerOptions::from_profile(profile);
    let mut selected: Vec<(&str, &str)> = CompilerOptions::POLICY_DESCRIPTORS
        .iter()
        .map(|p| {
            (
                p.option_key,
                options.get_policy_by_key(p.option_key).unwrap(),
            )
        })
        .collect();
    selected.sort_unstable();
    let mut expected_sorted = expected.to_vec();
    expected_sorted.sort_unstable();
    assert_eq!(
        selected, expected_sorted,
        "profile {profile} does not select exactly the expected policy alternatives"
    );
}

/// The strict profiles select every policy's default: reject anything
/// that is not a whole literal, trap on failure and on a bad BCD conversion,
/// and the first-call falling edge of table 45 (ADR-0049 rule 4).
#[rstest]
#[case::ed2(Profile::Iec61131_3Ed2)]
#[case::ed3(Profile::Iec61131_3Ed3)]
fn strict_profiles_select_default_policies(#[case] profile: Profile) {
    assert_selected_policies(
        profile,
        &[
            ("policy_string_to_num_non_numeric", "reject"),
            ("policy_string_to_num_failure", "trap"),
            ("policy_f_trig_first_call", "edge"),
            ("policy_bcd_invalid_digit", "trap"),
            ("policy_bcd_overflow", "trap"),
            ("policy_en_eno", "execution-control"),
            ("policy_shr_negative", "trap"),
            ("policy_library_global_conflict", "ambiguous"),
            ("policy_ltime_storage", "signed-ns"),
            ("policy_time_storage", "signed-ms"),
        ],
    );
}

/// RuSTy rejects a string with trailing characters, but its documented
/// "never fault" contract makes the failure result 0 rather than a trap. Its
/// F_TRIG starts as though CLK had been FALSE. It selects no BCD alternative,
/// so a bad BCD conversion traps. A function block's
/// own EN and ENO are variables like any other (observed).
#[test]
fn rusty_profile_selects_reject_and_zero() {
    assert_selected_policies(
        Profile::Rusty,
        &[
            ("policy_string_to_num_non_numeric", "reject"),
            ("policy_string_to_num_failure", "zero"),
            ("policy_f_trig_first_call", "no-edge"),
            ("policy_bcd_invalid_digit", "trap"),
            ("policy_bcd_overflow", "trap"),
            ("policy_en_eno", "ordinary"),
            ("policy_shr_negative", "sign-fill"),
            ("policy_library_global_conflict", "ambiguous"),
            ("policy_ltime_storage", "unsigned-ns"),
            ("policy_time_storage", "unsigned-ms"),
        ],
    );
}

/// OIP documents each selection that differs from the default: a leading
/// numeric prefix converts and nonsense is 0, `F_TRIG` does not pulse at
/// startup, its unsigned BCD decoders give 0 for a digit above nine, and its
/// encoders keep the digits that fit. It documents a signed `LTIME`. The rest
/// keep the default: OIP refuses to shift an integer, has no libraries, and
/// does not document `EN` and `ENO` or the sign of a `TIME`.
#[test]
fn oip_profile_selects_documented_behavior() {
    assert_selected_policies(
        Profile::Oip,
        &[
            ("policy_string_to_num_non_numeric", "ignore-trailing"),
            ("policy_string_to_num_failure", "zero"),
            ("policy_f_trig_first_call", "no-edge"),
            ("policy_bcd_invalid_digit", "zero"),
            ("policy_bcd_overflow", "low-digits"),
            ("policy_en_eno", "execution-control"),
            ("policy_shr_negative", "trap"),
            ("policy_library_global_conflict", "ambiguous"),
            ("policy_ltime_storage", "signed-ns"),
            ("policy_time_storage", "signed-ms"),
        ],
    );
}

/// CODESYS and TwinCAT (observed) stop parsing at the first invalid
/// character and document 0 as the result for a string that is not valid
/// in the target type. Their F_TRIG follows Edition 1: no edge on the
/// first call. A bad BCD conversion traps. A TwinCAT
/// function block's own EN and ENO are variables like any other (observed);
/// no CODESYS behaviour is known, so CODESYS keeps the standard's. Both
/// document that a project's global variables come before a library's.
#[rstest]
#[case::codesys(Profile::Codesys, "execution-control")]
#[case::twincat(Profile::TwinCat, "ordinary")]
fn codesys_family_profiles_select_ignore_trailing_and_zero(
    #[case] profile: Profile,
    #[case] en_eno: &str,
) {
    assert_selected_policies(
        profile,
        &[
            ("policy_string_to_num_non_numeric", "ignore-trailing"),
            ("policy_string_to_num_failure", "zero"),
            ("policy_f_trig_first_call", "no-edge"),
            ("policy_bcd_invalid_digit", "trap"),
            ("policy_bcd_overflow", "trap"),
            ("policy_en_eno", en_eno),
            ("policy_shr_negative", "sign-fill"),
            ("policy_library_global_conflict", "project-first"),
            ("policy_ltime_storage", "unsigned-ns"),
            ("policy_time_storage", "unsigned-ms"),
        ],
    );
}

#[test]
fn set_policy_by_key_when_known_key_and_alternative_then_selected() {
    let mut options = CompilerOptions::default();
    assert_eq!(
        options.set_policy_by_key("policy_string_to_num_failure", "zero"),
        Ok(())
    );
    assert_eq!(
        options.policy_string_to_num_failure,
        StringToNumFailure::Zero
    );
    assert_eq!(
        options.get_policy_by_key("policy_string_to_num_failure"),
        Some("zero")
    );
}

#[test]
fn set_policy_by_key_when_unknown_alternative_then_error_and_unchanged() {
    let mut options = CompilerOptions::default();
    assert_eq!(
        options.set_policy_by_key("policy_string_to_num_non_numeric", "wrap"),
        Err(SetPolicyError::UnknownAlternative)
    );
    assert_eq!(
        options.policy_string_to_num_non_numeric,
        StringToNumNonNumeric::Reject
    );
}

#[test]
fn set_policy_by_key_when_unknown_key_then_error() {
    let mut options = CompilerOptions::default();
    assert_eq!(
        options.set_policy_by_key("allow_c_style_comments", "reject"),
        Err(SetPolicyError::UnknownKey)
    );
    assert_eq!(options.get_policy_by_key("allow_c_style_comments"), None);
}

#[test]
fn set_policy_by_key_when_each_descriptor_alternative_then_round_trips() {
    let mut options = CompilerOptions::default();
    for p in CompilerOptions::POLICY_DESCRIPTORS {
        for alt in p.alternatives {
            assert_eq!(options.set_policy_by_key(p.option_key, alt), Ok(()));
            assert_eq!(options.get_policy_by_key(p.option_key), Some(*alt));
        }
    }
}

#[test]
fn policy_descriptors_when_called_then_default_is_first_alternative_and_keys_start_with_policy() {
    assert!(!CompilerOptions::POLICY_DESCRIPTORS.is_empty());
    let defaults = CompilerOptions::default();
    for p in CompilerOptions::POLICY_DESCRIPTORS {
        assert!(
            p.option_key.starts_with("policy_"),
            "option_key {} does not start with policy_",
            p.option_key
        );
        assert!(p.cli_flag.starts_with("--policy-"));
        assert_eq!(p.default, p.alternatives[0]);
        assert_eq!(defaults.get_policy_by_key(p.option_key), Some(p.default));
        assert!(!p.description.is_empty());
    }
}

#[test]
fn describe_dialects_when_called_then_lists_no_policy() {
    let output = describe_dialects();
    assert!(!output.contains("--policy-"), "{output}");
}

#[test]
fn describe_profiles_when_called_then_lists_policy_selections() {
    let output = describe_profiles();
    let codesys = output
        .split("\n  codesys ")
        .nth(1)
        .and_then(|rest| rest.split("\n  twincat ").next())
        .expect("codesys profile entry");
    assert!(
        codesys.contains("--policy-string-to-num-non-numeric")
            && codesys.contains("ignore-trailing"),
        "{output}"
    );
}

#[test]
fn from_dialect_when_default_then_ed2() {
    let options = CompilerOptions::from_dialect(Dialect::default());

    assert!(!options.allow_long_time_types);
    assert!(!options.allow_ref_to);
}

#[test]
fn feature_descriptors_when_called_then_non_empty_and_stably_ordered() {
    assert!(!CompilerOptions::FEATURE_DESCRIPTORS.is_empty());
    assert_eq!(
        CompilerOptions::FEATURE_DESCRIPTORS[0].cli_flag,
        "--allow-c-style-comments"
    );
}

#[test]
fn describe_dialects_when_called_then_contains_all_dialects() {
    let output = describe_dialects();
    assert!(output.contains("iec61131-3-ed2"));
    assert!(output.contains("iec61131-3-ed3"));
    assert!(output.contains("rusty"));
    assert!(output.contains("codesys"));
    assert!(output.contains("twincat"));
}

#[test]
fn describe_dialects_when_called_then_contains_feature_flags() {
    let output = describe_dialects();
    assert!(output.contains("--allow-c-style-comments"));
    assert!(output.contains("--allow-ref-to"));
}

#[test]
fn dialect_display_when_ed2_then_cli_name() {
    assert_eq!(format!("{}", Dialect::Iec61131_3Ed2), "iec61131-3-ed2");
}

#[test]
fn dialect_display_when_rusty_then_cli_name() {
    assert_eq!(format!("{}", Dialect::Rusty), "rusty");
}

#[test]
fn dialect_display_when_codesys_then_cli_name() {
    assert_eq!(format!("{}", Dialect::Codesys), "codesys");
}

#[test]
fn dialect_display_when_twincat_then_cli_name() {
    assert_eq!(format!("{}", Dialect::TwinCat), "twincat");
}

#[test]
fn dialect_from_str_when_known_name_then_returns_variant() {
    assert_eq!("iec61131-3-ed2".parse(), Ok(Dialect::Iec61131_3Ed2));
    assert_eq!("iec61131-3-ed3".parse(), Ok(Dialect::Iec61131_3Ed3));
    assert_eq!("rusty".parse(), Ok(Dialect::Rusty));
    assert_eq!("codesys".parse(), Ok(Dialect::Codesys));
    assert_eq!("twincat".parse(), Ok(Dialect::TwinCat));
}

#[test]
fn dialect_from_str_when_unknown_name_then_returns_err() {
    let result: Result<Dialect, _> = "nonsense".parse();
    assert!(result.is_err());
}

#[test]
fn dialect_from_str_when_round_trip_then_equal() {
    for dialect in Dialect::ALL {
        assert_eq!(dialect.to_string().parse::<Dialect>(), Ok(*dialect));
    }
}

#[test]
fn feature_descriptors_when_called_then_option_key_matches_field_name() {
    let fd = &CompilerOptions::FEATURE_DESCRIPTORS[0];
    assert_eq!(fd.option_key, "allow_c_style_comments");
}

#[test]
fn feature_descriptors_when_called_then_all_option_keys_start_with_allow() {
    for fd in CompilerOptions::FEATURE_DESCRIPTORS {
        assert!(
            fd.option_key.starts_with("allow_"),
            "option_key {} does not start with allow_",
            fd.option_key
        );
    }
}

#[test]
fn dialect_display_name_when_ed2_then_human_readable() {
    assert_eq!(Dialect::Iec61131_3Ed2.display_name(), "IEC 61131-3 Ed. 2");
}

#[test]
fn dialect_description_when_ed2_then_contains_edition_2() {
    assert!(Dialect::Iec61131_3Ed2.description().contains("Edition 2"));
}

/// Whether the base set `profile` selects is of Edition 3, which has `ATAN2`
/// and the `_INT` names of the `INT` counters.
fn selects_edition_3_base_set(profile: Profile) -> bool {
    use ironplc_base_sets::{BaseSet, Edition};
    let options = CompilerOptions::from_profile(profile);
    BaseSet::bundled(options.base_set).unwrap().edition() == Edition::Ed3
}

#[spec_test(REQ_CW_parser_001)]
#[rstest]
#[case::ed2(Profile::Iec61131_3Ed2, false)]
#[case::ed3(Profile::Iec61131_3Ed3, true)]
#[case::rusty(Profile::Rusty, true)]
#[case::codesys(Profile::Codesys, false)]
#[case::twincat(Profile::TwinCat, false)]
fn from_profile_when_profile_then_int_counter_names_only_in_ed3_and_rusty(
    #[case] profile: Profile,
    #[case] expected: bool,
) {
    assert_eq!(expected, selects_edition_3_base_set(profile));
}

#[spec_test(REQ_AT_parser_001)]
#[rstest]
#[case::ed2(Profile::Iec61131_3Ed2, false)]
#[case::ed3(Profile::Iec61131_3Ed3, true)]
#[case::rusty(Profile::Rusty, true)]
#[case::codesys(Profile::Codesys, false)]
#[case::twincat(Profile::TwinCat, false)]
fn from_profile_when_profile_then_atan2_only_in_ed3_and_rusty(
    #[case] profile: Profile,
    #[case] expected: bool,
) {
    assert_eq!(expected, selects_edition_3_base_set(profile));
}

#[spec_test(REQ_BIT_parser_001)]
#[rstest]
#[case::ed2(Dialect::Iec61131_3Ed2, false)]
#[case::ed3(Dialect::Iec61131_3Ed3, false)]
#[case::rusty(Dialect::Rusty, false)]
#[case::codesys(Dialect::Codesys, true)]
#[case::twincat(Dialect::TwinCat, true)]
fn from_dialect_when_dialect_then_bit_type_only_in_codesys_and_twincat(
    #[case] dialect: Dialect,
    #[case] expected: bool,
) {
    assert_eq!(
        expected,
        CompilerOptions::from_dialect(dialect).allow_bit_type
    );
}

/// A dialect selects flags only: the behavior policies and the base set are
/// the profile's (ADR-0075).
#[test]
fn from_dialect_when_dialect_then_default_policies_and_base_set() {
    let defaults = CompilerOptions::default();
    for dialect in Dialect::ALL {
        let options = CompilerOptions::from_dialect(*dialect);
        assert_eq!(options.base_set, BaseSetName::default(), "{dialect}");
        for policy in CompilerOptions::POLICY_DESCRIPTORS {
            assert_eq!(
                options.get_policy_by_key(policy.option_key),
                defaults.get_policy_by_key(policy.option_key),
                "{dialect} {}",
                policy.option_key
            );
        }
    }
}

#[test]
fn describe_dialects_when_called_then_does_not_list_profiles() {
    let output = describe_dialects();
    assert!(!output.contains("--profile"), "{output}");
}

#[test]
fn describe_profiles_when_called_then_lists_each_profile_with_its_selection() {
    let output = describe_profiles();
    let lines: Vec<&str> = output.lines().collect();
    for profile in Profile::ALL {
        let at = lines
            .iter()
            .position(|line| line.trim_start().starts_with(&format!("{profile} ")))
            .unwrap_or_else(|| panic!("no line for profile {profile}: {output}"));
        let options = CompilerOptions::from_profile(*profile);
        assert_eq!(
            lines[at + 1].split_whitespace().collect::<Vec<_>>(),
            ["dialect", profile.dialect().cli_name()]
        );
        assert_eq!(
            lines[at + 2].split_whitespace().collect::<Vec<_>>(),
            ["base", "set", options.base_set.as_str()]
        );
    }
}

#[test]
fn describe_profiles_when_called_then_lists_every_base_set() {
    let output = describe_profiles();
    let base_sets = output
        .split("Base sets (--base-set):")
        .nth(1)
        .expect("base sets section");
    for base_set in BaseSetName::ALL {
        assert!(
            base_set_line(base_sets, base_set.as_str()),
            "{base_set} missing: {output}"
        );
    }
}

fn base_set_line(section: &str, name: &str) -> bool {
    section
        .lines()
        .any(|line| line.split_whitespace().next() == Some(name))
}
