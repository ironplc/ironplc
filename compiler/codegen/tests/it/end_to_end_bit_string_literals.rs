//! End-to-end tests for untyped integer literals used as bit strings, in the
//! default dialect: IEC 61131-3 lets an unsigned integer literal written
//! without a prefix stand for a `BYTE`, `WORD`, `DWORD` or `LWORD` value
//! (ADR-0067).

use crate::common::bit_string_options;

// The program from the issue that reported this, with its inputs
// (b = 16#3C, w = 16#1255, n = 0) as initial values.
e2e_i32!(
    end_to_end_when_untyped_literals_used_as_bit_strings_then_correct,
    "PROGRAM main
       VAR b : BYTE := 16#3C; w : WORD := 16#1255; n : INT := 0; END_VAR
       VAR ob : BYTE; b_and : BYTE; w_shl : WORD; lo55 : BOOL; END_VAR
       ob    := 16#A5;
       b_and := b AND 16#0F;
       w_shl := SHL(16#0001, n);
       lo55  := (w AND 16#00FF) = 16#0055;
     END_PROGRAM",
    &[("ob", 0xA5), ("b_and", 0x0C), ("w_shl", 1), ("lo55", 1)],
);

e2e_i32!(
    end_to_end_when_untyped_literal_forms_assigned_to_bit_strings_then_values,
    "PROGRAM main
       VAR dec : BYTE; bin : WORD; oct : BYTE; shifted : WORD; END_VAR
       dec     := 165;
       bin     := 2#1000_0000_0000_0001;
       oct     := 8#17;
       shifted := SHL(16#0001, 4);
     END_PROGRAM",
    &[("dec", 165), ("bin", 0x8001), ("oct", 15), ("shifted", 16)],
);

// A bitwise operation on two literals operates at the bit string it is
// stored in, as a literal does.
e2e_i32!(
    end_to_end_when_bitwise_operation_on_literals_assigned_to_byte_then_value,
    "PROGRAM main
       VAR anded : BYTE; ored : BYTE; inverted : BYTE; END_VAR
       anded    := 16#0F AND 16#3C;
       ored     := 16#0F OR 16#F0;
       inverted := NOT 16#0F;
     END_PROGRAM",
    &[("anded", 0x0C), ("ored", 0xFF), ("inverted", 0xF0)],
);

// With --allow-untyped-int-to-bit-string, an integer whose width its
// context picks is stored in a bit string, and a bitwise operation on
// literals stays such an integer, so it may be stored in an integer as well.
e2e_i32_with!(
    end_to_end_when_untyped_integer_assigned_with_flag_then_value,
    bit_string_options(),
    "PROGRAM main
       VAR r : REAL := 3.7; truncated : WORD; summed : BYTE; anded : BYTE; i : INT; END_VAR
       truncated := TRUNC(r);
       summed    := 16#0F + 1;
       anded     := 16#0F AND 16#3C;
       i         := 16#0F OR 16#F0;
     END_PROGRAM",
    &[
        ("truncated", 3),
        ("summed", 16),
        ("anded", 0x0C),
        ("i", 0xFF)
    ],
);
