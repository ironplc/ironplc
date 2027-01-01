(* Tc2_Utilities compatibility library -- string functions.

   This file reproduces the *interface* (names and signatures) of the
   F_LTrim, F_RTrim, F_ToLCase and F_ToUCase functions from Beckhoff's
   TwinCAT 3 Tc2_Utilities PLC library for interoperability. The bodies are
   IronPLC-authored ST implementing the normative definition in the
   clean-room spec at specs/design/library-interfaces/tc2-utilities.md (the
   sole input to this implementation): trimming removes the space (16#20)
   and nothing else, and case conversion maps the 60 upper- and lower-case
   letter pairs of Windows code page 1252, leaving every other byte as it is.
   The formal parameter name is the vendor's documented name (in), so vendor
   source using formal (named) argument passing resolves unchanged.

   T_MaxString is declared by Tc2_System, which must be active alongside
   this library; it is written with its library prefix so the declaration
   says where the type comes from.

   IronPLC is an independent open-source project and is not affiliated with,
   endorsed by, or sponsored by Beckhoff Automation GmbH. See
   specs/steering/compatibility-library-authoring.md. *)

(* in without the run of spaces (16#20) at its start. Tab, line feed,
   carriage return and no-break space are not spaces. *)
FUNCTION F_LTrim : Tc2_System.T_MaxString
VAR_INPUT
    in : Tc2_System.T_MaxString;
END_VAR
VAR
    n : INT;   (* length of in *)
    i : INT;   (* position of the first character that is not a space *)
END_VAR
n := LEN(in);
i := 1;
WHILE i <= n DO
    IF MID(in, 1, i) <> ' ' THEN
        EXIT;
    END_IF;
    i := i + 1;
END_WHILE;
F_LTrim := RIGHT(in, n - i + 1);
END_FUNCTION

(* in without the run of spaces (16#20) at its end. *)
FUNCTION F_RTrim : Tc2_System.T_MaxString
VAR_INPUT
    in : Tc2_System.T_MaxString;
END_VAR
VAR
    n : INT;   (* length of in without its trailing spaces *)
END_VAR
n := LEN(in);
WHILE n > 0 DO
    IF MID(in, 1, n) <> ' ' THEN
        EXIT;
    END_IF;
    n := n - 1;
END_WHILE;
F_RTrim := LEFT(in, n);
END_FUNCTION

(* The letter pairs of code page 1252 whose upper- and lower-case forms both
   have a byte in it, as two tables of the same length: the byte at position
   k of the first is the upper case of the byte at position k of the second.
   A-Z; 16#8A S caron, 16#8C OE ligature, 16#8E Z caron, 16#9F Y diaeresis;
   16#C0..16#D6; 16#D8..16#DE. *)

(* in with each upper-case letter replaced by its lower case. *)
FUNCTION F_ToLCase : Tc2_System.T_MaxString
VAR_INPUT
    in : Tc2_System.T_MaxString;
END_VAR
VAR
    i : INT;
    p : INT;                        (* position of c in the upper-case table *)
    c : STRING[1];
    result : Tc2_System.T_MaxString;
END_VAR
result := '';
FOR i := 1 TO LEN(in) DO
    c := MID(in, 1, i);
    p := FIND('ABCDEFGHIJKLMNOPQRSTUVWXYZ$8A$8C$8E$9F$C0$C1$C2$C3$C4$C5$C6$C7$C8$C9$CA$CB$CC$CD$CE$CF$D0$D1$D2$D3$D4$D5$D6$D8$D9$DA$DB$DC$DD$DE', c);
    IF p > 0 THEN
        c := MID('abcdefghijklmnopqrstuvwxyz$9A$9C$9E$FF$E0$E1$E2$E3$E4$E5$E6$E7$E8$E9$EA$EB$EC$ED$EE$EF$F0$F1$F2$F3$F4$F5$F6$F8$F9$FA$FB$FC$FD$FE', 1, p);
    END_IF;
    result := CONCAT(result, c);
END_FOR;
F_ToLCase := result;
END_FUNCTION

(* in with each lower-case letter replaced by its upper case. *)
FUNCTION F_ToUCase : Tc2_System.T_MaxString
VAR_INPUT
    in : Tc2_System.T_MaxString;
END_VAR
VAR
    i : INT;
    p : INT;                        (* position of c in the lower-case table *)
    c : STRING[1];
    result : Tc2_System.T_MaxString;
END_VAR
result := '';
FOR i := 1 TO LEN(in) DO
    c := MID(in, 1, i);
    p := FIND('abcdefghijklmnopqrstuvwxyz$9A$9C$9E$FF$E0$E1$E2$E3$E4$E5$E6$E7$E8$E9$EA$EB$EC$ED$EE$EF$F0$F1$F2$F3$F4$F5$F6$F8$F9$FA$FB$FC$FD$FE', c);
    IF p > 0 THEN
        c := MID('ABCDEFGHIJKLMNOPQRSTUVWXYZ$8A$8C$8E$9F$C0$C1$C2$C3$C4$C5$C6$C7$C8$C9$CA$CB$CC$CD$CE$CF$D0$D1$D2$D3$D4$D5$D6$D8$D9$DA$DB$DC$DD$DE', 1, p);
    END_IF;
    result := CONCAT(result, c);
END_FOR;
F_ToUCase := result;
END_FUNCTION
