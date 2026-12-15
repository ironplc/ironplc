//! End-to-end tests for the equal-width cross-family conversion
//! (`--allow-cross-family-conversion`, ADR-0031): a bit string and the
//! unsigned integer of its width share a slot, so a value stored from one to
//! the other keeps its bits, in both directions and wherever it is stored.

use ironplc_parser::options::{CompilerOptions, Dialect};
use spec_test_macro::spec_test;

use crate::common::assert_run_with;

#[spec_test(REQ_IC_codegen_027)]
#[test]
fn end_to_end_when_unsigned_integer_and_bit_string_of_its_width_assigned_then_keeps_bits() {
    assert_run_with(
        "TYPE TS : STRUCT wYear : WORD; END_STRUCT; END_TYPE
         FUNCTION echo_word : WORD
         VAR_INPUT x : WORD; END_VAR
           echo_word := x;
         END_FUNCTION
         PROGRAM main
         VAR
           b : BYTE := 16#FF; us : USINT := 255;
           w : WORD := 16#FFFF; u : UINT := 65535;
           dw : DWORD := 16#FFFFFFFF; ud : UDINT := 4294967295;
           lw : LWORD := 16#FFFFFFFFFFFFFFFF; ul : ULINT := 18446744073709551615;
           t : TS;
           usFromByte : USINT; byteFromUs : BYTE;
           uFromWord : UINT; wordFromU : WORD;
           udFromDword : UDINT; dwordFromUd : DWORD;
           ulFromLword : ULINT; lwordFromUl : LWORD;
           fieldFromU : WORD; argFromU : WORD;
         END_VAR
           usFromByte := b; byteFromUs := us;
           uFromWord := w; wordFromU := u;
           udFromDword := dw; dwordFromUd := ud;
           ulFromLword := lw; lwordFromUl := ul;
           t.wYear := u; fieldFromU := t.wYear;
           argFromU := echo_word(u);
         END_PROGRAM",
        &CompilerOptions::from_dialect(Dialect::TwinCat),
        &[
            ("usFromByte", 255u64),
            ("byteFromUs", 0xFF),
            ("uFromWord", 65535),
            ("wordFromU", 0xFFFF),
            ("udFromDword", 4294967295),
            ("dwordFromUd", 0xFFFF_FFFF),
            ("ulFromLword", u64::MAX),
            ("lwordFromUl", u64::MAX),
            ("fieldFromU", 0xFFFF),
            ("argFromU", 0xFFFF),
        ],
    );
}
