(* Tc2_Utilities compatibility library -- the TIMESTRUCT data type.

   This file reproduces the *interface* (type name, member names, member
   order, and member types) of the TIMESTRUCT structure from Beckhoff's
   TwinCAT 3 Tc2_Utilities PLC library for interoperability, as specified in
   the clean-room spec at specs/design/library-interfaces/tc2-utilities.md
   (the sole input to this declaration). The type is data only: every member
   defaults to 0 and no range is enforced.
   IronPLC is an independent open-source project and is not affiliated with,
   endorsed by, or sponsored by Beckhoff Automation GmbH. See
   specs/steering/compatibility-library-authoring.md. *)

TYPE TIMESTRUCT :
STRUCT
    wYear         : WORD;
    wMonth        : WORD;
    wDayOfWeek    : WORD;
    wDay          : WORD;
    wHour         : WORD;
    wMinute       : WORD;
    wSecond       : WORD;
    wMilliseconds : WORD;
END_STRUCT;
END_TYPE
