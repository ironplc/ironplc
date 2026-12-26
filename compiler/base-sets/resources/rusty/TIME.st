(* The function TIME of the rusty base set.

   RuSTy documents it as the time since midnight. It is the same for a whole
   scan, as every input of a scan is.
   IronPLC is an independent open-source project and is not affiliated with,
   endorsed by, or sponsored by any third party. See
   specs/steering/compatibility-library-authoring.md and the clean-room spec
   at specs/design/library-interfaces/time-function.md. *)
FUNCTION TIME : TIME
TIME := __SYSTEM_TIME_OF_DAY - TIME_OF_DAY#00:00:00;
END_FUNCTION
