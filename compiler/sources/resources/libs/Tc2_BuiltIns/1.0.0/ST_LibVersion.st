(* Tc2_BuiltIns compatibility library -- the ST_LibVersion data type.

   This file reproduces the *interface* (type name, member names, member
   order, and member types) of the ST_LibVersion structure that Beckhoff's
   TwinCAT 3 PLC documentation describes as the version record of a PLC
   library, for interoperability, as specified in the clean-room spec at
   specs/design/library-interfaces/tc2-builtins.md (the sole input to this
   declaration). The type is data only: every member takes its type's
   default (0, and '' for sVersion) and no value is validated. The length of
   sVersion is written in the IEC form STRING[23].
   IronPLC is an independent open-source project and is not affiliated with,
   endorsed by, or sponsored by Beckhoff Automation GmbH. See
   specs/steering/compatibility-library-authoring.md. *)

TYPE ST_LibVersion :
STRUCT
    iMajor    : UINT;
    iMinor    : UINT;
    iBuild    : UINT;
    iRevision : UINT;
    nFlags    : DWORD;
    sVersion  : STRING[23];
END_STRUCT;
END_TYPE
