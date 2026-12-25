//! End-to-end tests for the integer literals 0 and 1 stored in a `BOOL`
//! (ADR-0084). Each variable starts with the other value, so that a literal
//! that is not stored is seen.

use ironplc_parser::options::{CompilerOptions, Dialect};
use spec_test_macro::spec_test;

e2e_i32!(
    #[spec_test(REQ_ETR_codegen_001)]
    end_to_end_when_zero_and_one_assigned_to_bool_then_false_and_true,
    "PROGRAM main
       VAR lit : BOOL := FALSE; dark : BOOL := TRUE; based : BOOL := FALSE; END_VAR
       lit   := 1;
       dark  := 0;
       based := 16#1;
     END_PROGRAM",
    &[("lit", 1), ("dark", 0), ("based", 1)],
);

e2e_i32!(
    #[spec_test(REQ_ETR_codegen_001)]
    end_to_end_when_zero_and_one_initialize_bool_then_false_and_true,
    "TYPE Flag : BOOL := 1; END_TYPE
     PROGRAM main
       VAR lit : BOOL := 1; dark : BOOL := 0; flag : Flag; END_VAR
       VAR CONSTANT ALWAYS : BOOL := 1; END_VAR
       VAR taken : BOOL; END_VAR
       IF ALWAYS THEN taken := 1; END_IF;
     END_PROGRAM",
    &[("lit", 1), ("dark", 0), ("flag", 1), ("taken", 1)],
);

e2e_i32!(
    #[spec_test(REQ_ETR_codegen_001)]
    end_to_end_when_zero_and_one_stored_in_part_of_variable_then_false_and_true,
    "TYPE Rec : STRUCT lit : BOOL; dark : BOOL := 1; END_STRUCT; END_TYPE
     PROGRAM main
       VAR a : ARRAY[0..1] OF BOOL := [0, 1]; r : Rec; w : WORD := 16#0100; END_VAR
       VAR a0 : BOOL; a1 : BOOL := TRUE; lit : BOOL; dark : BOOL := TRUE; END_VAR
       a[0] := 1; a[1] := 0;
       r.lit := 1; r.dark := 0;
       w.0  := 1; w.8   := 0;
       a0 := a[0]; a1 := a[1];
       lit := r.lit; dark := r.dark;
     END_PROGRAM",
    &[("a0", 1), ("a1", 0), ("lit", 1), ("dark", 0), ("w", 1)],
);

e2e_i32!(
    #[spec_test(REQ_ETR_codegen_001)]
    end_to_end_when_zero_and_one_passed_or_returned_then_false_and_true,
    "FUNCTION Invert : BOOL
       VAR_INPUT p : BOOL; END_VAR
       Invert := NOT p;
     END_FUNCTION
     FUNCTION Always : BOOL
       Always := 1;
     END_FUNCTION
     FUNCTION_BLOCK Hold
       VAR_INPUT p : BOOL; END_VAR
       VAR_OUTPUT q : BOOL; END_VAR
       q := p;
     END_FUNCTION_BLOCK
     PROGRAM main
       VAR h1 : Hold; h0 : Hold := (p := 1); hf : Hold; END_VAR
       VAR arg0 : BOOL; arg1 : BOOL := TRUE; result : BOOL; END_VAR
       VAR in1 : BOOL; in0 : BOOL := TRUE; field : BOOL; END_VAR
       arg0   := Invert(0);
       arg1   := Invert(p := 1);
       result := Always();
       h1(p := 1); in1 := h1.q;
       h0(p := 0); in0 := h0.q;
       hf.p := 1; hf(); field := hf.q;
     END_PROGRAM",
    &[
        ("arg0", 1),
        ("arg1", 0),
        ("result", 1),
        ("in1", 1),
        ("in0", 0),
        ("field", 1),
    ],
);

e2e_i32!(
    #[spec_test(REQ_ETR_codegen_001)]
    end_to_end_when_zero_and_one_given_to_standard_call_then_false_and_true,
    "PROGRAM main
       VAR c : BOOL := TRUE; up : CTU; END_VAR
       VAR chosen : BOOL; other : BOOL := TRUE; copied : BOOL; greatest : BOOL; END_VAR
       VAR picked : INT; number : INT; counted : INT; END_VAR
       chosen   := SEL(c, 0, 1);
       other    := SEL(c, 1, 0);
       copied   := MOVE(1);
       greatest := MAX(0, 1);
       picked   := SEL(1, 2, 3);
       number   := BOOL_TO_INT(1);
       up(CU := 1, R := 0, PV := 5);
       counted  := up.CV;
     END_PROGRAM",
    &[
        ("chosen", 1),
        ("other", 0),
        ("copied", 1),
        ("greatest", 1),
        ("picked", 3),
        ("number", 1),
        ("counted", 1),
    ],
);

e2e_i32_with!(
    #[spec_test(REQ_ETR_codegen_001)]
    end_to_end_when_zero_and_one_stored_in_bit_or_method_then_false_and_true,
    CompilerOptions::from_dialect(Dialect::Codesys),
    "TYPE Bits : STRUCT lit : BIT; dark : BIT := 1; yes : BIT := TRUE; END_STRUCT; END_TYPE
     FUNCTION_BLOCK Door
       VAR_OUTPUT open : BOOL; END_VAR
       METHOD Move
         VAR_INPUT p : BOOL; END_VAR
         open := p;
       END_METHOD
     END_FUNCTION_BLOCK
     PROGRAM main
       VAR b : Bits; d : Door; r : REF_TO BOOL; END_VAR
       VAR lit : BOOL; dark : BOOL := TRUE; moved : BOOL; target : BOOL; END_VAR
       b.lit := 1; b.dark := 0;
       lit := b.lit = b.yes; dark := b.dark = b.yes;
       d.Move(p := 1); moved := d.open;
       r := REF(target); r^ := 1;
     END_PROGRAM",
    &[("lit", 1), ("dark", 0), ("moved", 1), ("target", 1)],
);
