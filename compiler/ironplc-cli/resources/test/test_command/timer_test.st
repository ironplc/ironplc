(* A test program that uses no framework. It checks that a five-minute timer
   ends on time, and logs the result once. *)
PROGRAM PRG_TEST
VAR
    scans : DINT;
    timer : TON;
    early : BOOL;
    reported : BOOL;
    result : DINT;
END_VAR
scans := scans + 1;
timer(IN := TRUE, PT := T#5m);
IF scans = 1 THEN
    result := ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'Testing %s', 'a five-minute timer');
END_IF;
(* The first scan is at 0 s, so the timer ends at scan 30001. *)
IF timer.Q AND scans < 30001 THEN
    early := TRUE;
END_IF;
IF timer.Q AND NOT reported THEN
    reported := TRUE;
    IF early THEN
        result := ADSLOGSTR(ADSLOG_MSGTYPE_ERROR, 'FAILED: the timer ended early', '');
    ELSE
        result := ADSLOGSTR(ADSLOG_MSGTYPE_HINT, 'PASSED: the timer ended on time', '');
    END_IF;
END_IF;
END_PROGRAM

CONFIGURATION config
    RESOURCE resource1 ON PLC
        TASK PlcTask(INTERVAL := T#10ms, PRIORITY := 1);
        PROGRAM test WITH PlcTask : PRG_TEST;
    END_RESOURCE
END_CONFIGURATION
