//! Which operands `SHL`, `SHR`, `ROL` and `ROR` take beyond their signatures.
//!
//! IEC 61131-3 declares the four over `ANY_BIT`, with an `ANY_INT` count, and
//! the signatures say so. Two flags add operands the signatures do not name:
//!
//! - `--allow-integer-bit-shift` admits an integer as the shifted value,
//!   `SHR(i, 1)` (ADR-0082);
//! - `--allow-cross-family-widening` admits a bit string as the count,
//!   `SHR(w, b)`, when it widens to an integer, as it does wherever a wider
//!   integer is expected (ADR-0031). An `LWORD` widens to none.
//!
//! See `specs/design/bit-shift-operands.md`.

use ironplc_dsl::common::{ElementaryTypeName, GenericTypeName, TypeName};
use ironplc_dsl::core::Id;
use ironplc_parser::options::CompilerOptions;

use crate::builtin_function::BuiltinFunction;
use crate::function_environment::FunctionSignature;

/// Returns true if a flag of `options` admits an `operand` that the signature
/// of the shift or rotate `signature` does not take for its input `param`.
/// False for any other function.
pub(crate) fn accepted_by_flag(
    signature: &FunctionSignature,
    param: &Id,
    operand: &TypeName,
    options: &CompilerOptions,
) -> bool {
    if is_shifted_integer(signature, param, operand) {
        return options.allow_integer_bit_shift;
    }
    is_bit_shift(signature)
        && *param == Id::from("N")
        && options.allow_cross_family_widening
        && ElementaryTypeName::try_from(&operand.id).is_ok_and(|operand| {
            // The widest integer holds every bit string that any holds.
            operand.can_widen_cross_family_to(&ElementaryTypeName::LINT)
        })
}

/// Returns true if `operand` is the type of an integer passed as the value
/// the shift or rotate `signature` shifts, its input `param`.
pub(crate) fn is_shifted_integer(
    signature: &FunctionSignature,
    param: &Id,
    operand: &TypeName,
) -> bool {
    is_bit_shift(signature)
        && *param == Id::from("IN")
        && ElementaryTypeName::try_from(&operand.id)
            .is_ok_and(|operand| GenericTypeName::AnyInt.is_compatible_with(&operand))
}

fn is_bit_shift(signature: &FunctionSignature) -> bool {
    matches!(
        signature.builtin_function,
        Some(BuiltinFunction::BitShift(_))
    )
}
