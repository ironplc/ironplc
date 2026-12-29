//! The type-compatibility predicate shared by the semantic rules that compare
//! a value's resolved type against the type a position requires: a function
//! argument against its parameter, a function result against its assignment
//! target, an assignment value against its variable.
//!
//! The rules must agree with each other. A value that is accepted as a
//! function argument but rejected when assigned to a variable of the same
//! type would be a puzzle, so the relation is stated once, here, and every
//! rule asks the same question of it: `are_types_compatible(expected, actual)`.
//!
//! The relation is exact type matching plus the implicit conversions the
//! project has decided to allow: the generic categories (`ANY_INT`,
//! `ANY_NUM`, ...) that standard-library signatures use, untyped-literal
//! inference (ADR-0028), lossless widening (ADR-0029), and the flag-gated
//! cross-family widening (ADR-0031).
//!
//! An unsigned integer literal written without a prefix has a category of
//! its own, [`GenericTypeName::UnsignedIntLiteral`], so that it can be told
//! from an integer whose width its context picks (`ANY_INT`, such as the
//! result of `TRUNC`). The relation judges the two alike, except where a bit
//! string is expected: IEC 61131-3 defines an integer literal as representing
//! a `BYTE`, `WORD`, `DWORD` or `LWORD` value too, so the literal is accepted
//! as one in every dialect, while `ANY_INT` is accepted as one only with
//! `--allow-untyped-int-to-bit-string` (ADR-0067). A bitwise operation on
//! literals is [`GenericTypeName::UntypedBitString`], a bit string and not an
//! integer.

use ironplc_dsl::common::*;
use ironplc_dsl::time::TemporalWidth;
use ironplc_parser::options::CompilerOptions;

/// Returns true if `actual` is type-compatible with `expected`.
///
/// Exact matches always pass. If `actual` is a generic type (ANY_INT,
/// ANY_REAL, etc.) and `expected` is a concrete elementary type, delegates
/// to `GenericTypeName::is_compatible_with`.
///
/// Bare integer literals (ANY_INT) are also accepted where REAL or LREAL
/// is expected, and an unsigned one where BYTE, WORD, DWORD or LWORD is.
/// This is type inference for untyped literals, not implicit widening of
/// typed expressions (see ADR-0028 and ADR-0067).
pub(crate) fn are_types_compatible(
    expected: &TypeName,
    actual: &TypeName,
    options: &CompilerOptions,
) -> bool {
    if *expected == *actual {
        return true;
    }
    // Generic expected type (a standard-library parameter such as ANY_REAL,
    // ANY_NUM, or ANY_ELEMENTARY). The concrete or generic actual type must fall
    // within the generic category. See `is_compatible_with_generic_param`.
    if let Ok(expected_generic) = GenericTypeName::try_from(&expected.id) {
        return is_compatible_with_generic_param(&expected_generic, actual, options);
    }
    if let Ok(generic) = GenericTypeName::try_from(&actual.id) {
        if let Ok(elementary) = ElementaryTypeName::try_from(&expected.id) {
            if generic.is_compatible_with(&elementary) {
                return true;
            }
            // Bare integer literals (ANY_INT) can be inferred as REAL/LREAL.
            // See ADR-0028 for rationale.
            if is_integer_category(&generic)
                && matches!(
                    elementary,
                    ElementaryTypeName::REAL | ElementaryTypeName::LREAL
                )
            {
                return true;
            }
            // An unsigned integer literal is a bit-string literal where a
            // bit string is expected; an integer whose width its context
            // picks is one only with --allow-untyped-int-to-bit-string. This
            // is literal typing, not widening. See ADR-0067.
            if is_bit_string_category(&generic, options)
                && matches!(
                    elementary,
                    ElementaryTypeName::BYTE
                        | ElementaryTypeName::WORD
                        | ElementaryTypeName::DWORD
                        | ElementaryTypeName::LWORD
                )
            {
                return true;
            }
        }
    }
    // Implicit widening: integer-to-integer, integer-to-real (lossless),
    // real-to-real (REAL → LREAL), bit-string-to-bit-string. See ADR-0029 and
    // ADR-0031.
    if let Ok(actual_elem) = ElementaryTypeName::try_from(&actual.id) {
        if let Ok(expected_elem) = ElementaryTypeName::try_from(&expected.id) {
            if actual_elem.can_widen_to(&expected_elem) {
                return true;
            }
            // Cross-family widening (bit-string → strictly wider integer).
            if options.allow_cross_family_widening
                && actual_elem.can_widen_cross_family_to(&expected_elem)
            {
                return true;
            }
            // Cross-family conversion at equal width (a bit string and the
            // unsigned integer of its width, such as UINT ↔ WORD, both
            // directions). Widens nothing, so it is a separate flag.
            if options.allow_cross_family_conversion
                && actual_elem.can_convert_cross_family_to(&expected_elem)
            {
                return true;
            }
            // Temporal types come in a short and long form (TIME/LTIME,
            // DATE/LDATE, etc.), and the long one holds the same unit in a
            // wider count (the ADR-0025 amendment), so the short widens into
            // the long exactly as INT widens into DINT. Narrowing does not:
            // `t : TIME := LTIME#30d` asks for a duration the storage cannot
            // hold, and silently keeping its low bits is what this change
            // exists to stop.
            if widens_within_temporal_family(&actual_elem, &expected_elem) {
                return true;
            }
        }
    }
    false
}

/// Returns true if a value of type `actual` may be stored where `expected`
/// is required: assigned to a variable of it, or passed to a parameter of it.
///
/// This is [`are_types_compatible`], and also the conversions that may change
/// the value: with `--allow-implicit-integer-conversion`, any integer or bit
/// string to any other (ADR-0079), and with `--allow-implicit-real-narrowing`,
/// an `LREAL` to a `REAL` (ADR-0083). An operator asks `are_types_compatible`
/// instead: which type an operation computes at does not depend on those
/// flags, so `d + i` on a `DINT` and an `INT` is computed as a `DINT`, and
/// `l + r` on an `LREAL` and a `REAL` as an `LREAL`, with them as without
/// them.
pub(crate) fn is_storable_as(
    expected: &TypeName,
    actual: &TypeName,
    options: &CompilerOptions,
) -> bool {
    are_types_compatible(expected, actual, options)
        || converts_with_change(expected, actual, options)
}

/// Whether a flag allows a value of type `actual` to be stored as one of
/// `expected` that may differ from it.
fn converts_with_change(expected: &TypeName, actual: &TypeName, options: &CompilerOptions) -> bool {
    match (
        ElementaryTypeName::try_from(&expected.id),
        ElementaryTypeName::try_from(&actual.id),
    ) {
        (Ok(expected), Ok(actual)) => {
            (options.allow_implicit_integer_conversion && actual.can_convert_integer_to(&expected))
                || (options.allow_implicit_real_narrowing && actual.can_round_to(&expected))
        }
        _ => false,
    }
}

/// The temporal family a type belongs to, and which of its two widths it is.
///
/// `None` for a type that is not temporal.
fn temporal_family(t: &ElementaryTypeName) -> Option<(u8, TemporalWidth)> {
    use ElementaryTypeName::*;
    use TemporalWidth::{Long, Short};
    match t {
        TIME => Some((0, Short)),
        LTIME => Some((0, Long)),
        DATE => Some((1, Short)),
        LDATE => Some((1, Long)),
        TimeOfDay => Some((2, Short)),
        LTimeOfDay => Some((2, Long)),
        DateAndTime => Some((3, Short)),
        LDateAndTime => Some((3, Long)),
        _ => None,
    }
}

/// Returns true if both types belong to the same temporal family, at either
/// width.
///
/// This is the question *overload resolution* asks — a typed `ADD_TIME`
/// overload declares a `TIME` parameter and an `LTIME` operand selects it just
/// the same, because the overload names the operation rather than the storage.
/// Assignment compatibility asks the directional question below instead: what
/// may be *stored* where.
pub(crate) fn same_temporal_family(a: &ElementaryTypeName, b: &ElementaryTypeName) -> bool {
    matches!(
        (temporal_family(a), temporal_family(b)),
        (Some((x, _)), Some((y, _))) if x == y
    )
}

/// Returns true if `actual` is the same temporal type as `expected` or the
/// narrower member of the same family.
///
/// `TIME` into `LTIME` widens a count into more bits of the same unit, which
/// loses nothing. `LTIME` into `TIME` narrows, and the whole point of the long
/// member is to hold values the short one cannot, so the compiler says so
/// rather than keeping the low bits.
///
/// This is deliberately unlike `STRING` and `WSTRING`, which are mutually
/// unconvertible (ADR-0034) because their *encodings* differ rather than their
/// widths.
fn widens_within_temporal_family(
    actual: &ElementaryTypeName,
    expected: &ElementaryTypeName,
) -> bool {
    match (temporal_family(actual), temporal_family(expected)) {
        (Some((from, from_width)), Some((to, to_width))) => {
            from == to && (from_width == to_width || from_width == TemporalWidth::Short)
        }
        _ => false,
    }
}

/// Returns true if `actual` is acceptable where a generic parameter type
/// `expected` (e.g. `ANY_REAL`, `ANY_NUM`) is required.
///
/// Standard-library functions declare their parameters using the IEC 61131-3
/// generic type categories. A concrete argument type is checked with
/// [`GenericTypeName::is_compatible_with`]. A generic argument type (produced for
/// untyped literals — an untyped integer literal is `ANY_INT`, an untyped real
/// literal is `ANY_REAL`) is checked against the parameter category with
/// [`generic_actual_satisfies`].
fn is_compatible_with_generic_param(
    expected: &GenericTypeName,
    actual: &TypeName,
    options: &CompilerOptions,
) -> bool {
    if let Ok(actual_elem) = ElementaryTypeName::try_from(&actual.id) {
        return expected.is_compatible_with(&actual_elem);
    }
    if let Ok(actual_generic) = GenericTypeName::try_from(&actual.id) {
        return generic_actual_satisfies(&actual_generic, expected, options);
    }
    false
}

/// Returns true if a value whose type is the generic category `actual` can be
/// used where the generic category `expected` is required.
///
/// In practice `actual` originates from an untyped literal (`ANY_INT` for integer
/// literals, `ANY_REAL` for real literals) or an unresolved generic function
/// return. The relation models the IEC 61131-3 generic-type hierarchy plus the
/// integer-literal-to-real inference from ADR-0028 and the
/// integer-literal-to-bit-string inference from ADR-0067.
fn generic_actual_satisfies(
    actual: &GenericTypeName,
    expected: &GenericTypeName,
    options: &CompilerOptions,
) -> bool {
    use GenericTypeName::*;
    if actual == expected {
        return true;
    }
    match expected {
        Any | AnyElementary => true,
        AnyMagnitude => {
            is_integer_category(actual) || matches!(actual, AnyReal | AnyNum | AnyMagnitude)
        }
        AnyNum => is_integer_category(actual) || matches!(actual, AnyReal | AnyNum),
        // Integer literals infer as real (ADR-0028).
        AnyReal => is_integer_category(actual) || matches!(actual, AnyReal),
        AnyInt | UnsignedIntLiteral => is_integer_category(actual),
        // Integer literals infer as bit strings (ADR-0067).
        AnyBit | UntypedBitString => is_bit_string_category(actual, options),
        AnyString => matches!(actual, AnyString),
        AnyDate => matches!(actual, AnyDate),
        AnyDerived => false,
    }
}

/// Returns true for the categories of an integer whose type its context
/// picks: `ANY_INT`, and the category of an unsigned integer literal written
/// without a prefix, which is judged as `ANY_INT`.
fn is_integer_category(generic: &GenericTypeName) -> bool {
    matches!(
        generic,
        GenericTypeName::AnyInt | GenericTypeName::UnsignedIntLiteral
    )
}

/// Returns true for the categories a value of which is accepted where a
/// `BYTE`, `WORD`, `DWORD` or `LWORD` is expected: a bit string whose width
/// its context picks, an unsigned integer literal, which IEC 61131-3 lets
/// stand for one (ADR-0067), and, with `--allow-untyped-int-to-bit-string`,
/// an integer whose width its context picks.
fn is_bit_string_category(generic: &GenericTypeName, options: &CompilerOptions) -> bool {
    match generic {
        GenericTypeName::AnyBit
        | GenericTypeName::UntypedBitString
        | GenericTypeName::UnsignedIntLiteral => true,
        GenericTypeName::AnyInt => options.allow_untyped_int_to_bit_string,
        _ => false,
    }
}

/// Returns true if the type name is one [`are_types_compatible`] can judge: an
/// elementary type or a generic category (untyped literal). User-defined types
/// (enums, structures, function blocks, arrays, sized strings, references)
/// return false so that a rule can skip them rather than report them.
pub(crate) fn is_checkable_type(type_name: &TypeName) -> bool {
    ElementaryTypeName::try_from(&type_name.id).is_ok()
        || GenericTypeName::try_from(&type_name.id).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn are_types_compatible_when_exact_match_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("INT"),
            &TypeName::from("INT"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_any_int_to_int_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("INT"),
            &TypeName::from("ANY_INT"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_any_int_to_dint_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("DINT"),
            &TypeName::from("ANY_INT"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_any_real_to_real_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("REAL"),
            &TypeName::from("ANY_REAL"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_any_real_to_lreal_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("LREAL"),
            &TypeName::from("ANY_REAL"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_any_int_to_real_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("REAL"),
            &TypeName::from("ANY_INT"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_any_int_to_lreal_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("LREAL"),
            &TypeName::from("ANY_INT"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_dint_to_int_then_false() {
        let opts = CompilerOptions::default();
        assert!(!are_types_compatible(
            &TypeName::from("INT"),
            &TypeName::from("DINT"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_int_to_dint_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("DINT"),
            &TypeName::from("INT"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_usint_to_int_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("INT"),
            &TypeName::from("USINT"),
            &opts,
        ));
    }

    // --- Standard widening tests (ADR-0031) ---

    #[test]
    fn are_types_compatible_when_int_to_real_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("REAL"),
            &TypeName::from("INT"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_dint_to_real_then_false() {
        let opts = CompilerOptions::default();
        assert!(!are_types_compatible(
            &TypeName::from("REAL"),
            &TypeName::from("DINT"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_byte_to_word_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("WORD"),
            &TypeName::from("BYTE"),
            &opts,
        ));
    }

    // --- are_types_compatible: generic expected (stdlib parameters) ---

    #[test]
    fn are_types_compatible_when_any_real_expected_real_actual_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("ANY_REAL"),
            &TypeName::from("REAL"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_any_real_expected_bool_actual_then_false() {
        let opts = CompilerOptions::default();
        assert!(!are_types_compatible(
            &TypeName::from("ANY_REAL"),
            &TypeName::from("BOOL"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_any_num_expected_int_actual_then_true() {
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("ANY_NUM"),
            &TypeName::from("INT"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_any_real_expected_any_int_actual_then_true() {
        // Untyped integer literal (ANY_INT) inferred as real (ADR-0028).
        let opts = CompilerOptions::default();
        assert!(are_types_compatible(
            &TypeName::from("ANY_REAL"),
            &TypeName::from("ANY_INT"),
            &opts,
        ));
    }

    #[test]
    fn are_types_compatible_when_any_int_expected_any_real_actual_then_false() {
        let opts = CompilerOptions::default();
        assert!(!are_types_compatible(
            &TypeName::from("ANY_INT"),
            &TypeName::from("ANY_REAL"),
            &opts,
        ));
    }
}
