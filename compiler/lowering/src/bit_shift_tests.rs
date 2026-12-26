//! Tests of lowering a shift or rotate of an integer
//! (specs/design/bit-shift-operands.md). One of a bit string is in
//! `call_tests.rs`.

use spec_test_macro::spec_test;

use crate::test_support::lower;

/// REQ-BS-lowering-001: a signed integer is shifted as the bit string of its
/// width and read back as the signed one, and only a type narrower than its
/// operation width is narrowed.
#[spec_test(REQ_BS_lowering_001)]
fn lower_statement_when_signed_integer_shifted_then_converted_there_and_back() {
    let outcome = lower(
        "PROGRAM main VAR s : SINT; i : INT; d : DINT; l : LINT; END_VAR
            i := SHL(i, 1);
            s := ROL(s, 1);
            d := ROR(d, 1);
            l := SHL(l, 1);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f1 (truncate 16 (convert i32s (call shl_u32 i32u \
             (convert i32u (read i32s v0^.f1)) (const i32s 1))))",
            "assign v0^.f0 (truncate 8 (convert i32s (call rol_u8 i32u \
             (convert i32u (read i32s v0^.f0)) (const i32s 1))))",
            "assign v0^.f2 (convert i32s (call ror_u32 i32u \
             (convert i32u (read i32s v0^.f2)) (const i32s 1)))",
            "assign v0^.f3 (convert i64s (call shl_u64 i64u \
             (convert i64u (read i64s v0^.f3)) (const i64s 1)))",
        ]
    );
}

/// REQ-BS-lowering-001: `SHR` of a signed integer is an intrinsic of its own,
/// and one of an unsigned integer is that of the bit string of its width. The
/// text form does not print the policy the intrinsic carries, which
/// `codegen`'s REQ-BP-codegen-006 covers.
#[spec_test(REQ_BS_lowering_001)]
fn lower_statement_when_integer_shifted_right_then_intrinsic_by_signedness() {
    let outcome = lower(
        "PROGRAM main VAR d : DINT; l : LINT; u : UDINT; END_VAR
            d := SHR(d, 1);
            l := SHR(l, 1);
            u := SHR(u, 1);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f0 (call shr_i32 i32s (read i32s v0^.f0) (const i32s 1))",
            "assign v0^.f1 (call shr_i64 i64s (read i64s v0^.f1) (const i64s 1))",
            "assign v0^.f2 (call shr_u32 i32u (read i32u v0^.f2) (const i32s 1))",
        ]
    );
}
