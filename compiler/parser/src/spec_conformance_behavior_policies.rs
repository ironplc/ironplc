//! Spec conformance tests for behavior policies (parser-owned requirements):
//! the option surface and the profiles.
//!
//! Each test is annotated with `#[spec_test(REQ_BP_parser_NNN)]`, which adds
//! `#[test]` and references a build-script-generated constant so the test
//! fails to compile if the requirement is removed from the spec. The
//! `all_spec_requirements_have_tests` meta-test in `spec_conformance` asserts
//! every parser-owned requirement has a test.
//!
//! See `specs/design/behavior-policies.md`.

use rstest::rstest;
use spec_test_macro::spec_test;

use crate::options::{
    BcdInvalidDigit, BcdOverflow, CompilerOptions, EnEno, FTrigFirstCall, LibraryGlobalConflict,
    LtimeStorage, Profile, SetPolicyError, ShrNegative, StringToNumFailure, StringToNumNonNumeric,
    TimeStorage,
};

fn selected(options: &CompilerOptions) -> (StringToNumNonNumeric, StringToNumFailure) {
    (
        options.policy_string_to_num_non_numeric,
        options.policy_string_to_num_failure,
    )
}

/// REQ-BP-parser-001: the default options and the strict profiles select
/// `reject` and `trap`.
#[spec_test(REQ_BP_parser_001)]
#[rstest]
#[case::default_options(CompilerOptions::default())]
#[case::ed2(CompilerOptions::from_profile(Profile::Iec61131_3Ed2))]
#[case::ed3(CompilerOptions::from_profile(Profile::Iec61131_3Ed3))]
fn parser_spec_req_bp_001_strict_selects_reject_and_trap(#[case] options: CompilerOptions) {
    assert_eq!(
        selected(&options),
        (StringToNumNonNumeric::Reject, StringToNumFailure::Trap)
    );
}

/// REQ-BP-parser-002: the vendor presets select the surveyed behaviors.
#[spec_test(REQ_BP_parser_002)]
#[rstest]
#[case::rusty(
    Profile::Rusty,
    StringToNumNonNumeric::Reject,
    StringToNumFailure::Zero
)]
#[case::codesys(
    Profile::Codesys,
    StringToNumNonNumeric::IgnoreTrailing,
    StringToNumFailure::Zero
)]
#[case::twincat(
    Profile::TwinCat,
    StringToNumNonNumeric::IgnoreTrailing,
    StringToNumFailure::Zero
)]
#[case::oip(
    Profile::Oip,
    StringToNumNonNumeric::IgnoreTrailing,
    StringToNumFailure::Zero
)]
fn parser_spec_req_bp_002_vendor_profiles_select_surveyed_behavior(
    #[case] profile: Profile,
    #[case] non_numeric: StringToNumNonNumeric,
    #[case] failure: StringToNumFailure,
) {
    assert_eq!(
        selected(&CompilerOptions::from_profile(profile)),
        (non_numeric, failure)
    );
}

/// REQ-BP-parser-003: `set_policy_by_key` selects by key and CLI name, and
/// rejects an unknown key or alternative without changing anything.
#[spec_test(REQ_BP_parser_003)]
fn parser_spec_req_bp_003_set_policy_by_key_selects_or_rejects() {
    let mut options = CompilerOptions::from_profile(Profile::Codesys);
    for pd in CompilerOptions::POLICY_DESCRIPTORS {
        for alt in pd.alternatives {
            assert_eq!(options.set_policy_by_key(pd.option_key, alt), Ok(()));
            assert_eq!(options.get_policy_by_key(pd.option_key), Some(*alt));
        }
    }
    let before = selected(&options);
    assert_eq!(
        options.set_policy_by_key("policy_string_to_num_failure", "wrap"),
        Err(SetPolicyError::UnknownAlternative)
    );
    assert_eq!(
        options.set_policy_by_key("policy_nonexistent", "trap"),
        Err(SetPolicyError::UnknownKey)
    );
    assert_eq!(selected(&options), before);
}

/// REQ-BP-parser-004: `POLICY_DESCRIPTORS` names every policy with its flag,
/// key, alternatives in encoding order, and default.
#[spec_test(REQ_BP_parser_004)]
fn parser_spec_req_bp_004_policy_descriptors_describe_every_policy() {
    let keys: Vec<&str> = CompilerOptions::POLICY_DESCRIPTORS
        .iter()
        .map(|pd| pd.option_key)
        .collect();
    assert_eq!(
        keys,
        vec![
            "policy_string_to_num_non_numeric",
            "policy_string_to_num_failure",
            "policy_f_trig_first_call",
            "policy_bcd_invalid_digit",
            "policy_bcd_overflow",
            "policy_en_eno",
            "policy_shr_negative",
            "policy_library_global_conflict",
            "policy_ltime_storage",
            "policy_time_storage"
        ]
    );
    let defaults = CompilerOptions::default();
    for pd in CompilerOptions::POLICY_DESCRIPTORS {
        assert!(pd.cli_flag.starts_with("--policy-"));
        assert_eq!(
            pd.cli_flag.trim_start_matches("--").replace('-', "_"),
            pd.option_key
        );
        assert_eq!(pd.default, pd.alternatives[0]);
        assert_eq!(defaults.get_policy_by_key(pd.option_key), Some(pd.default));
    }
    let non_numeric = &CompilerOptions::POLICY_DESCRIPTORS[0];
    assert_eq!(
        non_numeric.alternatives,
        &["reject", "ignore-trailing", "ignore-surrounding"]
    );
    let failure = &CompilerOptions::POLICY_DESCRIPTORS[1];
    assert_eq!(failure.alternatives, &["trap", "zero"]);
    let f_trig_first_call = &CompilerOptions::POLICY_DESCRIPTORS[2];
    assert_eq!(f_trig_first_call.alternatives, &["edge", "no-edge"]);
    let bcd_invalid_digit = &CompilerOptions::POLICY_DESCRIPTORS[3];
    assert_eq!(
        bcd_invalid_digit.alternatives,
        &["trap", "zero", "digit-value"]
    );
    let bcd_overflow = &CompilerOptions::POLICY_DESCRIPTORS[4];
    assert_eq!(bcd_overflow.alternatives, &["trap", "low-digits"]);
    let en_eno = &CompilerOptions::POLICY_DESCRIPTORS[5];
    assert_eq!(en_eno.alternatives, &["execution-control", "ordinary"]);
    let shr_negative = &CompilerOptions::POLICY_DESCRIPTORS[6];
    assert_eq!(shr_negative.alternatives, &["trap", "sign-fill"]);
}

/// REQ-BP-parser-005: the default options and the strict profiles select
/// `edge`, table 45's F_TRIG.
#[spec_test(REQ_BP_parser_005)]
#[rstest]
#[case::default_options(CompilerOptions::default())]
#[case::ed2(CompilerOptions::from_profile(Profile::Iec61131_3Ed2))]
#[case::ed3(CompilerOptions::from_profile(Profile::Iec61131_3Ed3))]
fn parser_spec_req_bp_005_strict_selects_f_trig_first_call_edge(#[case] options: CompilerOptions) {
    assert_eq!(options.policy_f_trig_first_call, FTrigFirstCall::Edge);
}

/// REQ-BP-parser-006: the vendor presets select `no-edge`.
#[spec_test(REQ_BP_parser_006)]
#[rstest]
#[case::rusty(Profile::Rusty)]
#[case::codesys(Profile::Codesys)]
#[case::twincat(Profile::TwinCat)]
#[case::oip(Profile::Oip)]
fn parser_spec_req_bp_006_vendor_profiles_select_f_trig_first_call_no_edge(
    #[case] profile: Profile,
) {
    assert_eq!(
        CompilerOptions::from_profile(profile).policy_f_trig_first_call,
        FTrigFirstCall::NoEdge
    );
}

/// REQ-BP-parser-007: every profile but `oip`, and the default options,
/// select `trap` for both BCD policies.
#[spec_test(REQ_BP_parser_007)]
#[rstest]
#[case::default_options(CompilerOptions::default())]
#[case::ed2(CompilerOptions::from_profile(Profile::Iec61131_3Ed2))]
#[case::ed3(CompilerOptions::from_profile(Profile::Iec61131_3Ed3))]
#[case::rusty(CompilerOptions::from_profile(Profile::Rusty))]
#[case::codesys(CompilerOptions::from_profile(Profile::Codesys))]
#[case::twincat(CompilerOptions::from_profile(Profile::TwinCat))]
fn parser_spec_req_bp_007_every_profile_but_oip_selects_bcd_trap(#[case] options: CompilerOptions) {
    assert_eq!(
        (
            options.policy_bcd_invalid_digit,
            options.policy_bcd_overflow
        ),
        (BcdInvalidDigit::Trap, BcdOverflow::Trap)
    );
}

/// REQ-BP-parser-007: the `oip` profile selects what OIP documents.
#[spec_test(REQ_BP_parser_007)]
fn parser_spec_req_bp_007_oip_selects_bcd_zero_and_low_digits() {
    let options = CompilerOptions::from_profile(Profile::Oip);
    assert_eq!(
        (
            options.policy_bcd_invalid_digit,
            options.policy_bcd_overflow
        ),
        (BcdInvalidDigit::Zero, BcdOverflow::LowDigits)
    );
}

/// REQ-BP-parser-008: the default options and the IEC profiles select a
/// default string length of 254; the vendor profiles select 80.
#[spec_test(REQ_BP_parser_008)]
#[rstest]
#[case::default_options(CompilerOptions::default(), 254)]
#[case::ed2(CompilerOptions::from_profile(Profile::Iec61131_3Ed2), 254)]
#[case::ed3(CompilerOptions::from_profile(Profile::Iec61131_3Ed3), 254)]
#[case::rusty(CompilerOptions::from_profile(Profile::Rusty), 80)]
#[case::codesys(CompilerOptions::from_profile(Profile::Codesys), 80)]
#[case::twincat(CompilerOptions::from_profile(Profile::TwinCat), 80)]
#[case::oip(CompilerOptions::from_profile(Profile::Oip), 80)]
fn parser_spec_req_bp_008_profile_selects_default_string_length(
    #[case] options: CompilerOptions,
    #[case] length: u16,
) {
    assert_eq!(options.policy_default_string_length, length);
}

/// REQ-BP-parser-009: the default string length's descriptor names its CLI
/// flag and the option key of the field that holds it.
#[spec_test(REQ_BP_parser_009)]
fn parser_spec_req_bp_009_default_string_length_descriptor_names_flag_and_key() {
    let descriptor = &CompilerOptions::DEFAULT_STRING_LENGTH_POLICY;

    assert_eq!(descriptor.cli_flag, "--policy-default-string-length");
    assert_eq!(descriptor.option_key, "policy_default_string_length");
    // The key is the field's name, which the Debug output spells.
    let debug = format!("{:?}", CompilerOptions::default());
    assert!(
        debug.contains("policy_default_string_length: 254"),
        "{debug}"
    );
}

/// REQ-BP-parser-010: the default options, the strict profiles and the
/// `codesys` profile select `execution-control`, the meaning IEC 61131-3
/// gives a function block's own `EN` and `ENO`.
#[spec_test(REQ_BP_parser_010)]
#[rstest]
#[case::default_options(CompilerOptions::default())]
#[case::ed2(CompilerOptions::from_profile(Profile::Iec61131_3Ed2))]
#[case::ed3(CompilerOptions::from_profile(Profile::Iec61131_3Ed3))]
#[case::codesys(CompilerOptions::from_profile(Profile::Codesys))]
fn parser_spec_req_bp_010_strict_and_codesys_select_en_eno_execution_control(
    #[case] options: CompilerOptions,
) {
    assert_eq!(options.policy_en_eno, EnEno::ExecutionControl);
}

/// REQ-BP-parser-011: the `rusty` and `twincat` profiles select `ordinary`.
#[spec_test(REQ_BP_parser_011)]
#[rstest]
#[case::rusty(Profile::Rusty)]
#[case::twincat(Profile::TwinCat)]
fn parser_spec_req_bp_011_rusty_and_twincat_select_en_eno_ordinary(#[case] profile: Profile) {
    assert_eq!(
        CompilerOptions::from_profile(profile).policy_en_eno,
        EnEno::Ordinary
    );
}

/// REQ-BP-parser-012: the default options and the strict profiles stop on a
/// right shift of a negative integer.
#[spec_test(REQ_BP_parser_012)]
#[rstest]
#[case::default_options(CompilerOptions::default())]
#[case::ed2(CompilerOptions::from_profile(Profile::Iec61131_3Ed2))]
#[case::ed3(CompilerOptions::from_profile(Profile::Iec61131_3Ed3))]
fn parser_spec_req_bp_012_strict_profiles_select_shr_negative_trap(
    #[case] options: CompilerOptions,
) {
    assert_eq!(options.policy_shr_negative, ShrNegative::Trap);
}

/// REQ-BP-parser-013: the vendor profiles fill with the sign bit.
#[spec_test(REQ_BP_parser_013)]
#[rstest]
fn parser_spec_req_bp_013_vendor_profiles_select_shr_negative_sign_fill(
    #[values(Profile::Rusty, Profile::Codesys, Profile::TwinCat)] profile: Profile,
) {
    assert_eq!(
        CompilerOptions::from_profile(profile).policy_shr_negative,
        ShrNegative::SignFill
    );
}

/// REQ-BP-parser-014: the default options, the strict profiles and the
/// `rusty` profile call a name that the project and a library both declare
/// ambiguous.
#[spec_test(REQ_BP_parser_014)]
#[rstest]
#[case::default_options(CompilerOptions::default())]
#[case::ed2(CompilerOptions::from_profile(Profile::Iec61131_3Ed2))]
#[case::ed3(CompilerOptions::from_profile(Profile::Iec61131_3Ed3))]
#[case::rusty(CompilerOptions::from_profile(Profile::Rusty))]
fn parser_spec_req_bp_014_strict_and_rusty_select_library_global_conflict_ambiguous(
    #[case] options: CompilerOptions,
) {
    assert_eq!(
        options.policy_library_global_conflict,
        LibraryGlobalConflict::Ambiguous
    );
}

/// REQ-BP-parser-015: the `codesys` and `twincat` profiles take the
/// project's declaration.
#[spec_test(REQ_BP_parser_015)]
#[rstest]
fn parser_spec_req_bp_015_codesys_family_selects_library_global_conflict_project_first(
    #[values(Profile::Codesys, Profile::TwinCat)] profile: Profile,
) {
    assert_eq!(
        CompilerOptions::from_profile(profile).policy_library_global_conflict,
        LibraryGlobalConflict::ProjectFirst
    );
}

/// REQ-BP-parser-016: the default options and the strict profiles count an
/// `LTIME` as signed nanoseconds.
#[spec_test(REQ_BP_parser_016)]
#[rstest]
#[case::default_options(CompilerOptions::default())]
#[case::ed2(CompilerOptions::from_profile(Profile::Iec61131_3Ed2))]
#[case::ed3(CompilerOptions::from_profile(Profile::Iec61131_3Ed3))]
fn parser_spec_req_bp_016_strict_profiles_select_ltime_signed_ns(#[case] options: CompilerOptions) {
    assert_eq!(
        options.policy_ltime_storage,
        LtimeStorage::SignedNanoseconds
    );
}

/// REQ-BP-parser-017: the vendor profiles count an `LTIME` as unsigned
/// nanoseconds.
#[spec_test(REQ_BP_parser_017)]
#[rstest]
fn parser_spec_req_bp_017_vendor_profiles_select_ltime_unsigned_ns(
    #[values(Profile::Rusty, Profile::Codesys, Profile::TwinCat)] profile: Profile,
) {
    assert_eq!(
        CompilerOptions::from_profile(profile).policy_ltime_storage,
        LtimeStorage::UnsignedNanoseconds
    );
}

/// REQ-BP-parser-018: the default options and the strict profiles count a
/// `TIME` as signed milliseconds.
#[spec_test(REQ_BP_parser_018)]
#[rstest]
#[case::default_options(CompilerOptions::default())]
#[case::ed2(CompilerOptions::from_profile(Profile::Iec61131_3Ed2))]
#[case::ed3(CompilerOptions::from_profile(Profile::Iec61131_3Ed3))]
fn parser_spec_req_bp_018_strict_profiles_select_time_signed_ms(#[case] options: CompilerOptions) {
    assert_eq!(options.policy_time_storage, TimeStorage::SignedMilliseconds);
}

/// REQ-BP-parser-019: the vendor profiles count a `TIME` as unsigned
/// milliseconds.
#[spec_test(REQ_BP_parser_019)]
#[rstest]
fn parser_spec_req_bp_019_vendor_profiles_select_time_unsigned_ms(
    #[values(Profile::Rusty, Profile::Codesys, Profile::TwinCat)] profile: Profile,
) {
    assert_eq!(
        CompilerOptions::from_profile(profile).policy_time_storage,
        TimeStorage::UnsignedMilliseconds
    );
}
