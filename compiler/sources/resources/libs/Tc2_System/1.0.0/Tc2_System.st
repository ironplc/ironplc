(* Tc2_System compatibility library -- global constants, data types and
   functions.

   This file reproduces the *interface* (names, types and values) of the
   constants PI, MAX_STRING_LENGTH and ADSLOG_MSGTYPE_*, the data type
   T_MaxString and the function ADSLOGSTR of Beckhoff's TwinCAT Tc2_System
   library for interoperability, as specified in the clean-room spec at
   specs/design/library-interfaces/tc2-system.md (the sole input to these
   declarations). IronPLC is an independent open-source project and is not
   affiliated with, endorsed by, or sponsored by Beckhoff Automation GmbH.
   See specs/steering/compatibility-library-authoring.md. *)
VAR_GLOBAL CONSTANT
    PI : LREAL := 3.1415926535897932384626433832795;
    MAX_STRING_LENGTH : UDINT := 255;
    (* Message types for ADSLOGSTR's msgCtrlMask. The documentation gives
       their values but not their type; DWORD, the type of msgCtrlMask, is
       IronPLC's choice. *)
    ADSLOG_MSGTYPE_HINT : DWORD := 16#01;
    ADSLOG_MSGTYPE_WARN : DWORD := 16#02;
    ADSLOG_MSGTYPE_ERROR : DWORD := 16#04;
    ADSLOG_MSGTYPE_LOG : DWORD := 16#10;
    ADSLOG_MSGTYPE_MSGBOX : DWORD := 16#20;
    ADSLOG_MSGTYPE_RESOURCE : DWORD := 16#40;
    ADSLOG_MSGTYPE_STRING : DWORD := 16#80;
END_VAR

(* The length is in brackets: a bundled library's files are parsed with no
   dialect extensions, and the parenthesis form STRING(n) is one. *)
TYPE T_MaxString : STRING[MAX_STRING_LENGTH]; END_TYPE

(* Logs a message on TwinCAT. IronPLC has no logger and no message box, so
   the call does nothing visible, for every msgCtrlMask, and returns 0, the
   documented result on success. *)
FUNCTION ADSLOGSTR : DINT
VAR_INPUT
    msgCtrlMask : DWORD;      (* message type and destination *)
    msgFmtStr : T_MaxString;  (* the message; %s marks where strArg goes *)
    strArg : T_MaxString;     (* the string inserted at %s *)
END_VAR
ADSLOGSTR := 0;
END_FUNCTION
