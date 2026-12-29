use crate::policy::{BcdInvalidDigit, BcdOverflow, BehaviorPolicy};

/// First func_id of the block.
pub const BASE: u16 = 0x0500;
/// Last func_id of the block (inclusive).
pub const END: u16 = 0x051F;
/// func_ids per conversion: four widths of [`WIDTH_STRIDE`] each.
pub const CONVERSION_STRIDE: u16 = 16;
/// func_ids per width: room for four alternatives.
pub const WIDTH_STRIDE: u16 = 4;

/// The width of the BCD bit string a conversion reads or writes, which fixes
/// its number of digits: one per four bits.
///
/// The discriminant is the width's position within a conversion's stride.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Width {
    /// A `BYTE`: two digits.
    B8 = 0,
    /// A `WORD`: four digits.
    B16 = 1,
    /// A `DWORD`: eight digits.
    B32 = 2,
    /// An `LWORD`: sixteen digits.
    B64 = 3,
}

impl Width {
    /// Every width, in block order.
    pub const ALL: &'static [Width] = &[Width::B8, Width::B16, Width::B32, Width::B64];

    /// The number of bits of the bit string.
    pub fn bits(self) -> u32 {
        8 << (self as u32)
    }

    /// The number of decimal digits the bit string holds, one per nibble.
    pub fn digits(self) -> u32 {
        self.bits() / 4
    }

    fn from_index(index: u16) -> Option<Width> {
        Self::ALL.get(index as usize).copied()
    }
}

/// Which way a BCD conversion goes, with the alternative of the policy that
/// governs that way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conversion {
    /// A BCD bit string decoded to an integer (`BCD_TO_INT`), under the
    /// policy for a nibble above 9.
    BcdToInt(BcdInvalidDigit),
    /// An integer encoded as a BCD bit string (`INT_TO_BCD`), under the
    /// policy for a value with more digits than the bit string holds.
    IntToBcd(BcdOverflow),
}

impl Conversion {
    /// The conversion's position in the block: `BcdToInt` first.
    fn position(self) -> u16 {
        match self {
            Conversion::BcdToInt(_) => 0,
            Conversion::IntToBcd(_) => 1,
        }
    }

    /// The alternative's offset within a width's stride.
    fn alternative(self) -> u16 {
        match self {
            Conversion::BcdToInt(invalid_digit) => invalid_digit.index(),
            Conversion::IntToBcd(overflow) => overflow.index(),
        }
    }
}

/// The conversion and width a decoded BCD func_id carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoding {
    pub conversion: Conversion,
    pub width: Width,
}

/// The func_id for `conversion` of a bit string `width` wide.
pub fn func_id(conversion: Conversion, width: Width) -> u16 {
    BASE + conversion.position() * CONVERSION_STRIDE
        + (width as u16) * WIDTH_STRIDE
        + conversion.alternative()
}

/// Decodes a func_id in the block back to its conversion and width, or
/// `None` when `func_id` is outside the block or is a spare slot.
pub fn decode(func_id: u16) -> Option<Encoding> {
    if !(BASE..=END).contains(&func_id) {
        return None;
    }
    let offset = func_id - BASE;
    let within = offset % CONVERSION_STRIDE;
    let width = Width::from_index(within / WIDTH_STRIDE)?;
    let alternative = within % WIDTH_STRIDE;
    let conversion = match offset / CONVERSION_STRIDE {
        0 => Conversion::BcdToInt(BcdInvalidDigit::from_index(alternative)?),
        1 => Conversion::IntToBcd(BcdOverflow::from_index(alternative)?),
        _ => return None,
    };
    Some(Encoding { conversion, width })
}

#[cfg(test)]
mod tests {
    // The block arithmetic, the pinned rows and `decode` are checked by the
    // REQ-BP-container-006 and -007 conformance tests.
    use crate::builtin::*;
    use crate::policy::{BcdInvalidDigit, BcdOverflow, BehaviorPolicy};
    use std::format;
    use std::vec::Vec;

    #[test]
    fn name_when_each_row_then_names_conversion_width_and_alternative() {
        // The disassembler shows the alternative: every row's name carries
        // the conversion, the width and the alternative.
        let conversions = BcdInvalidDigit::ALL
            .iter()
            .map(|alt| {
                (
                    bcd::Conversion::BcdToInt(*alt),
                    "BCD_TO_INT",
                    alt.cli_name(),
                )
            })
            .chain(BcdOverflow::ALL.iter().map(|alt| {
                (
                    bcd::Conversion::IntToBcd(*alt),
                    "INT_TO_BCD",
                    alt.cli_name(),
                )
            }));
        for (conversion, prefix, alternative) in conversions {
            for width in bcd::Width::ALL {
                let expected = format!(
                    "{prefix}_{}_{}",
                    width.bits(),
                    alternative.replace('-', "_").to_uppercase()
                );
                let id = bcd::func_id(conversion, *width);
                assert_eq!(name(id), Some(expected.as_str()));
            }
        }
    }

    #[test]
    fn decode_when_spare_slot_then_none() {
        // The spare slot of the BYTE decode stride.
        assert_eq!(bcd::decode(0x0503), None);
        // The two spare slots of the BYTE encode stride.
        assert_eq!(bcd::decode(0x0512), None);
        assert_eq!(bcd::decode(0x0513), None);
    }

    #[test]
    fn digits_when_each_width_then_one_digit_per_nibble() {
        let digits: Vec<u32> = bcd::Width::ALL.iter().map(|w| w.digits()).collect();
        assert_eq!(digits, [2, 4, 8, 16]);
    }
}
