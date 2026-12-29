(* The controller for the OIP end-to-end test (see README.md).

   The belt runs until the eye has been blocked for one second, then stops.
   Scans counts the scans of the program, so a test can see that OIP runs
   the task at its interval. *)
PROGRAM Conveyor
  VAR_INPUT
    Eye : BOOL;
  END_VAR
  VAR_OUTPUT
    Run : BOOL;
    Scans : DINT;
  END_VAR
  VAR
    Blocked : TON;
  END_VAR
  Scans := Scans + 1;
  Blocked(IN := Eye, PT := T#1s);
  Run := NOT Blocked.Q;
END_PROGRAM

CONFIGURATION Cell
  RESOURCE Plc ON PLC
    TASK Fast(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Line WITH Fast : Conveyor;
  END_RESOURCE
END_CONFIGURATION
