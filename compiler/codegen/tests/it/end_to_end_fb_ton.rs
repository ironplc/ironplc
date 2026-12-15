//! End-to-end tests for function block invocation (TON on-delay timer).
//!
//! These tests verify the complete pipeline: parse IEC 61131-3 source with
//! a TON function block instance, compile to bytecode, and execute on the VM.
//!
//! TIME values are 32-bit signed integers in milliseconds.
//! The VM cycle_time is in microseconds; timer intrinsics convert to ms internally.

use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

use crate::common::{drive_fb, expect, parse_and_compile, run, write, Duration, FbStep};

// Plain TIME variable (no timer).
const TON_TIME_ONLY: &str = "
PROGRAM main
  VAR
    elapsed : TIME;
  END_VAR
  elapsed := T#5s;
END_PROGRAM
";

// IN wired FALSE.
const TON_IN_FALSE: &str = "
PROGRAM main
  VAR
    timer : TON;
    result : BOOL;
  END_VAR
  timer(IN := FALSE, PT := T#5s, Q => result);
END_PROGRAM
";

// IN wired TRUE.
const TON_IN_TRUE: &str = "
PROGRAM main
  VAR
    timer : TON;
    result : BOOL;
  END_VAR
  timer(IN := TRUE, PT := T#5s, Q => result);
END_PROGRAM
";

const TON_ET: &str = "
PROGRAM main
  VAR
    timer : TON;
    elapsed : TIME;
  END_VAR
  timer(IN := TRUE, PT := T#10s, ET => elapsed);
END_PROGRAM
";

const TON_ENABLE: &str = "
PROGRAM main
  VAR
    timer : TON;
    enable : BOOL;
    result : BOOL;
    elapsed : TIME;
  END_VAR
  timer(IN := enable, PT := T#5s, Q => result, ET => elapsed);
END_PROGRAM
";

// PT wired to an input, so a test can set and change the preset. A `VAR`
// with an initial value that the program never writes is constant, and a
// write to it is refused.
const TON_PRESET: &str = "
PROGRAM main
  VAR_INPUT
    preset : TIME := T#5s;
  END_VAR
  VAR
    timer : TON;
    enable : BOOL;
    result : BOOL;
    elapsed : TIME;
  END_VAR
  timer(IN := enable, PT := preset, Q => result, ET => elapsed);
END_PROGRAM
";

const TON_TWO: &str = "
PROGRAM main
  VAR
    timer1 : TON;
    timer2 : TON;
    q1 : BOOL;
    q2 : BOOL;
  END_VAR
  timer1(IN := TRUE, PT := T#3s, Q => q1);
  timer2(IN := TRUE, PT := T#7s, Q => q2);
END_PROGRAM
";

// Dot-access read of Q.
const TON_DOT_READ_Q: &str = "
PROGRAM main
  VAR
    Button : BOOL;
    Buzzer : BOOL;
    PulseTimer : TON;
  END_VAR
  PulseTimer(IN := NOT Button, PT := T#500ms);
  Buzzer := PulseTimer.Q;
END_PROGRAM
";

// Dot-access read of ET.
const TON_DOT_READ_ET: &str = "
PROGRAM main
  VAR
    timer : TON;
    elapsed : TIME;
  END_VAR
  timer(IN := TRUE, PT := T#10s);
  elapsed := timer.ET;
END_PROGRAM
";

// Dot-access writes of inputs, bare call, dot-access read.
const TON_DOT_WRITE_500MS: &str = "
PROGRAM main
  VAR
    timer : TON;
    Buzzer : BOOL;
  END_VAR
  timer.IN := TRUE;
  timer.PT := T#500ms;
  timer();
  Buzzer := timer.Q;
END_PROGRAM
";

// Same as above but PT set to 2s via dot-access.
const TON_DOT_WRITE_2S: &str = "
PROGRAM main
  VAR
    timer : TON;
    Buzzer : BOOL;
  END_VAR
  timer.IN := TRUE;
  timer.PT := T#2s;
  timer();
  Buzzer := timer.Q;
END_PROGRAM
";

// Dot-access read of Q as an IF condition.
const TON_DOT_READ_Q_IN_IF: &str = "
PROGRAM main
  VAR
    timer : TON;
    done : BOOL := FALSE;
  END_VAR
  timer(IN := TRUE, PT := T#500ms);
  IF timer.Q THEN
    done := TRUE;
  END_IF;
END_PROGRAM
";

// Dot-access read of Q inside a boolean expression.
const TON_DOT_READ_Q_IN_EXPR: &str = "
PROGRAM main
  VAR
    timer : TON;
    gate : BOOL;
    result : BOOL := FALSE;
  END_VAR
  timer(IN := TRUE, PT := T#500ms);
  IF gate AND NOT timer.Q THEN
    result := TRUE;
  ELSE
    result := FALSE;
  END_IF;
END_PROGRAM
";

// Dot-access read of the TIME output ET in a comparison.
const TON_DOT_READ_ET_IN_IF: &str = "
PROGRAM main
  VAR
    timer : TON;
    past : BOOL := FALSE;
  END_VAR
  timer(IN := TRUE, PT := T#10s);
  IF timer.ET > T#2s THEN
    past := TRUE;
  END_IF;
END_PROGRAM
";

// Dot-access read of Q as a WHILE condition guard.
const TON_DOT_READ_Q_IN_WHILE: &str = "
PROGRAM main
  VAR
    timer : TON;
    count : DINT := 0;
  END_VAR
  timer(IN := TRUE, PT := T#500ms);
  WHILE NOT timer.Q AND count < 3 DO
    count := count + 1;
  END_WHILE;
END_PROGRAM
";

// Member initializer on the instance declaration sets PT, so the invocation
// need not pass it. This is the shape
// docs/reference/compiler/problems/P4043.rst offers as the remedy for P4043.
const TON_MEMBER_INIT_PT: &str = "
PROGRAM main
  VAR
    timer : TON := (PT := T#5s);
    result : BOOL;
  END_VAR
  timer(IN := TRUE, Q => result);
END_PROGRAM
";

// A member initializer that an invocation later overrides: the invocation's
// own PT wins, because it is stored on every scan.
const TON_MEMBER_INIT_PT_OVERRIDDEN: &str = "
PROGRAM main
  VAR
    timer : TON := (PT := T#5s);
    result : BOOL;
  END_VAR
  timer(IN := TRUE, PT := T#1s, Q => result);
END_PROGRAM
";

#[rstest]
// Plain TIME literal assignment: T#5s stored as 5000 ms (i32).
#[case::time_value_i32_ms(TON_TIME_ONLY, &[run(0), expect("elapsed", Duration::seconds(5))])]
// IN FALSE: Q stays FALSE.
#[case::not_triggered(TON_IN_FALSE, &[run(0), expect("result", 0)])]
// Before PT elapses, Q is FALSE.
#[case::triggered_before_pt(TON_IN_TRUE, &[
    run(0), expect("result", 0), run(2_000_000), expect("result", 0),
])]
// After PT elapses, Q is TRUE.
#[case::triggered_after_pt(TON_IN_TRUE, &[run(0), run(6_000_000), expect("result", 1)])]
// ET reports 3s of elapsed on-delay.
#[case::reads_et(TON_ET, &[run(0), run(3_000_000), expect("elapsed", Duration::seconds(3))])]
// IN dropping resets the timer, which then restarts from the new rising edge.
#[case::in_reset_restarts(TON_ENABLE, &[
    write("enable", 1), run(0), expect("result", 0),
    run(3_000_000), expect("result", 0),
    write("enable", 0), run(4_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
    write("enable", 1), run(6_000_000), expect("result", 0),
    run(10_000_000), expect("result", 0),
    run(12_000_000), expect("result", 1),
])]
// ET == PT exactly: Q is TRUE.
#[case::at_exact_pt(TON_IN_TRUE, &[run(0), run(5_000_000), expect("result", 1)])]
// Two TON timers with different PT run independently.
#[case::two_timers(TON_TWO, &[
    run(0), expect("q1", 0), expect("q2", 0),
    run(4_000_000), expect("q1", 1), expect("q2", 0),
    run(8_000_000), expect("q1", 1), expect("q2", 1),
])]
// Dot-access read of Q returns TRUE after PT elapses.
#[case::dot_access_reads_q_after_pt(TON_DOT_READ_Q, &[
    run(0), expect("Buzzer", 0), run(600_000), expect("Buzzer", 1),
])]
// Dot-access read of Q stays FALSE before PT elapses.
#[case::dot_access_reads_q_before_pt(TON_DOT_READ_Q, &[
    run(0), run(100_000), expect("Buzzer", 0),
])]
// Dot-access read of a non-BOOL field (ET) returns elapsed ms.
#[case::dot_access_reads_et(TON_DOT_READ_ET, &[
    run(0), run(3_000_000), expect("elapsed", Duration::seconds(3)),
])]
// Dot-access writes of inputs + bare call + dot-access read of Q.
#[case::dot_access_writes_inputs(TON_DOT_WRITE_500MS, &[
    run(0), expect("Buzzer", 0), run(600_000), expect("Buzzer", 1),
])]
// Dot-access write of PT uses the new (longer) period.
#[case::dot_access_writes_pt(TON_DOT_WRITE_2S, &[
    run(0), run(1_000_000), expect("Buzzer", 0), run(3_000_000), expect("Buzzer", 1),
])]
// Dot-access read of Q as an IF condition (issue #1375).
#[case::dot_access_reads_q_in_if(TON_DOT_READ_Q_IN_IF, &[
    run(0), run(100_000), expect("done", 0), run(600_000), expect("done", 1),
])]
// Dot-access read of Q combined with other terms in a boolean expression.
#[case::dot_access_reads_q_in_expr(TON_DOT_READ_Q_IN_EXPR, &[
    // gate FALSE: result stays FALSE regardless of Q.
    run(0), expect("result", 0),
    // gate TRUE and Q still FALSE: result TRUE.
    write("gate", 1), run(100_000), expect("result", 1),
    // gate TRUE but Q now TRUE: result back to FALSE.
    run(600_000), expect("result", 0),
])]
// Dot-access read of the TIME output ET in a comparison.
#[case::dot_access_reads_et_in_if(TON_DOT_READ_ET_IN_IF, &[
    run(0), run(1_000_000), expect("past", 0), run(3_000_000), expect("past", 1),
])]
// Dot-access read of Q as a WHILE loop guard.
#[case::dot_access_reads_q_in_while(TON_DOT_READ_Q_IN_WHILE, &[
    // Q still FALSE, so the loop runs to its count bound.
    run(0), run(100_000), expect("count", 3),
])]
// A declaration member initializer sets PT: Q stays FALSE before it elapses
// and goes TRUE after, exactly as an explicit `PT := T#5s` argument would.
#[case::member_initializer_sets_pt(TON_MEMBER_INIT_PT, &[
    run(0), expect("result", 0), run(2_000_000), expect("result", 0), run(6_000_000), expect("result", 1),
])]
// An invocation argument overrides the declaration's member initializer.
#[case::member_initializer_overridden_by_invocation(TON_MEMBER_INIT_PT_OVERRIDDEN, &[
    run(0), expect("result", 0), run(2_000_000), expect("result", 1),
])]
// Once PT has elapsed, ET stays at PT and Q stays TRUE for as long as IN
// does. The timer starts at the time of the scan IN rose in, not at zero.
#[case::et_clamps_at_pt_and_q_holds(TON_ENABLE, &[
    write("enable", 1), run(1_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
    run(3_000_000), expect("result", 0), expect("elapsed", Duration::seconds(2)),
    run(6_000_000), expect("result", 1), expect("elapsed", Duration::seconds(5)),
    run(9_000_000), expect("result", 1), expect("elapsed", Duration::seconds(5)),
    run(20_000_000), expect("result", 1), expect("elapsed", Duration::seconds(5)),
])]
// With PT zero, Q is FALSE in the scan IN rises in and TRUE in the next,
// even one at the same time.
#[case::zero_preset_reached_one_scan_after_edge(TON_PRESET, &[
    write("enable", 1), write("preset", Duration::ZERO),
    run(0), expect("result", 0),
    run(0), expect("result", 1), expect("elapsed", Duration::ZERO),
])]
// Elapsed time is measured from the start in microseconds, then cut to whole
// milliseconds: 999 us short of a millisecond counts for nothing.
#[case::elapsed_cut_to_whole_milliseconds(TON_PRESET, &[
    write("enable", 1), write("preset", Duration::milliseconds(2)),
    run(999), expect("elapsed", Duration::ZERO),
    run(1_998), expect("elapsed", Duration::ZERO),
    run(1_999), expect("elapsed", Duration::milliseconds(1)), expect("result", 0),
    run(2_998), expect("elapsed", Duration::milliseconds(1)), expect("result", 0),
    run(2_999), expect("elapsed", Duration::milliseconds(2)), expect("result", 1),
])]
// PT is read on every call: lowering it below the time already elapsed ends
// the delay at once, with ET at the new PT.
#[case::preset_lowered_while_timing(TON_PRESET, &[
    write("enable", 1), run(0),
    run(3_000_000), expect("result", 0), expect("elapsed", Duration::seconds(3)),
    write("preset", Duration::seconds(2)),
    run(4_000_000), expect("result", 1), expect("elapsed", Duration::seconds(2)),
])]
fn end_to_end_fb_ton(#[case] source: &str, #[case] steps: &[FbStep]) {
    drive_fb(source, &CompilerOptions::default(), steps);
}

#[test]
fn end_to_end_when_time_variable_then_debug_type_name_is_time() {
    let source = "
PROGRAM main
  VAR
    elapsed : TIME;
  END_VAR
  elapsed := T#5s;
END_PROGRAM
";
    let container = parse_and_compile(source, &CompilerOptions::default());
    let debug = container.debug_section.as_ref().unwrap();
    let elapsed_entry = debug
        .var_names
        .iter()
        .find(|e| e.name == "elapsed")
        .unwrap();
    assert_eq!(
        elapsed_entry.type_name, "TIME",
        "TIME variable should have type_name TIME, got {}",
        elapsed_entry.type_name
    );
}
