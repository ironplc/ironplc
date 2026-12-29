//! Behavior policies: the enumerated alternatives for implementer-specific
//! behavior, selected at compile time and encoded in the bytecode (ADR-0049).
//!
//! A policy names one semantic of a standard operation that IEC 61131-3
//! leaves to the implementer, and the deterministic alternatives IronPLC
//! offers for it. The compiler selects an alternative from its options and
//! emits the encoding that carries it; the VM dispatches on what it decodes
//! and holds no policy state.
//!
//! The enums live in this crate rather than with the compiler options because
//! an alternative is an encoding commitment: its discriminant is the offset of
//! its func_id within the policy's block (see `builtin::str_to_num`,
//! `builtin::bcd` and `builtin::shr`), or it names the `FB_CALL` type id that carries it (see
//! `fb_type::f_trig`). The parser, codegen and VM all share this one
//! definition.

/// A behavior policy: a fixed, ordered set of alternatives.
///
/// The order is the encoding order. Alternative `i` of a policy occupies
/// offset `i` in the func_id block for the operation it governs, and the
/// first alternative (offset 0) is the default -- the standard's result, or
/// a trap where the standard says "error" (ADR-0049 rule 4).
pub trait BehaviorPolicy: Copy + Default + Eq + core::fmt::Debug + 'static {
    /// Every alternative, in encoding order.
    const ALL: &'static [Self];

    /// The CLI name of every alternative, parallel to [`ALL`](Self::ALL).
    const NAMES: &'static [&'static str];

    /// The alternative's offset in its func_id block.
    fn index(self) -> u16;

    /// The CLI name of this alternative (as accepted by `--policy-*` flags
    /// and the option maps of the LSP and MCP servers).
    fn cli_name(self) -> &'static str {
        Self::NAMES[self.index() as usize]
    }

    /// One-line description of this alternative.
    fn description(self) -> &'static str;

    /// The alternative with the given CLI name, or `None`.
    fn from_cli_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .zip(Self::NAMES)
            .find(|(_, candidate)| **candidate == name)
            .map(|(alt, _)| *alt)
    }

    /// The alternative at encoding offset `index`, or `None` when the offset
    /// is past the last alternative.
    fn from_index(index: u16) -> Option<Self> {
        Self::ALL.get(index as usize).copied()
    }
}

/// What `STRING_TO_<numeric>` treats as convertible when the text carries
/// characters that are not part of a numeric literal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u16)]
pub enum StringToNumNonNumeric {
    /// After trimming surrounding whitespace, the whole text must be a valid
    /// literal of the target type. Anything else is a failure. The strict
    /// default; also what RuSTy does.
    #[default]
    Reject = 0,
    /// After trimming leading whitespace, the longest leading run that is a
    /// valid literal is converted and the rest is ignored. No leading literal
    /// is a failure. CODESYS and TwinCAT (observed).
    IgnoreTrailing = 1,
    /// Leading characters that cannot start a literal are skipped, then as
    /// [`IgnoreTrailing`](Self::IgnoreTrailing). No literal anywhere is a
    /// failure. Rockwell Logix `STOD` (documented).
    IgnoreSurrounding = 2,
}

impl BehaviorPolicy for StringToNumNonNumeric {
    const ALL: &'static [Self] = &[Self::Reject, Self::IgnoreTrailing, Self::IgnoreSurrounding];
    const NAMES: &'static [&'static str] = &["reject", "ignore-trailing", "ignore-surrounding"];

    fn index(self) -> u16 {
        self as u16
    }

    fn description(self) -> &'static str {
        match self {
            Self::Reject => "the whole string (less surrounding whitespace) must be a literal",
            Self::IgnoreTrailing => "convert the leading literal and ignore what follows it",
            Self::IgnoreSurrounding => "skip to the first literal, convert it, ignore the rest",
        }
    }
}

/// What `STRING_TO_<numeric>` does when the text is not convertible: not a
/// literal under the selected [`StringToNumNonNumeric`], or a literal whose
/// value does not fit the target type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u16)]
pub enum StringToNumFailure {
    /// Trap `V4006 StringNotConvertible` with the offending value. The strict
    /// default (ADR-0049 rule 4).
    #[default]
    Trap = 0,
    /// Produce the target type's zero and continue. CODESYS, TwinCAT, RuSTy.
    Zero = 1,
}

impl BehaviorPolicy for StringToNumFailure {
    const ALL: &'static [Self] = &[Self::Trap, Self::Zero];
    const NAMES: &'static [&'static str] = &["trap", "zero"];

    fn index(self) -> u16 {
        self as u16
    }

    fn description(self) -> &'static str {
        match self {
            Self::Trap => "halt with runtime error V4006 naming the offending string",
            Self::Zero => "produce zero and continue",
        }
    }
}

/// Whether `F_TRIG` reports a falling edge on its first execution when `CLK`
/// is `FALSE`.
///
/// IEC 61131-3 Edition 2 and Edition 3 (table 45) declare `F_TRIG` with a
/// memory `M` that starts `FALSE`, so the first execution with `CLK` `FALSE`
/// is an edge: the block behaves as though `CLK` had been `TRUE` before it.
/// Edition 1 started `M` at `TRUE`, so the block behaves as though `CLK` had
/// been `FALSE`, and some runtimes still do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u16)]
pub enum FTrigFirstCall {
    /// `Q` is `TRUE` after the first execution with `CLK` `FALSE`. The
    /// standard default (Edition 2 and 3).
    #[default]
    Edge = 0,
    /// `Q` stays `FALSE` until `CLK` has been `TRUE` and then `FALSE`.
    /// Edition 1; CODESYS and TwinCAT as their documentation describes their
    /// Standard library; RuSTy.
    NoEdge = 1,
}

impl BehaviorPolicy for FTrigFirstCall {
    const ALL: &'static [Self] = &[Self::Edge, Self::NoEdge];
    const NAMES: &'static [&'static str] = &["edge", "no-edge"];

    fn index(self) -> u16 {
        self as u16
    }

    fn description(self) -> &'static str {
        match self {
            Self::Edge => "the first call with CLK FALSE is a falling edge (Q TRUE)",
            Self::NoEdge => "no edge until CLK has been TRUE (Q FALSE on the first call)",
        }
    }
}

/// What `BCD_TO_INT` and the typed `*_BCD_TO_**` conversions do when a
/// nibble of the bit string is above 9, so the string is not BCD.
///
/// IEC 61131-3 does not define the result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u16)]
pub enum BcdInvalidDigit {
    /// Trap `V4008 BcdInvalidDigit` with the bit string. The strict default
    /// (ADR-0049 rule 4); also truST (observed,
    /// `stdlib_conversion_decisions.rs`).
    #[default]
    Trap = 0,
    /// Produce zero and continue. matiec (observed, `lib/C/iec_std_lib.h`,
    /// which also sets `ENO` `FALSE`); the Open Industry Project
    /// (documented, for its unsigned decoders).
    Zero = 1,
    /// Count each nibble at its own value, so `16#1A` is `1 * 10 + 10`, 20.
    /// 4diac FORTE (observed, `func_BCD_TO.h`).
    DigitValue = 2,
}

impl BehaviorPolicy for BcdInvalidDigit {
    const ALL: &'static [Self] = &[Self::Trap, Self::Zero, Self::DigitValue];
    const NAMES: &'static [&'static str] = &["trap", "zero", "digit-value"];

    fn index(self) -> u16 {
        self as u16
    }

    fn description(self) -> &'static str {
        match self {
            Self::Trap => "halt with runtime error V4008 naming the bit string",
            Self::Zero => "produce zero and continue",
            Self::DigitValue => "count each nibble at its value (16#1A is 20)",
        }
    }
}

/// What `INT_TO_BCD` and the typed `**_TO_BCD_*` conversions do when the
/// value has more decimal digits than the bit string holds, or is negative.
///
/// IEC 61131-3 does not define the result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u16)]
pub enum BcdOverflow {
    /// Trap `V4009 BcdOverflow` with the value. The strict default
    /// (ADR-0049 rule 4); also truST (observed,
    /// `stdlib_conversion_decisions.rs`).
    #[default]
    Trap = 0,
    /// Keep the low digits that fit, so 123 to a `BYTE` is `16#23`. A
    /// negative value is first read as unsigned at its own width. matiec
    /// (observed, `lib/C/iec_std_lib.h`) and 4diac FORTE (observed,
    /// `func_TO_BCD.h`); the Open Industry Project (documented, for its
    /// unsigned encoders).
    LowDigits = 1,
}

impl BehaviorPolicy for BcdOverflow {
    const ALL: &'static [Self] = &[Self::Trap, Self::LowDigits];
    const NAMES: &'static [&'static str] = &["trap", "low-digits"];

    fn index(self) -> u16 {
        self as u16
    }

    fn description(self) -> &'static str {
        match self {
            Self::Trap => "halt with runtime error V4009 naming the value",
            Self::LowDigits => "keep the low digits that fit (123 to a BYTE is 16#23)",
        }
    }
}

/// What an `EN` input and an `ENO` output that a function block declares do.
///
/// IEC 61131-3 lets a function block declare them and gives them a meaning
/// (Edition 2, 2.5.2.1a). Unlike the policies above, this one selects no
/// func_id or type id: lowering writes the alternative into the block's body,
/// so its offsets only order the alternatives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u16)]
pub enum EnEno {
    /// When `EN` is `FALSE` the body does not run and `ENO` is `FALSE`;
    /// otherwise `ENO` is `TRUE` and the body runs. The standard (Edition 2,
    /// 2.5.2.1a); also matiec and truST (observed).
    #[default]
    ExecutionControl = 0,
    /// `EN` and `ENO` are variables like any other: the body runs whatever
    /// `EN` is, and `ENO` holds what the body assigns it. RuSTy and TwinCAT
    /// (observed).
    Ordinary = 1,
}

impl BehaviorPolicy for EnEno {
    const ALL: &'static [Self] = &[Self::ExecutionControl, Self::Ordinary];
    const NAMES: &'static [&'static str] = &["execution-control", "ordinary"];

    fn index(self) -> u16 {
        self as u16
    }

    fn description(self) -> &'static str {
        match self {
            Self::ExecutionControl => {
                "the body runs only while EN is TRUE, and ENO says whether it ran"
            }
            Self::Ordinary => "EN and ENO are variables like any other",
        }
    }
}

/// What `SHR` of a negative integer does.
///
/// Shifting an integer is a vendor extension (ADR-0082). CODESYS documents
/// the result for a negative one as depending on the processor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u16)]
pub enum ShrNegative {
    /// Trap `V4011 NegativeShiftRight`. The strict default (ADR-0049 rule 5).
    #[default]
    Trap = 0,
    /// Fill the vacated positions with the sign bit, so `SHR(-8, 1)` is -4.
    /// The OSCAT library, written for CODESYS and TwinCAT and ported to
    /// RuSTy, depends on it.
    SignFill = 1,
}

impl BehaviorPolicy for ShrNegative {
    const ALL: &'static [Self] = &[Self::Trap, Self::SignFill];
    const NAMES: &'static [&'static str] = &["trap", "sign-fill"];

    fn index(self) -> u16 {
        self as u16
    }

    fn description(self) -> &'static str {
        match self {
            Self::Trap => "halt with runtime error V4011",
            Self::SignFill => "fill with the sign bit (SHR(-8, 1) is -4)",
        }
    }
}

/// What a bare name means when the project and a library it references each
/// declare a global variable of that name.
///
/// This arises only when one of the two is in a named global variable list,
/// a vendor extension. Like [`EnEno`], it selects no func_id or type id: the
/// analyzer decides which variable the name is, so its offsets only order the
/// alternatives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u16)]
pub enum LibraryGlobalConflict {
    /// The name is ambiguous, which is an error where it is used. The strict
    /// default: IEC 61131-3 does not say which variable the name is.
    #[default]
    Ambiguous = 0,
    /// The declaration of the project that the reference is in is the one
    /// the name means. CODESYS and TwinCAT (documented).
    ProjectFirst = 1,
}

impl BehaviorPolicy for LibraryGlobalConflict {
    const ALL: &'static [Self] = &[Self::Ambiguous, Self::ProjectFirst];
    const NAMES: &'static [&'static str] = &["ambiguous", "project-first"];

    fn index(self) -> u16 {
        self as u16
    }

    fn description(self) -> &'static str {
        match self {
            Self::Ambiguous => "the name is ambiguous, which is an error",
            Self::ProjectFirst => "the name is the project's variable, not the library's",
        }
    }
}

/// Whether an `LTIME`, a 64-bit count of nanoseconds, is signed
/// (ADR-0087).
///
/// IEC 61131-3 leaves the representation of a duration to the implementer.
/// Unlike the policies that select a func_id, this one is a property of a
/// type that analysis applies (ADR-0049 rule 7): the debug type tag of each
/// `LTIME` variable says which alternative it was compiled under, so its
/// offsets only order the alternatives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u16)]
pub enum LtimeStorage {
    /// A signed count of nanoseconds, about ±292 years. IEC 61131-3
    /// Edition 3 and Siemens S7.
    #[default]
    SignedNanoseconds = 0,
    /// An unsigned count of nanoseconds, 0 to 2^64 - 1 ns, about 584 years.
    /// TwinCAT (observed); CODESYS assumed as TwinCAT.
    UnsignedNanoseconds = 1,
}

impl BehaviorPolicy for LtimeStorage {
    const ALL: &'static [Self] = &[Self::SignedNanoseconds, Self::UnsignedNanoseconds];
    const NAMES: &'static [&'static str] = &["signed-ns", "unsigned-ns"];

    fn index(self) -> u16 {
        self as u16
    }

    fn description(self) -> &'static str {
        match self {
            Self::SignedNanoseconds => "a signed 64-bit count of nanoseconds (about ±292 years)",
            Self::UnsignedNanoseconds => {
                "an unsigned 64-bit count of nanoseconds (0 to about 584 years)"
            }
        }
    }
}

/// Whether a `TIME`, a 32-bit count of milliseconds, is signed
/// (ADR-0088).
///
/// IEC 61131-3 leaves the representation of a duration to the implementer.
/// Like [`LtimeStorage`], this is a property of a type that analysis applies
/// (ADR-0049 rule 7). The debug type tag of each `TIME` variable, and the
/// `FB_CALL` type id of each timer, say which alternative it was compiled
/// under.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u16)]
pub enum TimeStorage {
    /// A signed count of milliseconds, about ±24.8 days. Siemens S7.
    #[default]
    SignedMilliseconds = 0,
    /// An unsigned count of milliseconds, 0 to 2^32 - 1 ms, about 49.7 days.
    /// TwinCAT (documented maximum `T#49D17H2M47S295MS`); CODESYS assumed as
    /// TwinCAT.
    UnsignedMilliseconds = 1,
}

impl BehaviorPolicy for TimeStorage {
    const ALL: &'static [Self] = &[Self::SignedMilliseconds, Self::UnsignedMilliseconds];
    const NAMES: &'static [&'static str] = &["signed-ms", "unsigned-ms"];

    fn index(self) -> u16 {
        self as u16
    }

    fn description(self) -> &'static str {
        match self {
            Self::SignedMilliseconds => "a signed 32-bit count of milliseconds (about ±24.8 days)",
            Self::UnsignedMilliseconds => {
                "an unsigned 32-bit count of milliseconds (0 to about 49.7 days)"
            }
        }
    }
}

macro_rules! impl_policy_text {
    ($($ty:ident),*) => {
        $(
            impl core::fmt::Display for $ty {
                fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                    // `pad` so a caller's `{:<20}` width applies.
                    f.pad(self.cli_name())
                }
            }

            impl core::str::FromStr for $ty {
                type Err = UnknownAlternative;

                fn from_str(s: &str) -> Result<Self, Self::Err> {
                    Self::from_cli_name(s).ok_or(UnknownAlternative)
                }
            }
        )*
    };
}

impl_policy_text!(
    StringToNumNonNumeric,
    StringToNumFailure,
    FTrigFirstCall,
    BcdInvalidDigit,
    BcdOverflow,
    EnEno,
    ShrNegative,
    LibraryGlobalConflict,
    LtimeStorage,
    TimeStorage
);

/// The text named no alternative of the policy it was parsed against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownAlternative;

impl core::fmt::Display for UnknownAlternative {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("unknown policy alternative")
    }
}

#[cfg(feature = "std")]
impl std::error::Error for UnknownAlternative {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::format;

    #[test]
    fn index_when_each_alternative_then_matches_position_in_all() {
        for (position, alt) in StringToNumNonNumeric::ALL.iter().enumerate() {
            assert_eq!(alt.index() as usize, position);
        }
        for (position, alt) in StringToNumFailure::ALL.iter().enumerate() {
            assert_eq!(alt.index() as usize, position);
        }
        for (position, alt) in FTrigFirstCall::ALL.iter().enumerate() {
            assert_eq!(alt.index() as usize, position);
        }
        for (position, alt) in BcdInvalidDigit::ALL.iter().enumerate() {
            assert_eq!(alt.index() as usize, position);
        }
        for (position, alt) in BcdOverflow::ALL.iter().enumerate() {
            assert_eq!(alt.index() as usize, position);
        }
        for (position, alt) in EnEno::ALL.iter().enumerate() {
            assert_eq!(alt.index() as usize, position);
        }
        for (position, alt) in ShrNegative::ALL.iter().enumerate() {
            assert_eq!(alt.index() as usize, position);
        }
        for (position, alt) in LibraryGlobalConflict::ALL.iter().enumerate() {
            assert_eq!(alt.index() as usize, position);
        }
        for (position, alt) in LtimeStorage::ALL.iter().enumerate() {
            assert_eq!(alt.index() as usize, position);
        }
        for (position, alt) in TimeStorage::ALL.iter().enumerate() {
            assert_eq!(alt.index() as usize, position);
        }
    }

    #[test]
    fn default_when_each_policy_then_is_first_alternative() {
        assert_eq!(
            StringToNumNonNumeric::default(),
            StringToNumNonNumeric::ALL[0]
        );
        assert_eq!(StringToNumFailure::default(), StringToNumFailure::ALL[0]);
        assert_eq!(FTrigFirstCall::default(), FTrigFirstCall::ALL[0]);
        assert_eq!(BcdInvalidDigit::default(), BcdInvalidDigit::ALL[0]);
        assert_eq!(BcdOverflow::default(), BcdOverflow::ALL[0]);
        assert_eq!(EnEno::default(), EnEno::ALL[0]);
        assert_eq!(ShrNegative::default(), ShrNegative::ALL[0]);
        assert_eq!(
            LibraryGlobalConflict::default(),
            LibraryGlobalConflict::ALL[0]
        );
        assert_eq!(LtimeStorage::default(), LtimeStorage::ALL[0]);
        assert_eq!(TimeStorage::default(), TimeStorage::ALL[0]);
    }

    #[test]
    fn cli_name_when_round_tripped_through_from_cli_name_then_same_alternative() {
        for alt in StringToNumNonNumeric::ALL {
            assert_eq!(
                StringToNumNonNumeric::from_cli_name(alt.cli_name()),
                Some(*alt)
            );
        }
        for alt in StringToNumFailure::ALL {
            assert_eq!(
                StringToNumFailure::from_cli_name(alt.cli_name()),
                Some(*alt)
            );
        }
        for alt in FTrigFirstCall::ALL {
            assert_eq!(FTrigFirstCall::from_cli_name(alt.cli_name()), Some(*alt));
        }
        for alt in BcdInvalidDigit::ALL {
            assert_eq!(BcdInvalidDigit::from_cli_name(alt.cli_name()), Some(*alt));
        }
        for alt in BcdOverflow::ALL {
            assert_eq!(BcdOverflow::from_cli_name(alt.cli_name()), Some(*alt));
        }
        for alt in EnEno::ALL {
            assert_eq!(EnEno::from_cli_name(alt.cli_name()), Some(*alt));
        }
        for alt in ShrNegative::ALL {
            assert_eq!(ShrNegative::from_cli_name(alt.cli_name()), Some(*alt));
        }
        for alt in LibraryGlobalConflict::ALL {
            assert_eq!(
                LibraryGlobalConflict::from_cli_name(alt.cli_name()),
                Some(*alt)
            );
        }
        for alt in LtimeStorage::ALL {
            assert_eq!(LtimeStorage::from_cli_name(alt.cli_name()), Some(*alt));
        }
        for alt in TimeStorage::ALL {
            assert_eq!(TimeStorage::from_cli_name(alt.cli_name()), Some(*alt));
        }
    }

    #[test]
    fn from_cli_name_when_unknown_then_none() {
        assert_eq!(StringToNumNonNumeric::from_cli_name("wrap"), None);
        assert_eq!(StringToNumFailure::from_cli_name("flag"), None);
    }

    #[test]
    fn from_str_when_known_then_ok_and_display_matches() {
        let alt: StringToNumNonNumeric = "ignore-trailing".parse().unwrap();
        assert_eq!(alt, StringToNumNonNumeric::IgnoreTrailing);
        assert_eq!(format!("{alt}"), "ignore-trailing");
        assert_eq!(format!("{:<8}|", StringToNumFailure::Zero), "zero    |");
    }

    #[test]
    fn from_str_when_unknown_then_err() {
        assert_eq!(
            "nonsense".parse::<StringToNumFailure>(),
            Err(UnknownAlternative)
        );
    }

    #[test]
    fn from_index_when_past_last_alternative_then_none() {
        assert_eq!(StringToNumNonNumeric::from_index(3), None);
        assert_eq!(StringToNumFailure::from_index(2), None);
        assert_eq!(
            StringToNumFailure::from_index(1),
            Some(StringToNumFailure::Zero)
        );
    }

    #[test]
    fn description_when_each_alternative_then_non_empty() {
        for alt in StringToNumNonNumeric::ALL {
            assert!(!alt.description().is_empty());
        }
        for alt in StringToNumFailure::ALL {
            assert!(!alt.description().is_empty());
        }
        for alt in FTrigFirstCall::ALL {
            assert!(!alt.description().is_empty());
        }
        for alt in BcdInvalidDigit::ALL {
            assert!(!alt.description().is_empty());
        }
        for alt in BcdOverflow::ALL {
            assert!(!alt.description().is_empty());
        }
        for alt in EnEno::ALL {
            assert!(!alt.description().is_empty());
        }
        for alt in ShrNegative::ALL {
            assert!(!alt.description().is_empty());
        }
        for alt in LibraryGlobalConflict::ALL {
            assert!(!alt.description().is_empty());
        }
        for alt in LtimeStorage::ALL {
            assert!(!alt.description().is_empty());
        }
        for alt in TimeStorage::ALL {
            assert!(!alt.description().is_empty());
        }
    }
}
