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

(* The latest 128 messages, which a host that prints messages reads between
   scans (specs/design/ironplcc-test.md, "The Message Buffer"). Message n,
   counting from 0, is at index n MOD 128, and __LOG_COUNT is how many there
   have been. It wraps to 0 after 2^32 - 1, and 128 divides 2^32, so the
   indexes stay in order.

   These are IronPLC's own names, not part of Tc2_System's interface. The
   message and its argument are kept apart because putting the argument in the
   message needs string functions, which a TwinCAT program has only when it
   references Tc2_Standard. *)
VAR_GLOBAL
    __LOG_COUNT : UDINT;
    __LOG_SEVERITY : ARRAY[0..127] OF STRING[7];
    __LOG_TEXT : ARRAY[0..127] OF STRING[255];
    __LOG_ARGUMENT : ARRAY[0..127] OF STRING[255];
END_VAR

(* Logs a message. It goes to the message buffer, and a host that prints
   messages, such as ironplcc test, puts strArg in place of %s and prints it.
   With any other host nothing visible happens. There is no message box. The
   result is 0, the documented result on success. *)
FUNCTION ADSLOGSTR : DINT
VAR_INPUT
    msgCtrlMask : DWORD;      (* message type and destination *)
    msgFmtStr : T_MaxString;  (* the message; %s marks where strArg goes *)
    strArg : T_MaxString;     (* the string inserted at %s *)
END_VAR
VAR
    i : UDINT;                (* where the message goes in the buffer *)
END_VAR
i := __LOG_COUNT MOD 128;
IF (msgCtrlMask AND ADSLOG_MSGTYPE_ERROR) <> 0 THEN
    __LOG_SEVERITY[i] := 'error';
ELSIF (msgCtrlMask AND ADSLOG_MSGTYPE_WARN) <> 0 THEN
    __LOG_SEVERITY[i] := 'warning';
ELSIF (msgCtrlMask AND ADSLOG_MSGTYPE_HINT) <> 0 THEN
    __LOG_SEVERITY[i] := 'hint';
ELSE
    __LOG_SEVERITY[i] := 'log';
END_IF;
__LOG_TEXT[i] := msgFmtStr;
__LOG_ARGUMENT[i] := strArg;
__LOG_COUNT := __LOG_COUNT + 1;
ADSLOGSTR := 0;
END_FUNCTION
