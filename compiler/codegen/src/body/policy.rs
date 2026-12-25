//! The behaviour policies a lowered intrinsic names (ADR-0049), as this
//! backend encodes them.

use ironplc_container::opcode::builtin::bcd::{self, Conversion, Width};
use ironplc_container::opcode::builtin::shr;
use ironplc_container::opcode::builtin::str_to_num::{func_id, Target};
use ironplc_container::policy::{
    BcdInvalidDigit, BcdOverflow, ShrNegative, StringToNumFailure, StringToNumNonNumeric,
};
use ironplc_ir::lowered::{
    DigitOverflow, InvalidDigit, NegativeShift, NonNumeric, ParseFailure, ParsePolicy,
};

/// The builtin that reads the string at a data region offset as a number of
/// `target`, as `policy` says.
pub(super) fn parse_builtin(target: Target, policy: ParsePolicy) -> u16 {
    let non_numeric = match policy.non_numeric {
        NonNumeric::Reject => StringToNumNonNumeric::Reject,
        NonNumeric::IgnoreTrailing => StringToNumNonNumeric::IgnoreTrailing,
        NonNumeric::IgnoreSurrounding => StringToNumNonNumeric::IgnoreSurrounding,
    };
    let failure = match policy.failure {
        ParseFailure::Trap => StringToNumFailure::Trap,
        ParseFailure::Zero => StringToNumFailure::Zero,
    };
    func_id(target, non_numeric, failure)
}

/// The builtin that decodes a BCD bit string of `width`, a nibble above 9
/// handled as `invalid_digit` says.
pub(super) fn bcd_to_int_builtin(width: Width, invalid_digit: InvalidDigit) -> u16 {
    let invalid_digit = match invalid_digit {
        InvalidDigit::Trap => BcdInvalidDigit::Trap,
        InvalidDigit::Zero => BcdInvalidDigit::Zero,
        InvalidDigit::DigitValue => BcdInvalidDigit::DigitValue,
    };
    bcd::func_id(Conversion::BcdToInt(invalid_digit), width)
}

/// The builtin that encodes a value as a BCD bit string of `width`, more
/// digits than it holds handled as `overflow` says.
pub(super) fn int_to_bcd_builtin(width: Width, overflow: DigitOverflow) -> u16 {
    let overflow = match overflow {
        DigitOverflow::Trap => BcdOverflow::Trap,
        DigitOverflow::LowDigits => BcdOverflow::LowDigits,
    };
    bcd::func_id(Conversion::IntToBcd(overflow), width)
}

/// The builtin that shifts a signed integer of the operation width `width`
/// right, a negative one handled as `negative` says.
pub(super) fn shr_signed_builtin(width: shr::Width, negative: NegativeShift) -> u16 {
    let negative = match negative {
        NegativeShift::Trap => ShrNegative::Trap,
        NegativeShift::SignFill => ShrNegative::SignFill,
    };
    shr::func_id(width, negative)
}
