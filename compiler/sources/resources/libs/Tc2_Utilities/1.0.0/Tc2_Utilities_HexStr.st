(* Tc2_Utilities compatibility library -- hexadecimal formatting functions.

   This file reproduces the *interface* (names and signatures) of the
   BYTE_TO_HEXSTR, WORD_TO_HEXSTR, DWORD_TO_HEXSTR and LWORD_TO_HEXSTR
   functions from Beckhoff's TwinCAT 3 Tc2_Utilities PLC library for
   interoperability. The bodies are IronPLC-authored ST implementing the
   normative definition in the clean-room spec at
   specs/design/library-interfaces/tc2-utilities.md (the sole input to this
   implementation): the hexadecimal digits of in from its highest non-zero
   digit, zero-padded on the left to iPrecision digits (clamped to 0..255),
   never truncated, upper or lower case by bLoCase, with no prefix.
   Formal parameter names are the vendor's documented names (in, iPrecision,
   bLoCase), and bLoCase has the default FALSE only where the vendor's pages
   declare one, so vendor source passing arguments by name resolves
   unchanged. The result type T_MaxString is declared by Tc2_System, which a
   project using these functions must also reference
   (https://github.com/ironplc/ironplc/issues/3113).
   IronPLC is an independent open-source project and is not affiliated with,
   endorsed by, or sponsored by Beckhoff Automation GmbH. See
   specs/steering/compatibility-library-authoring.md. *)

(* The one body. x = 0 has no significant digits, so with p = 0 the result
   is ''. At most 16 significant digits and p <= 255, so the result always
   fits T_MaxString. *)
FUNCTION LWORD_TO_HEXSTR : T_MaxString
VAR_INPUT
    in         : LWORD;
    iPrecision : INT;     (* minimum number of digits *)
    bLoCase    : BOOL;    (* TRUE: 'a'..'f'; FALSE: 'A'..'F' *)
END_VAR
VAR
    p : INT;              (* iPrecision clamped to 0..255 *)
    v : LWORD;            (* the digits of in not yet rendered *)
    count : INT;          (* digits rendered so far *)
    alphabet : STRING[16] := '0123456789ABCDEF';
    result : T_MaxString;
END_VAR
IF bLoCase THEN
    alphabet := '0123456789abcdef';
END_IF;
p := iPrecision;
IF p < 0 THEN
    p := 0;
ELSIF p > 255 THEN
    p := 255;
END_IF;

(* Significant digits, lowest first, each put in front of those before. *)
v := in;
WHILE v <> 0 DO
    result := CONCAT(MID(alphabet, 1, LWORD_TO_INT(v AND 16#F) + 1), result);
    v := SHR(v, 4);
    count := count + 1;
END_WHILE;

(* Zeros on the left up to p digits; nothing is removed beyond p. *)
WHILE count < p DO
    result := CONCAT('0', result);
    count := count + 1;
END_WHILE;

LWORD_TO_HEXSTR := result;
END_FUNCTION

(* The narrower types give what LWORD_TO_HEXSTR gives for the same value
   widened to LWORD (the spec permits relying on this). *)
FUNCTION BYTE_TO_HEXSTR : T_MaxString
VAR_INPUT
    in         : BYTE;
    iPrecision : INT;
    bLoCase    : BOOL := FALSE;
END_VAR
BYTE_TO_HEXSTR := LWORD_TO_HEXSTR(in := BYTE_TO_LWORD(in), iPrecision := iPrecision, bLoCase := bLoCase);
END_FUNCTION

FUNCTION WORD_TO_HEXSTR : T_MaxString
VAR_INPUT
    in         : WORD;
    iPrecision : INT;
    bLoCase    : BOOL := FALSE;
END_VAR
WORD_TO_HEXSTR := LWORD_TO_HEXSTR(in := WORD_TO_LWORD(in), iPrecision := iPrecision, bLoCase := bLoCase);
END_FUNCTION

FUNCTION DWORD_TO_HEXSTR : T_MaxString
VAR_INPUT
    in         : DWORD;
    iPrecision : INT;
    bLoCase    : BOOL;
END_VAR
DWORD_TO_HEXSTR := LWORD_TO_HEXSTR(in := DWORD_TO_LWORD(in), iPrecision := iPrecision, bLoCase := bLoCase);
END_FUNCTION
