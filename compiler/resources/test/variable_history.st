(* The program of variable_history.json, which holds the answers to
   ironplc/variableList and ironplc/variableHistory after five scans. *)
TYPE
  Light : (Red, Green) := Red;
END_TYPE

PROGRAM main
  VAR
    Scans : INT;
    Buzzer : BOOL;
    Level : REAL := 0.5;
    Label : STRING[10];
    Lamp : Light;
    Started : DATE_AND_TIME := DT#2026-01-02-03:04:05;
    Pulse : TON;
  END_VAR
  Scans := Scans + 1;
  Buzzer := Scans = 4;
  Level := Level * 2.0;
  IF Scans = 2 THEN
    Label := 'ok';
    Lamp := Green;
  END_IF;
  Pulse(IN := Buzzer, PT := T#1s);
END_PROGRAM
