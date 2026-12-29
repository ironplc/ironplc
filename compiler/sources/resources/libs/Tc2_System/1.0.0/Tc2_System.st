(* Tc2_System compatibility library -- global constants and data types.

   This file reproduces the *interface* (names, types and values) of the
   constants PI and MAX_STRING_LENGTH and the data type T_MaxString of
   Beckhoff's TwinCAT Tc2_System library for interoperability, as specified in
   the clean-room spec at specs/design/library-interfaces/tc2-system.md (the
   sole input to these declarations). IronPLC is an independent open-source
   project and is not affiliated with, endorsed by, or sponsored by Beckhoff
   Automation GmbH. See specs/steering/compatibility-library-authoring.md. *)
VAR_GLOBAL CONSTANT
    PI : LREAL := 3.1415926535897932384626433832795;
    MAX_STRING_LENGTH : UDINT := 255;
END_VAR

(* The length is in brackets: a bundled library's files are parsed with no
   dialect extensions, and the parenthesis form STRING(n) is one. *)
TYPE T_MaxString : STRING[MAX_STRING_LENGTH]; END_TYPE
