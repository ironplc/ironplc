(* The vendor function TIME of the codesys and twincat base sets.

   Both products document it as a time for measuring intervals: CODESYS as the
   time since the system started, TwinCAT as a value with no absolute
   reference point. The uptime is both. It is the same for a whole scan, as
   every input of a scan is.
   IronPLC is an independent open-source project and is not affiliated with,
   endorsed by, or sponsored by any third party. See
   specs/steering/compatibility-library-authoring.md and the clean-room spec
   at specs/design/library-interfaces/time-function.md. *)
FUNCTION TIME : TIME
TIME := __SYSTEM_UP_TIME;
END_FUNCTION
