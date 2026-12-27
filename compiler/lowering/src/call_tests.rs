//! Tests of lowering calls of standard functions, and the bit and partial
//! reads that use them.
//!
//! Each test that checks a requirement of `specs/design/lowered-program.md`
//! names it.

use crate::test_support::lower;

/// REQ-LOW-lowering-147: a shift or rotate is the intrinsic for its function
/// at the type of the value shifted, a rotate of a `BYTE` or `WORD` keeping
/// its own width.
#[test]
fn lower_statement_when_shift_or_rotate_then_intrinsic_call() {
    let outcome = lower(
        "PROGRAM main VAR b : BYTE; w : WORD; d : DWORD; l : LWORD; n : DINT; END_VAR
            d := SHL(d, n);
            l := SHR(l, 3);
            b := ROL(b, 1);
            w := ROR(w, n);
            l := ROL(l, 2);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f2 (call shl_u32 i32u (read i32u v0^.f2) (read i32s v0^.f4))",
            "assign v0^.f3 (call shr_u64 i64u (read i64u v0^.f3) (const i64s 3))",
            "assign v0^.f0 (truncate 8 (call rol_u8 i32u (read i32u v0^.f0) (const i32s 1)))",
            "assign v0^.f1 (truncate 16 (call ror_u16 i32u (read i32u v0^.f1) (read i32s v0^.f4)))",
            "assign v0^.f3 (call rol_u64 i64u (read i64u v0^.f3) (const i64s 2))",
        ]
    );
}

/// `SHL` of a `BYTE` or `WORD` drops the bits it moves above the width, so
/// its result is narrowed back to the width at once, before a `SHR` or a store
/// to a wider place sees it.
#[test]
fn lower_statement_when_shl_of_narrow_bit_string_then_truncated() {
    let outcome = lower(
        "PROGRAM main VAR b : BYTE; w : WORD; d : DWORD; END_VAR
            b := SHR(SHL(b, 7), 4);
            d := SHL(w, 12);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f0 (truncate 8 (call shr_u32 i32u (truncate 8 (call shl_u32 i32u \
             (read i32u v0^.f0) (const i32s 7))) (const i32s 4)))",
            "assign v0^.f2 (truncate 16 (call shl_u32 i32u (read i32u v0^.f1) (const i32s 12)))",
        ]
    );
}

/// REQ-LOW-lowering-100: a bit or partial read is the same shift and mask
/// over a read of its base, whatever the base's shape; a bit is compared
/// with zero.
#[test]
fn lower_statement_when_bit_or_partial_read_then_shift_and_mask() {
    let outcome = lower(
        "PROGRAM main VAR w : WORD; a : ARRAY[0..3] OF WORD; i : DINT; x : BOOL; b : BYTE;
             n : INT; l : LWORD; END_VAR
            x := w.3;
            x := a[i].3;
            b := w.%B1;
            x := n.15;
            b := l.%B7;
            x := w.0;
         END_PROGRAM",
        "main",
    );
    let bit = |read: &str, shift: u8| {
        format!(
            "assign v0^.f3 (ne (bit_and i32u (call shr_u32 i32u {read} (const i32s {shift})) \
             (const i32u 1)) (const i32u 0))"
        )
    };
    assert_eq!(
        outcome.statements,
        [
            bit("(read i32u v0^.f0)", 3),
            bit("(read i32u v0^.f1[(read i32s v0^.f2)])", 3),
            "assign v0^.f4 (truncate 8 (bit_and i32u (call shr_u32 i32u (read i32u v0^.f0) \
             (const i32s 8)) (const i32u 255)))"
                .to_string(),
            bit("(convert i32u (read i32s v0^.f5))", 15),
            "assign v0^.f4 (truncate 8 (convert i32u (bit_and i64u (call shr_u64 i64u \
             (read i64u v0^.f6) (const i64s 56)) (const i64u 255))))"
                .to_string(),
            "assign v0^.f3 (ne (bit_and i32u (read i32u v0^.f0) (const i32u 1)) (const i32u 0))"
                .to_string(),
        ]
    );
}

/// The bits of a bit selection, `d.%B1.3`, are selected from the inner
/// selection's value.
#[test]
fn lower_statement_when_bits_of_bits_read_then_selected_twice() {
    let outcome = lower(
        "PROGRAM main VAR d : DWORD; x : BOOL; END_VAR
            x := d.%B1.3;
         END_PROGRAM",
        "main",
    );
    let byte = "(bit_and i32u (call shr_u32 i32u (read i32u v0^.f0) (const i32s 8)) \
                (const i32u 255))";
    assert_eq!(
        outcome.statements,
        [format!(
            "assign v0^.f1 (ne (bit_and i32u (call shr_u32 i32u {byte} (const i32s 3)) \
             (const i32u 1)) (const i32u 0))"
        )]
    );
}

/// REQ-LOW-lowering-094: an unsigned shift count is converted to its
/// parameter's type, the conversion the analyzer records for it.
#[test]
fn lower_statement_when_unsigned_shift_count_then_converted_to_parameter_type() {
    let outcome = lower(
        "PROGRAM main VAR d : DWORD; l : LWORD; u : UDINT; ul : ULINT; END_VAR
            d := SHL(d, u);
            l := SHR(l, ul);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f0 (call shl_u32 i32u (read i32u v0^.f0) (convert i32s (read i32u v0^.f2)))",
            "assign v0^.f1 (call shr_u64 i64u (read i64u v0^.f1) (convert i64s (read i64u v0^.f3)))",
        ]
    );
}

/// A read of bits of an element reached through a reference is the shift
/// and mask over a read of the element, a `Deref` then an `Index`
/// (REQ-LOW-lowering-100).
#[test]
fn lower_statement_when_bits_of_element_through_reference_read_then_shift_and_mask() {
    let outcome = lower(
        "PROGRAM main VAR x : BOOL; p : REF_TO ARRAY[0..1] OF DWORD; END_VAR
            x := p^[1].3;
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        ["assign v0^.f0 (ne (bit_and i32u (call shr_u32 i32u \
          (read i32u v0^.f1^[(const i32s 1)]) (const i32s 3)) (const i32u 1)) (const i32u 0))"]
    );
}

/// Bits of the whole of what a reference refers to, `p^.3`, are not lowered
/// yet.
#[test]
fn lower_statement_when_bits_read_through_reference_then_unsupported() {
    let outcome = lower(
        "PROGRAM main VAR x : BOOL; p : REF_TO WORD; END_VAR
            x := p^.3;
         END_PROGRAM",
        "main",
    );
    assert_eq!(outcome.statements, ["unsupported"]);
}

/// REQ-LOW-lowering-101: an operator and its function form lower to the same
/// expression, and an extensible form folds its inputs from the left. `**`
/// is the standard function `EXPT`.
#[test]
fn lower_statement_when_operator_function_form_then_same_as_operator() {
    let pairs = [
        ("r := ADD(a, b);", "r := a + b;"),
        ("r := ADD(a, b, c);", "r := a + b + c;"),
        ("r := SUB(a, b);", "r := a - b;"),
        ("r := MUL(a, b, c);", "r := a * b * c;"),
        ("r := DIV(a, b);", "r := a / b;"),
        ("r := MOD(a, b);", "r := a MOD b;"),
        ("x := GT(a, b);", "x := a > b;"),
        ("x := LE(a, b);", "x := a <= b;"),
        ("x := AND(x, y, z);", "x := x AND y AND z;"),
        ("w := OR(w, v);", "w := w OR v;"),
        ("w := XOR(w, v);", "w := w XOR v;"),
        ("x := NOT(x);", "x := NOT x;"),
        ("w := NOT(w);", "w := NOT w;"),
        ("r := MOVE(a);", "r := a;"),
        ("r := EXPT(a, b);", "r := a ** b;"),
    ];
    for (form, operator) in pairs {
        let outcome = lower(
            &format!(
                "PROGRAM main VAR a : DINT; b : DINT; c : DINT; r : DINT;
                     x : BOOL; y : BOOL; z : BOOL; w : WORD; v : WORD; END_VAR
                    {form}
                    {operator}
                 END_PROGRAM"
            ),
            "main",
        );
        assert_ne!(outcome.statements[0], "unsupported", "{form}");
        assert_eq!(outcome.statements[0], outcome.statements[1], "{form}");
    }
}

/// REQ-LOW-lowering-147: `ABS` is the intrinsic for its function at the
/// signed integer or real type it computes at, `EXPT` at the signed or
/// unsigned integer or real type, as are the real functions of two inputs.
/// The exponent of a real is converted to it.
#[test]
fn lower_statement_when_numeric_function_then_intrinsic_call() {
    let outcome = lower(
        "PROGRAM main VAR i : INT; d : DINT; l : LINT; r : REAL; x : LREAL; u : UDINT;
             ul : ULINT; END_VAR
            i := ABS(i);
            l := ABS(l);
            x := ABS(x);
            d := EXPT(d, 2);
            u := EXPT(u, u);
            ul := ul ** ul;
            r := EXPT(r, d);
            r := ATAN2(r, r);
            x := __MOD(x, x);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f0 (truncate 16 (call abs_i32 i32s (read i32s v0^.f0)))",
            "assign v0^.f2 (call abs_i64 i64s (read i64s v0^.f2))",
            "assign v0^.f4 (call abs_f64 f64 (read f64 v0^.f4))",
            "assign v0^.f1 (call expt_i32 i32s (read i32s v0^.f1) (const i32s 2))",
            "assign v0^.f5 (call expt_u32 i32u (read i32u v0^.f5) (read i32u v0^.f5))",
            "assign v0^.f6 (call expt_u64 i64u (read i64u v0^.f6) (read i64u v0^.f6))",
            "assign v0^.f3 (call expt_f32 f32 (read f32 v0^.f3) (convert f32 (read i32s v0^.f1)))",
            "assign v0^.f3 (call atan2_f32 f32 (read f32 v0^.f3) (read f32 v0^.f3))",
            "assign v0^.f4 (call mod_f64 f64 (read f64 v0^.f4) (read f64 v0^.f4))",
        ]
    );
}

/// REQ-LOW-lowering-147: a real function of one input is the intrinsic for
/// it at `REAL` and at `LREAL`.
#[test]
fn lower_statement_when_real_function_then_intrinsic_at_its_width() {
    let functions = [
        ("SQRT", "sqrt"),
        ("LN", "ln"),
        ("LOG", "log"),
        ("EXP", "exp"),
        ("SIN", "sin"),
        ("COS", "cos"),
        ("TAN", "tan"),
        ("ASIN", "asin"),
        ("ACOS", "acos"),
        ("ATAN", "atan"),
        ("__TRUNC", "trunc"),
    ];
    for (function, name) in functions {
        let outcome = lower(
            &format!(
                "PROGRAM main VAR r : REAL; x : LREAL; END_VAR
                    r := {function}(r);
                    x := {function}(x);
                 END_PROGRAM"
            ),
            "main",
        );
        assert_eq!(
            outcome.statements,
            [
                format!("assign v0^.f0 (call {name}_f32 f32 (read f32 v0^.f0))"),
                format!("assign v0^.f1 (call {name}_f64 f64 (read f64 v0^.f1))"),
            ],
            "{function}"
        );
    }
}

/// REQ-LOW-lowering-147: a selection function is the intrinsic for its
/// function at the type it computes at, signed, unsigned or real, and `SEL`
/// takes its selector as the `BOOL` it is.
#[test]
fn lower_statement_when_selection_function_then_intrinsic_at_its_type() {
    let types = [
        ("DINT", "i32s", "i32"),
        ("UDINT", "i32u", "u32"),
        ("LINT", "i64s", "i64"),
        ("ULINT", "i64u", "u64"),
        ("REAL", "f32", "f32"),
        ("LREAL", "f64", "f64"),
    ];
    for (declared, ty, suffix) in types {
        let outcome = lower(
            &format!(
                "PROGRAM main VAR a : {declared}; b : {declared}; c : {declared}; g : BOOL; END_VAR
                    a := MIN(a, b);
                    a := MAX(a, b);
                    a := LIMIT(a, b, c);
                    a := SEL(g, b, c);
                 END_PROGRAM"
            ),
            "main",
        );
        let (a, b, c) = (
            format!("(read {ty} v0^.f0)"),
            format!("(read {ty} v0^.f1)"),
            format!("(read {ty} v0^.f2)"),
        );
        assert_eq!(
            outcome.statements,
            [
                format!("assign v0^.f0 (call min_{suffix} {ty} {a} {b})"),
                format!("assign v0^.f0 (call max_{suffix} {ty} {a} {b})"),
                format!("assign v0^.f0 (call limit_{suffix} {ty} {a} {b} {c})"),
                format!("assign v0^.f0 (call sel_{suffix} {ty} (read bool v0^.f3) {b} {c})"),
            ],
            "{declared}"
        );
    }
}

/// REQ-LOW-lowering-206: `MIN` and `MAX` of three or more inputs are their
/// two-input intrinsic folded from the left, at the type the call computes
/// at.
#[test]
fn lower_statement_when_min_max_of_three_inputs_then_folded_from_the_left() {
    let outcome = lower(
        "PROGRAM main VAR a : DINT; b : DINT; c : DINT; d : DINT; END_VAR
            a := MAX(a, b, c);
            a := MIN(a, b, c, d);
         END_PROGRAM",
        "main",
    );
    let (a, b, c, d) = (
        "(read i32s v0^.f0)",
        "(read i32s v0^.f1)",
        "(read i32s v0^.f2)",
        "(read i32s v0^.f3)",
    );
    assert_eq!(
        outcome.statements,
        [
            format!("assign v0^.f0 (call max_i32 i32s (call max_i32 i32s {a} {b}) {c})"),
            format!("assign v0^.f0 (call min_i32 i32s (call min_i32 i32s (call min_i32 i32s {a} {b}) {c}) {d})"),
        ]
    );
}

/// REQ-LOW-lowering-147: `MUX` is the intrinsic for the type it computes at,
/// taking its `DINT` selector and then each of its inputs. A selector of
/// another integer type is the `DINT` the analyzer converted it to.
#[test]
fn lower_statement_when_mux_then_intrinsic_with_each_input() {
    let outcome = lower(
        "PROGRAM main VAR k : INT; d : DINT; u : UDINT; r : LREAL; l : LINT; END_VAR
            d := MUX(k, d, 2);
            u := MUX(k, u, u, u);
            r := MUX(1, r, r);
            d := MUX(l, d, d);
            d := MUX(u, d, d);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f1 (call mux_i32 i32s (read i32s v0^.f0) (read i32s v0^.f1) (const i32s 2))",
            "assign v0^.f2 (call mux_u32 i32u (read i32s v0^.f0) (read i32u v0^.f2) \
             (read i32u v0^.f2) (read i32u v0^.f2))",
            "assign v0^.f3 (call mux_f64 f64 (const i32s 1) (read f64 v0^.f3) (read f64 v0^.f3))",
            "assign v0^.f1 (call mux_i32 i32s (convert i32s (read i64s v0^.f4)) \
             (read i32s v0^.f1) (read i32s v0^.f1))",
            "assign v0^.f1 (call mux_i32 i32s (convert i32s (read i32u v0^.f2)) \
             (read i32s v0^.f1) (read i32s v0^.f1))",
        ]
    );
}

/// An explicit conversion is a `Convert` where the operation type changes,
/// then a `Truncate` where the target's storage narrows. A conversion to
/// `BOOL` is a comparison with zero, and one from a real rounds first
/// (REQ-LOW-lowering-213).
#[test]
fn lower_statement_when_conversion_then_convert_then_truncate() {
    let outcome = lower(
        "PROGRAM main VAR d : DINT; r : REAL; i : INT; l : LINT; u : UDINT; s : SINT;
             x : BOOL; w : WORD; t : TIME; lr : LREAL; END_VAR
            r := DINT_TO_REAL(d);
            i := REAL_TO_INT(r);
            d := LINT_TO_DINT(l);
            u := DINT_TO_UDINT(d);
            s := INT_TO_SINT(i);
            x := WORD_TO_BOOL(w);
            i := BOOL_TO_INT(x);
            d := TIME_TO_DINT(t);
            lr := INT_TO_REAL(i);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f1 (convert f32 (read i32s v0^.f0))",
            "assign v0^.f2 (truncate 16 (convert i32s (call round_even_f32 f32 (read f32 v0^.f1))))",
            "assign v0^.f0 (convert i32s (read i64s v0^.f3))",
            "assign v0^.f4 (convert i32u (read i32s v0^.f0))",
            "assign v0^.f5 (truncate 8 (read i32s v0^.f2))",
            "assign v0^.f6 (ne (read i32u v0^.f7) (const i32u 0))",
            "assign v0^.f2 (truncate 16 (convert i32s (read bool v0^.f6)))",
            "assign v0^.f0 (read i32s v0^.f8)",
            // The `REAL` the conversion returns is widened to the `LREAL`.
            "assign v0^.f9 (convert f64 (convert f32 (read i32s v0^.f2)))",
        ]
    );
}

/// REQ-LOW-lowering-213: an explicit conversion from a real to a type that
/// is not a real rounds the real, half to even, at its own type before it
/// converts: to an unsigned integer, a bit string or a duration as to a
/// signed integer. A conversion between reals does not round.
#[test]
fn lower_statement_when_conversion_from_real_then_round_even_then_convert() {
    let outcome = lower(
        "PROGRAM main VAR r : REAL; lr : LREAL; u : UDINT; w : WORD; t : TIME;
             l : LINT; END_VAR
            u := LREAL_TO_UDINT(lr);
            w := REAL_TO_WORD(r);
            t := LREAL_TO_TIME(lr);
            l := LREAL_TO_LINT(lr);
            lr := REAL_TO_LREAL(r);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f2 (convert i32u (call round_even_f64 f64 (read f64 v0^.f1)))",
            "assign v0^.f3 (truncate 16 (convert i32u (call round_even_f32 f32 (read f32 v0^.f0))))",
            "assign v0^.f4 (convert i32s (call round_even_f64 f64 (read f64 v0^.f1)))",
            "assign v0^.f5 (convert i64s (call round_even_f64 f64 (read f64 v0^.f1)))",
            "assign v0^.f1 (convert f64 (read f32 v0^.f0))",
        ]
    );
}

/// `TRUNC` converts a real to the integer of its context: 64 bits for an
/// `LINT`, and a `DINT` converted on for a `REAL`. Like an arithmetic
/// result, it is narrowed only where it is stored.
#[test]
fn lower_statement_when_trunc_then_convert_to_integer_of_context() {
    let outcome = lower(
        "PROGRAM main VAR d : DINT; r : REAL; i : INT; l : LINT; lr : LREAL; END_VAR
            d := TRUNC(r);
            l := TRUNC(lr);
            r := TRUNC(r);
            i := TRUNC(r);
            d := TRUNC(r) + i;
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f0 (convert i32s (read f32 v0^.f1))",
            "assign v0^.f3 (convert i64s (read f64 v0^.f4))",
            "assign v0^.f1 (convert f32 (convert i32s (read f32 v0^.f1)))",
            "assign v0^.f2 (truncate 16 (convert i32s (read f32 v0^.f1)))",
            "assign v0^.f0 (add i32s (convert i32s (read f32 v0^.f1)) (read i32s v0^.f2))",
        ]
    );
}

/// REQ-LOW-lowering-147: `BCD_TO_INT` is the intrinsic for the width of its
/// bit string, converted to the integer of its context, and `INT_TO_BCD` the
/// intrinsic for the width of its integer, whose bits of that width it takes
/// as an unsigned 64-bit value. An integer literal given to `BCD_TO_INT` is a
/// `DWORD` (REQ-IC-analyzer-118).
#[test]
fn lower_statement_when_bcd_conversion_then_intrinsic_at_its_width() {
    let outcome = lower(
        "PROGRAM main VAR w : WORD; b : BYTE; lw : LWORD; i : INT; us : USINT; d : DWORD;
             di : DINT; l : LINT; END_VAR
            i := BCD_TO_INT(w);
            di := BCD_TO_INT(b);
            l := BCD_TO_INT(lw);
            di := BCD_TO_INT(lw);
            di := BCD_TO_INT(16#12);
            w := INT_TO_BCD(i);
            b := INT_TO_BCD(us);
            lw := INT_TO_BCD(l);
            d := INT_TO_BCD(42);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f3 (truncate 16 (call bcd_to_int_u16 i32s (read i32u v0^.f0)))",
            "assign v0^.f6 (call bcd_to_int_u8 i32s (read i32u v0^.f1))",
            "assign v0^.f7 (call bcd_to_int_u64 i64s (read i64u v0^.f2))",
            "assign v0^.f6 (convert i32s (call bcd_to_int_u64 i64s (read i64u v0^.f2)))",
            "assign v0^.f6 (call bcd_to_int_u32 i32s (const i32u 18))",
            "assign v0^.f0 (truncate 16 (call int_to_bcd_u16 i32u (convert i64u (truncate 16 (convert i32u (read i32s v0^.f3))))))",
            "assign v0^.f1 (truncate 8 (call int_to_bcd_u8 i32u (convert i64u (truncate 8 (read i32u v0^.f4)))))",
            "assign v0^.f2 (call int_to_bcd_u64 i64u (convert i64u (read i64s v0^.f7)))",
            "assign v0^.f5 (call int_to_bcd_u32 i32u (convert i64u (convert i32u (const i32s 42))))",
        ]
    );
}

/// REQ-LOW-lowering-220: a typed BCD conversion is the BCD intrinsic at the
/// width of its bit string: a decode is narrowed to the storage of the
/// unsigned integer its name fixes, and an encode encodes at the width of the
/// bit string its name fixes, not of its input.
#[test]
fn lower_statement_when_typed_bcd_conversion_then_intrinsic_at_bit_string_width() {
    let outcome = lower(
        "PROGRAM main VAR w : WORD; b : BYTE; lw : LWORD; ui : UINT; us : USINT;
             ul : ULINT; END_VAR
            ui := WORD_BCD_TO_UINT(w);
            us := LWORD_BCD_TO_USINT(lw);
            ul := BYTE_BCD_TO_ULINT(b);
            w := UINT_TO_BCD_WORD(ui);
            b := ULINT_TO_BCD_BYTE(ul);
            lw := USINT_TO_BCD_LWORD(us);
            ui := WORD_BCD_TO_UINT(16#1234);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f3 (truncate 16 (convert i32u (call bcd_to_int_u16 i32s (read i32u v0^.f0))))",
            "assign v0^.f4 (truncate 8 (convert i32u (call bcd_to_int_u64 i64s (read i64u v0^.f2))))",
            "assign v0^.f5 (convert i64u (call bcd_to_int_u8 i32s (read i32u v0^.f1)))",
            "assign v0^.f0 (truncate 16 (call int_to_bcd_u16 i32u (convert i64u (truncate 16 (read i32u v0^.f3)))))",
            "assign v0^.f1 (truncate 8 (call int_to_bcd_u8 i32u (read i64u v0^.f5)))",
            "assign v0^.f2 (call int_to_bcd_u64 i64u (convert i64u (truncate 8 (read i32u v0^.f4))))",
            // An integer literal is the `WORD` the function takes.
            "assign v0^.f3 (truncate 16 (convert i32u (call bcd_to_int_u16 i32s (const i32u 4660))))",
        ]
    );
}

/// REQ-LOW-lowering-103: `SIZEOF` is a constant from the language's storage
/// widths, at the integer of its context: a `BOOL` takes a byte, and an
/// array its element's size for each element.
#[test]
fn lower_statement_when_sizeof_then_constant_of_storage_width() {
    let outcome = lower(
        "TYPE MATRIX : ARRAY[1..2, 1..5] OF REAL; END_TYPE
         PROGRAM main VAR arr : ARRAY[0..3] OF INT; m : MATRIX; x : BOOL; t : TIME;
             d : DINT; l : LINT; END_VAR
            d := SIZEOF(arr);
            d := SIZEOF(m);
            d := SIZEOF(x);
            d := SIZEOF(t);
            l := SIZEOF(arr[1]);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f4 (const i32s 8)",
            "assign v0^.f4 (const i32s 40)",
            "assign v0^.f4 (const i32s 1)",
            "assign v0^.f4 (const i32s 4)",
            "assign v0^.f5 (const i64s 2)",
        ]
    );
}

/// REQ-LOW-lowering-103: a string takes one code unit more than its
/// capacity, a byte for a `STRING` and two for a `WSTRING`, and a string
/// declared without one has the default capacity of 254.
#[test]
fn lower_statement_when_sizeof_string_then_capacity_and_terminator() {
    let outcome = lower(
        "TYPE NAME : STRING[20]; END_TYPE
         PROGRAM main VAR s : STRING[10]; w : WSTRING[10]; u : STRING; n : NAME;
             names : ARRAY[1..3] OF STRING[4]; d : DINT; END_VAR
            d := SIZEOF(s);
            d := SIZEOF(w);
            d := SIZEOF(u);
            d := SIZEOF(n);
            d := SIZEOF(names);
            d := SIZEOF(names[2]);
         END_PROGRAM",
        "main",
    );
    let size = |bytes: u32| format!("assign v0^.f5 (const i32s {bytes})");
    assert_eq!(
        outcome.statements,
        [size(11), size(22), size(255), size(21), size(15), size(5)]
    );
}

/// REQ-LOW-lowering-103: an enumeration takes its underlying type's size,
/// an `INT`'s when its declaration names none (REQ-LOW-lowering-190).
#[test]
fn lower_statement_when_sizeof_enumeration_then_underlying_type_size() {
    let outcome = lower(
        "TYPE COLOR : (RED, GREEN); END_TYPE
         TYPE SMALL : (A, B) BYTE; END_TYPE
         TYPE WIDE : (C, D) LWORD; END_TYPE
         PROGRAM main VAR c : COLOR; s : SMALL; w : WIDE; e : (X, Y);
             colors : ARRAY[1..4] OF COLOR; d : DINT; END_VAR
            d := SIZEOF(c);
            d := SIZEOF(s);
            d := SIZEOF(w);
            d := SIZEOF(e);
            d := SIZEOF(colors);
         END_PROGRAM",
        "main",
    );
    let size = |bytes: u32| format!("assign v0^.f5 (const i32s {bytes})");
    assert_eq!(
        outcome.statements,
        [size(2), size(1), size(8), size(2), size(8)]
    );
}

/// REQ-LOW-lowering-103: the size of a type's name is the one the analyzer
/// gives it, which a structure has too.
#[test]
fn lower_statement_when_sizeof_type_name_then_constant_of_its_size() {
    let outcome = lower(
        "TYPE P : STRUCT x : DINT; y : INT; z : INT; END_STRUCT; END_TYPE
         TYPE PS : ARRAY[1..2] OF P; END_TYPE
         PROGRAM main VAR d : DINT; l : LINT; END_VAR
            d := SIZEOF(P);
            l := SIZEOF(PS);
            d := SIZEOF(LREAL);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f0 (const i32s 8)",
            "assign v0^.f1 (const i64s 16)",
            "assign v0^.f0 (const i32s 8)",
        ]
    );
}

/// REQ-LOW-lowering-103: the size of a structure's variable is that of its
/// type's name, padding included, and an array of them takes it for each.
#[test]
fn lower_statement_when_sizeof_structure_then_constant_with_padding() {
    let outcome = lower(
        "TYPE P : STRUCT x : INT; y : DINT; END_STRUCT; END_TYPE
         PROGRAM main VAR p : P; ps : ARRAY[1..2, 0..2] OF P; d : DINT; END_VAR
            d := SIZEOF(p);
            d := SIZEOF(ps);
            d := SIZEOF(ps[1, 2]);
            d := SIZEOF(p.x);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f2 (const i32s 8)",
            "assign v0^.f2 (const i32s 48)",
            "assign v0^.f2 (const i32s 8)",
            "assign v0^.f2 (const i32s 2)",
        ]
    );
}

/// REQ-LOW-lowering-103: a function block has no size.
#[test]
fn lower_statement_when_sizeof_function_block_then_unsupported() {
    let outcome = lower(
        "FUNCTION_BLOCK FB VAR x : DINT; END_VAR x := 1; END_FUNCTION_BLOCK
         PROGRAM main VAR f : FB; d : DINT; END_VAR
            d := SIZEOF(f);
         END_PROGRAM",
        "main",
    );
    assert_eq!(outcome.statements, ["unsupported"]);
}

/// REQ-LOW-lowering-202: `SEL` and `MUX` of `BOOL`s select between the
/// signed 32-bit integers the `BOOL`s convert to, and the integer selected
/// is compared with zero. The selector is lowered as it is.
#[test]
fn lower_statement_when_selection_of_bools_then_integer_selection_compared_with_zero() {
    let outcome = lower(
        "PROGRAM main VAR g : BOOL; x : BOOL; y : BOOL; k : DINT; END_VAR
            x := SEL(g, x, y);
            x := MUX(k, x, y, TRUE);
         END_PROGRAM",
        "main",
    );
    let (x, y) = (
        "(convert i32s (read bool v0^.f1))",
        "(convert i32s (read bool v0^.f2))",
    );
    assert_eq!(
        outcome.statements,
        [
            format!(
                "assign v0^.f1 (ne (call sel_i32 i32s (read bool v0^.f0) {x} {y}) (const i32s 0))"
            ),
            format!(
                "assign v0^.f1 (ne (call mux_i32 i32s (read i32s v0^.f3) {x} {y} \
                 (convert i32s (const bool true))) (const i32s 0))"
            ),
        ]
    );
}

/// REQ-LOW-lowering-147: a selection function of a bit string, a time or a
/// date, or an enumeration is the intrinsic at the type it is operated at:
/// a `WORD` and a `DATE` at the unsigned 32-bit integer, a `TIME` and an
/// enumeration at the signed one.
#[test]
fn lower_statement_when_selection_of_bit_string_temporal_or_enumeration_then_intrinsic_at_operation_type(
) {
    let outcome = lower(
        "TYPE Color : (Red, Green); END_TYPE
         PROGRAM main VAR g : BOOL; w : WORD; t : TIME; d : DATE; c : Color; END_VAR
            w := SEL(g, w, w);
            t := SEL(g, t, t);
            d := MOVE(d);
            c := MUX(1, c, c);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f1 (truncate 16 (call sel_u32 i32u (read bool v0^.f0) (read i32u v0^.f1) \
             (read i32u v0^.f1)))",
            "assign v0^.f2 (call sel_i32 i32s (read bool v0^.f0) (read i32s v0^.f2) \
             (read i32s v0^.f2))",
            "assign v0^.f3 (read i32u v0^.f3)",
            "assign v0^.f4 (call mux_i32 i32s (const i32s 1) (read i32s v0^.f4) \
             (read i32s v0^.f4))",
        ]
    );
}

/// REQ-LOW-lowering-147: `MIN`, `MAX` and `LIMIT` of a bit string, a time or
/// a date are the intrinsic at the type it is operated at, as of a number: a
/// `WORD` and a `DATE` at the unsigned 32-bit integer and a `TIME` at the
/// signed one, folded from the left past two inputs.
#[test]
fn lower_statement_when_min_max_or_limit_of_bit_string_or_temporal_then_intrinsic_at_operation_type(
) {
    let outcome = lower(
        "PROGRAM main VAR w : WORD; t : TIME; d : DATE; END_VAR
            w := MAX(w, w);
            t := MIN(t, t, T#1s);
            d := LIMIT(d, d, d);
         END_PROGRAM",
        "main",
    );
    let (w, t, d) = (
        "(read i32u v0^.f0)",
        "(read i32s v0^.f1)",
        "(read i32u v0^.f2)",
    );
    assert_eq!(
        outcome.statements,
        [
            format!("assign v0^.f0 (truncate 16 (call max_u32 i32u {w} {w}))"),
            format!(
                "assign v0^.f1 (call min_i32 i32s (call min_i32 i32s {t} {t}) (const i32s 1000))"
            ),
            format!("assign v0^.f2 (call limit_u32 i32u {d} {d} {d})"),
        ]
    );
}

/// REQ-LOW-lowering-207: `MIN`, `MAX` and `LIMIT` of `BOOL`s are their inputs
/// joined from the left by `AND` and `OR`, as `FALSE` is less than `TRUE`:
/// `MIN` the `AND` of every input, `MAX` the `OR`, and `LIMIT(MN, IN, MX)`
/// `(MN OR IN) AND MX`. No `Intrinsic` is called.
#[test]
fn lower_statement_when_min_max_or_limit_of_bools_then_and_or_folded_from_the_left() {
    let outcome = lower(
        "PROGRAM main VAR a : BOOL; b : BOOL; c : BOOL; END_VAR
            a := MIN(a, b, c);
            a := MAX(a, b);
            a := LIMIT(a, b, TRUE);
         END_PROGRAM",
        "main",
    );
    let (a, b, c) = (
        "(read bool v0^.f0)",
        "(read bool v0^.f1)",
        "(read bool v0^.f2)",
    );
    assert_eq!(
        outcome.statements,
        [
            format!("assign v0^.f0 (bool_and bool (bool_and bool {a} {b}) {c})"),
            format!("assign v0^.f0 (bool_or bool {a} {b})"),
            format!("assign v0^.f0 (bool_and bool (bool_or bool {a} {b}) (const bool true))"),
        ]
    );
}

/// REQ-LOW-lowering-203: `MOVE` of a string, a structure or an array is its
/// operand, through any number of `MOVE`s, where it is assigned, passed to a
/// function and stored in a function block input.
#[test]
fn lower_statement_when_move_of_string_or_aggregate_then_same_as_operand() {
    let pairs = [
        ("s := MOVE(t);", "s := t;"),
        ("s := MOVE(MOVE(t));", "s := t;"),
        ("s := CONCAT(MOVE(t), t);", "s := CONCAT(t, t);"),
        ("p := MOVE(q);", "p := q;"),
        ("a := MOVE(b);", "a := b;"),
        ("n := width(MOVE(q));", "n := width(q);"),
        ("keep(v := MOVE(q));", "keep(v := q);"),
    ];
    for (form, operand) in pairs {
        let outcome = lower(
            &format!(
                "TYPE Point : STRUCT x : DINT; y : DINT; END_STRUCT; END_TYPE
                 FUNCTION width : DINT VAR_INPUT v : Point; END_VAR width := v.x; END_FUNCTION
                 FUNCTION_BLOCK Keep VAR_INPUT v : Point; END_VAR END_FUNCTION_BLOCK
                 PROGRAM main VAR s : STRING; t : STRING; p : Point; q : Point;
                     a : ARRAY[1..2] OF DINT; b : ARRAY[1..2] OF DINT; n : DINT; keep : Keep;
                     END_VAR
                    {form}
                    {operand}
                 END_PROGRAM"
            ),
            "main",
        );
        assert_ne!(outcome.statements[0], "unsupported", "{form}");
        assert_eq!(outcome.statements[0], outcome.statements[1], "{form}");
    }
}

/// REQ-LOW-lowering-218: `GT`, `GE`, `EQ`, `LE` and `LT` of three or more
/// inputs are the comparison of each input with the next, joined from the left
/// by `BoolAnd`; an input between two others that is a constant or a variable
/// is read again.
#[test]
fn lower_statement_when_comparison_of_three_or_more_then_joined_comparisons() {
    let outcome = lower(
        "PROGRAM main VAR a : DINT; b : DINT; c : DINT; x : BOOL; s : STRING; t : STRING; END_VAR
            x := GT(a, b, c);
            x := LE(a, 5, c, 7);
            x := EQ(s, 'k', t);
         END_PROGRAM",
        "main",
    );
    assert_eq!(
        outcome.statements,
        [
            "assign v0^.f3 (bool_and bool (gt (read i32s v0^.f0) (read i32s v0^.f1)) (gt (read i32s v0^.f1) (read i32s v0^.f2)))",
            "assign v0^.f3 (bool_and bool (bool_and bool (le (read i32s v0^.f0) (const i32s 5)) (le (const i32s 5) (read i32s v0^.f2))) (le (read i32s v0^.f2) (const i32s 7)))",
            "assign v0^.f3 (bool_and bool (eq (call compare_string i32s (read string[254] v0^.f4) (literal string[1] \"k\")) (const i32s 0)) (eq (call compare_string i32s (literal string[1] \"k\") (read string[254] v0^.f5)) (const i32s 0)))",
        ]
    );
}

/// REQ-LOW-lowering-218: a string between two others that is neither a
/// literal nor a variable is not lowered yet.
#[test]
fn lower_statement_when_computed_string_between_two_others_then_unsupported() {
    let outcome = lower(
        "PROGRAM main VAR x : BOOL; s : STRING; t : STRING; END_VAR
            x := LT(s, CONCAT(s, t), t);
         END_PROGRAM",
        "main",
    );
    assert_eq!(outcome.statements, ["unsupported"]);
}
