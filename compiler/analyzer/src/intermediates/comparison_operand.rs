//! The type at which a comparison compares its operands.
//!
//! A comparison (`=`, `<>`, `<`, `<=`, `>`, `>=` and the functions `EQ`,
//! `NE`, `LT`, `LE`, `GT`, `GE`) has a `BOOL` result, so its own resolved
//! type says nothing about how to compare the operands. They are compared at
//! the type one of them widens to, whichever side it is on, by the same
//! relation the numeric arithmetic overload uses for its result.
//!
//! See `specs/design/comparison-operand-type.md`.

use ironplc_dsl::common::TypeName;
use ironplc_parser::options::CompilerOptions;

use super::common_operand::{common_operand, common_operand_of, CommonOperand};

/// Returns the type at which a comparison of operands of types `left` and
/// `right` compares them, or `None` when an operand has no type or the pair
/// has no type both compute at.
pub(crate) fn comparison_operand_type(
    left: Option<&TypeName>,
    right: Option<&TypeName>,
    options: &CompilerOptions,
) -> Option<TypeName> {
    common_operand(left?, right?, options)
}

/// Returns the type at which a comparison of operands of types `operands`
/// compares every one of them: for two, [`comparison_operand_type`]; for the
/// three or more inputs of an extensible comparison such as `GT(a, b, c)`,
/// the type every one of them computes at ([`common_operand_of`]), as
/// `MAX(a, b, c)` computes at it (REQ-CMP-analyzer-015). `None` when an
/// operand has no type or no type holds every one.
pub(crate) fn comparison_operand_type_of(
    operands: &[Option<&TypeName>],
    options: &CompilerOptions,
) -> Option<TypeName> {
    match operands {
        [left, right] => comparison_operand_type(*left, *right, options),
        _ => match common_operand_of(operands, options)? {
            CommonOperand::Input(position) => operands.get(position).copied().flatten().cloned(),
            CommonOperand::Type(type_name) => Some(type_name),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;
    use spec_test_macro::spec_test;

    fn operand_type(left: &str, right: &str) -> Option<TypeName> {
        comparison_operand_type(
            Some(&TypeName::from(left)),
            Some(&TypeName::from(right)),
            &CompilerOptions::default(),
        )
    }

    #[spec_test(REQ_CMP_analyzer_001)]
    #[rstest]
    #[case::right_wider("DINT", "LINT", "LINT")]
    #[case::left_wider("LINT", "DINT", "LINT")]
    #[case::unsigned("UDINT", "ULINT", "ULINT")]
    #[case::unsigned_into_signed("UDINT", "LINT", "LINT")]
    fn comparison_operand_type_when_integers_then_wider(
        #[case] left: &str,
        #[case] right: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(operand_type(left, right), Some(TypeName::from(expected)));
    }

    #[spec_test(REQ_CMP_analyzer_002)]
    #[rstest]
    #[case::right_wider("DWORD", "LWORD")]
    #[case::left_wider("LWORD", "BYTE")]
    fn comparison_operand_type_when_bit_strings_then_lword(
        #[case] left: &str,
        #[case] right: &str,
    ) {
        assert_eq!(operand_type(left, right), Some(TypeName::from("LWORD")));
    }

    #[spec_test(REQ_CMP_analyzer_003)]
    #[rstest]
    #[case::real_lreal("REAL", "LREAL", "LREAL")]
    #[case::lreal_real("LREAL", "REAL", "LREAL")]
    #[case::int_real("INT", "REAL", "REAL")]
    #[case::real_dint_lossless("DINT", "LREAL", "LREAL")]
    fn comparison_operand_type_when_reals_then_wider_real(
        #[case] left: &str,
        #[case] right: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(operand_type(left, right), Some(TypeName::from(expected)));
    }

    #[spec_test(REQ_CMP_analyzer_004)]
    #[rstest]
    #[case::time("TIME", "LTIME", "LTIME")]
    #[case::date("LDATE", "DATE", "LDATE")]
    #[case::time_of_day("TIME_OF_DAY", "LTIME_OF_DAY", "LTIME_OF_DAY")]
    #[case::date_and_time("DATE_AND_TIME", "LDATE_AND_TIME", "LDATE_AND_TIME")]
    fn comparison_operand_type_when_short_and_long_temporal_then_long(
        #[case] left: &str,
        #[case] right: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(operand_type(left, right), Some(TypeName::from(expected)));
    }

    #[spec_test(REQ_CMP_analyzer_005)]
    #[rstest]
    #[case::literal_left("ANY_INT", "LINT")]
    #[case::literal_right("LINT", "ANY_INT")]
    fn comparison_operand_type_when_literal_then_concrete(#[case] left: &str, #[case] right: &str) {
        assert_eq!(operand_type(left, right), Some(TypeName::from("LINT")));
    }

    #[spec_test(REQ_CMP_analyzer_006)]
    #[rstest]
    #[case::signed_unsigned("DINT", "UDINT")]
    #[case::integer_real_lossy("DINT", "REAL")]
    #[case::different_families("TIME", "DATE")]
    fn comparison_operand_type_when_neither_widens_then_none(
        #[case] left: &str,
        #[case] right: &str,
    ) {
        assert_eq!(operand_type(left, right), None);
    }

    #[spec_test(REQ_CMP_analyzer_014)]
    #[rstest]
    #[case::int_right("INT", "ANY_REAL", Some("REAL"))]
    #[case::int_left("ANY_REAL", "INT", Some("REAL"))]
    #[case::uint("UINT", "ANY_REAL", Some("REAL"))]
    #[case::dint_lossy("DINT", "ANY_REAL", None)]
    #[case::lint_lossy("ANY_REAL", "LINT", None)]
    fn comparison_operand_type_when_real_literal_beside_integer_then_real_if_it_widens(
        #[case] left: &str,
        #[case] right: &str,
        #[case] expected: Option<&str>,
    ) {
        assert_eq!(operand_type(left, right), expected.map(TypeName::from));
    }

    #[test]
    fn comparison_operand_type_when_operand_untyped_then_none() {
        let lint = TypeName::from("LINT");
        let options = CompilerOptions::default();
        assert_eq!(comparison_operand_type(None, Some(&lint), &options), None);
        assert_eq!(comparison_operand_type(Some(&lint), None, &options), None);
    }

    fn operand_type_of(operands: &[&str]) -> Option<TypeName> {
        let names: Vec<TypeName> = operands.iter().map(|name| TypeName::from(*name)).collect();
        let operands: Vec<Option<&TypeName>> = names.iter().map(Some).collect();
        comparison_operand_type_of(&operands, &CompilerOptions::default())
    }

    #[spec_test(REQ_CMP_analyzer_015)]
    #[rstest]
    #[case::pair_as_comparison_operand_type(&["DINT", "LINT"], Some("LINT"))]
    #[case::widest_of_three(&["INT", "LINT", "DINT"], Some("LINT"))]
    #[case::widest_holds_signed_and_unsigned(&["DINT", "UDINT", "LINT"], Some("LINT"))]
    #[case::literal_takes_concrete(&["ANY_INT", "SINT", "ANY_INT"], Some("SINT"))]
    #[case::real_literal_beside_integer(&["INT", "ANY_REAL", "INT"], Some("REAL"))]
    #[case::no_type_holds_signed_and_unsigned(&["DINT", "DINT", "UDINT"], None)]
    #[case::integer_beside_real(&["INT", "REAL", "DINT"], None)]
    fn comparison_operand_type_of_when_inputs_then_type_every_one_computes_at(
        #[case] operands: &[&str],
        #[case] expected: Option<&str>,
    ) {
        assert_eq!(operand_type_of(operands), expected.map(TypeName::from));
    }
}
