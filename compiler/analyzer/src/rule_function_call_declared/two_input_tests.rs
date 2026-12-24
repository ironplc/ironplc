//! A standard function IEC 61131-3 declares extensible that a dialect
//! narrows to two inputs: `CONCAT` (REQ-CB-analyzer-056) and `GT`, `GE`,
//! `EQ`, `LE` and `LT` (REQ-KF-analyzer-012). A third input is P4018, with
//! help on writing the call with the base set.

use super::*;
use crate::test_helpers::{
    codes, diagnostic_codes, rule_diagnostics, rule_diagnostics_with_tc2_standard,
    with_two_input_library,
};
use ironplc_base_sets::BaseSet;
use ironplc_parser::options::Profile;
use rstest::rstest;
use spec_test_macro::spec_test;

/// A program that stores the call `call` in a `STRING`.
fn concat_program(call: &str) -> String {
    format!(
        "
PROGRAM main
VAR
s : STRING;
END_VAR
s := {call};
END_PROGRAM"
    )
}

/// CODESYS and TwinCAT declare `CONCAT` with two inputs, so a third is
/// P4018, with help on writing the call with the base set; the IEC 61131-3
/// base sets declare it extensible.
#[spec_test(REQ_CB_analyzer_056)]
fn apply_when_concat_of_three_then_p4018_where_concat_takes_two() {
    let program = concat_program("CONCAT('a', 'b', 'c')");
    for profile in Profile::ALL {
        let options = CompilerOptions::from_profile(*profile);
        // TwinCAT has CONCAT only through Tc2_Standard, which declares it
        // with two inputs (REQ-BSD-analyzer-015).
        let diagnostics = if *profile == Profile::TwinCat {
            rule_diagnostics_with_tc2_standard(apply, &program, &options)
        } else {
            rule_diagnostics(apply, &program, &options)
        };
        if matches!(profile, Profile::Codesys | Profile::TwinCat) {
            assert_eq!(
                diagnostic_codes(&diagnostics),
                codes(&[Problem::FunctionCallWrongArgCount]),
                "{profile}"
            );
            assert!(
                diagnostics[0]
                    .help()
                    .iter()
                    .any(|help| help.contains("CONCAT(CONCAT(a, b), c)")),
                "{profile}: {diagnostics:?}"
            );
        } else {
            assert_eq!(diagnostic_codes(&diagnostics), codes(&[]), "{profile}");
        }
    }
}

#[rstest]
#[case::two_inputs("CONCAT('a', 'b')", &[])]
#[case::one_input("CONCAT('a')", &[Problem::FunctionCallWrongArgCount])]
fn apply_when_two_input_concat_then_counts_as_two_input_function(
    #[case] call: &str,
    #[case] expected: &[Problem],
) {
    let options = with_two_input_library(CompilerOptions::default());
    let diagnostics = rule_diagnostics(apply, &concat_program(call), &options);

    assert_eq!(diagnostic_codes(&diagnostics), codes(expected));
    // Too few inputs is no call the extensible CONCAT would take either.
    assert!(
        diagnostics.iter().all(|d| d.help().is_empty()),
        "{diagnostics:?}"
    );
}

/// A program that stores the call `call` in a `BOOL`.
fn compare_program(call: &str) -> String {
    format!(
        "
PROGRAM main
VAR
    a : DINT;
    b : DINT;
    c : DINT;
    q : BOOL;
END_VAR
    q := {call};
END_PROGRAM"
    )
}

/// `GT`, `GE`, `EQ`, `LE` and `LT` take any number of inputs where the base
/// set declares them extensible, and two where it does not, with help on
/// writing the call with the base set.
#[spec_test(REQ_KF_analyzer_012)]
#[rstest]
fn apply_when_comparison_of_three_then_p4018_where_comparisons_take_two(
    #[values("GT", "GE", "EQ", "LE", "LT")] function: &str,
) {
    let program = compare_program(&format!("{function}(a, b, c)"));
    for profile in Profile::ALL {
        let options = CompilerOptions::from_profile(*profile);
        let diagnostics = rule_diagnostics(apply, &program, &options);
        if BaseSet::bundled(options.base_set)
            .unwrap()
            .extensible_compare()
        {
            assert_eq!(diagnostic_codes(&diagnostics), codes(&[]), "{profile}");
        } else {
            assert_eq!(
                diagnostic_codes(&diagnostics),
                codes(&[Problem::FunctionCallWrongArgCount]),
                "{profile}"
            );
            assert!(
                diagnostics[0]
                    .help()
                    .iter()
                    .any(|help| help.contains("GT(a, b) AND GT(b, c)")),
                "{profile}: {diagnostics:?}"
            );
        }
    }
}

/// The comparisons take two inputs in the base sets of the `codesys` and
/// `twincat` profiles and are extensible in every other.
#[test]
fn from_profile_when_codesys_family_then_comparisons_take_two() {
    for profile in Profile::ALL {
        let options = CompilerOptions::from_profile(*profile);
        assert_eq!(
            BaseSet::bundled(options.base_set)
                .unwrap()
                .extensible_compare(),
            !matches!(profile, Profile::Codesys | Profile::TwinCat),
            "{profile}"
        );
    }
}

/// `NE` takes two inputs in every profile, so a third is P4018 without the
/// help for the extensible comparisons.
#[test]
fn apply_when_ne_of_three_then_p4018_without_help_in_every_dialect() {
    let program = compare_program("NE(a, b, c)");
    for profile in Profile::ALL {
        let options = CompilerOptions::from_profile(*profile);
        let diagnostics = rule_diagnostics(apply, &program, &options);
        assert_eq!(
            diagnostic_codes(&diagnostics),
            codes(&[Problem::FunctionCallWrongArgCount]),
            "{profile}"
        );
        assert!(
            diagnostics.iter().all(|d| d.help().is_empty()),
            "{profile}: {diagnostics:?}"
        );
    }
}

/// Too few inputs is no call the extensible comparison would take either,
/// so it has no help.
#[test]
fn apply_when_two_input_comparison_of_one_then_p4018_without_help() {
    let options = with_two_input_library(CompilerOptions::default());
    let diagnostics = rule_diagnostics(apply, &compare_program("GT(a)"), &options);
    assert_eq!(
        diagnostic_codes(&diagnostics),
        codes(&[Problem::FunctionCallWrongArgCount])
    );
    assert!(
        diagnostics.iter().all(|d| d.help().is_empty()),
        "{diagnostics:?}"
    );
}
