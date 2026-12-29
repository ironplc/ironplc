//! End-to-end tests of the TP pulse timer's behaviour.
//!
//! These tests compile IEC 61131-3 source with a TP instance and drive it
//! across scans, checking `Q` and `ET` against the TP timing diagram
//! (IEC 61131-3 ed.3 table 46, ed.2 figure 15): only a rising edge of `IN`
//! starts a pulse, which runs for `PT` whatever `IN` does meanwhile. After
//! the pulse, `ET` holds `PT` while `IN` is still TRUE and is zero once `IN`
//! is FALSE; `IN` held TRUE starts no second pulse.
//!
//! TIME values are 32-bit signed integers in milliseconds.
//! The VM cycle_time is in microseconds; timer intrinsics convert to ms internally.

use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

use crate::common::{assert_timer_trace, drive_fb, expect, run, write, Duration, FbStep};

const TP_IN_TRUE: &str = "
PROGRAM main
  VAR
    timer : TP;
    result : BOOL;
  END_VAR
  timer(IN := TRUE, PT := T#5s, Q => result);
END_PROGRAM
";

const TP_ET: &str = "
PROGRAM main
  VAR
    timer : TP;
    elapsed : TIME;
  END_VAR
  timer(IN := TRUE, PT := T#10s, ET => elapsed);
END_PROGRAM
";

const TP_ENABLE_Q_ET: &str = "
PROGRAM main
  VAR
    timer : TP;
    enable : BOOL;
    result : BOOL;
    elapsed : TIME;
  END_VAR
  timer(IN := enable, PT := T#5s, Q => result, ET => elapsed);
END_PROGRAM
";

const TP_PRESET: &str = "
PROGRAM main
  VAR_INPUT
    preset : TIME := T#5s;
  END_VAR
  VAR
    timer : TP;
    enable : BOOL;
    result : BOOL;
    elapsed : TIME;
  END_VAR
  timer(IN := enable, PT := preset, Q => result, ET => elapsed);
END_PROGRAM
";

const TP_TWO: &str = "
PROGRAM main
  VAR
    timer1 : TP;
    timer2 : TP;
    enable : BOOL;
    q1 : BOOL;
    q2 : BOOL;
  END_VAR
  timer1(IN := enable, PT := T#3s, Q => q1);
  timer2(IN := enable, PT := T#7s, Q => q2);
END_PROGRAM
";

#[rstest]
// Pulse starts on the rising edge: Q TRUE.
#[case::triggered(TP_IN_TRUE, &[run(0), expect("result", 1)])]
// Within PT the pulse stays TRUE.
#[case::before_pt(TP_IN_TRUE, &[run(0), run(2_000_000), expect("result", 1)])]
// Past PT the pulse ends: Q FALSE.
#[case::after_pt(TP_IN_TRUE, &[run(0), run(6_000_000), expect("result", 0)])]
// ET reports 3s of pulse elapsed.
#[case::reads_et(TP_ET, &[run(0), run(3_000_000), expect("elapsed", Duration::seconds(3))])]
// IN falling during the pulse does not cut it short. The pulse ends with IN
// FALSE, so ET is zero from the scan the pulse ends in.
#[case::in_falls_during_pulse(TP_ENABLE_Q_ET, &[
    write("enable", 1), run(0), expect("result", 1),
    write("enable", 0), run(2_000_000), expect("result", 1), expect("elapsed", Duration::seconds(2)),
    run(4_000_000), expect("result", 1), expect("elapsed", Duration::seconds(4)),
    run(6_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
    run(7_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
])]
// ET == PT exactly: pulse has ended, Q FALSE.
#[case::at_exact_pt(TP_IN_TRUE, &[run(0), run(5_000_000), expect("result", 0)])]
// Two TP timers with different PT run independently.
#[case::two_timers(TP_TWO, &[
    write("enable", 1), run(0), expect("q1", 1), expect("q2", 1),
    write("enable", 0),
    run(4_000_000), expect("q1", 0), expect("q2", 1),
    run(8_000_000), expect("q1", 0), expect("q2", 0),
])]
// After the pulse, ET is zero while IN is FALSE. IN rising again starts a
// new pulse, with ET counting from zero.
#[case::new_pulse_after_in_falls_and_rises(TP_ENABLE_Q_ET, &[
    write("enable", 1), run(0), expect("result", 1),
    write("enable", 0), run(6_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
    run(7_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
    write("enable", 1), run(8_000_000), expect("result", 1), expect("elapsed", Duration::ZERO),
    run(10_000_000), expect("result", 1), expect("elapsed", Duration::seconds(2)),
])]
// IN never TRUE: no rising edge, so no pulse.
#[case::in_never_true(TP_ENABLE_Q_ET, &[
    run(0), expect("result", 0), expect("elapsed", Duration::ZERO),
    run(6_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
])]
// IN held TRUE past PT: one pulse, then Q stays FALSE and ET holds PT for as
// long as IN stays TRUE. Holding IN is not a new rising edge.
#[case::in_held_true_past_pt(TP_ENABLE_Q_ET, &[
    write("enable", 1),
    run(0), expect("result", 1), expect("elapsed", Duration::ZERO),
    run(6_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
    run(7_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
    run(30_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
])]
// IN falling after the pulse: ET returns to zero, and Q stays FALSE.
#[case::in_falls_after_pulse(TP_ENABLE_Q_ET, &[
    write("enable", 1), run(0),
    run(6_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
    write("enable", 0), run(8_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
    run(9_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
])]
// A rising edge during the pulse is ignored: the pulse is not restarted or
// lengthened, and IN still TRUE when it ends holds ET at PT with no new pulse.
#[case::rising_edge_during_pulse_ignored(TP_ENABLE_Q_ET, &[
    write("enable", 1), run(0),
    write("enable", 0), run(1_000_000),
    write("enable", 1), run(2_000_000), expect("result", 1), expect("elapsed", Duration::seconds(2)),
    run(5_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
    run(8_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
])]
// IN rising in the very scan the pulse ends: the timing diagram leaves this
// open. IN is read when the pulse ends, so the rise is not a new pulse: ET
// holds PT, and the next pulse needs IN to fall and rise again.
#[case::in_rises_in_scan_pulse_ends(TP_ENABLE_Q_ET, &[
    write("enable", 1), run(0),
    write("enable", 0), run(2_000_000), expect("result", 1),
    write("enable", 1), run(5_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
    run(6_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
    write("enable", 0), run(7_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
    write("enable", 1), run(8_000_000), expect("result", 1), expect("elapsed", Duration::ZERO),
])]
// With PT zero, Q is TRUE in the scan IN rises in and FALSE in the next,
// even one at the same time: the same one-scan step as TON and TOF.
#[case::zero_preset_ends_one_scan_after_edge(TP_PRESET, &[
    write("enable", 1), write("preset", Duration::ZERO),
    run(0), expect("result", 1),
    run(0), expect("result", 0), expect("elapsed", Duration::ZERO),
])]
// Elapsed time is measured from the rising edge in microseconds, then cut to
// whole milliseconds: 999 us short of a millisecond counts for nothing.
#[case::elapsed_cut_to_whole_milliseconds(TP_PRESET, &[
    write("enable", 1), write("preset", Duration::milliseconds(2)),
    run(999), expect("elapsed", Duration::ZERO),
    run(1_998), expect("elapsed", Duration::ZERO),
    run(1_999), expect("elapsed", Duration::milliseconds(1)), expect("result", 1),
    run(2_998), expect("elapsed", Duration::milliseconds(1)), expect("result", 1),
    run(2_999), expect("elapsed", Duration::milliseconds(2)), expect("result", 0),
])]
// PT is read on every call: lowering it below the time already elapsed ends
// the pulse at once, with ET at the new PT while IN is still TRUE.
#[case::preset_lowered_while_pulsing(TP_PRESET, &[
    write("enable", 1), run(0),
    run(3_000_000), expect("result", 1), expect("elapsed", Duration::seconds(3)),
    write("preset", Duration::seconds(2)),
    run(4_000_000), expect("result", 0), expect("elapsed", Duration::seconds(2)),
])]
// PT is read on every call: raising it while pulsing lengthens the pulse to
// the new PT, measured from the same rising edge.
#[case::preset_raised_while_pulsing(TP_PRESET, &[
    write("enable", 1), run(0),
    run(3_000_000), expect("result", 1), expect("elapsed", Duration::seconds(3)),
    write("preset", Duration::seconds(8)),
    run(6_000_000), expect("result", 1), expect("elapsed", Duration::seconds(6)),
    run(8_000_000), expect("result", 0), expect("elapsed", Duration::seconds(8)),
])]
fn end_to_end_fb_tp(#[case] source: &str, #[case] steps: &[FbStep]) {
    drive_fb(source, &CompilerOptions::default(), steps);
}

/// `in` is an input of the program and `q` and `et` copy the timer's outputs.
const TP_TRACE: &str = "
PROGRAM main
  VAR_INPUT  in : BOOL; END_VAR
  VAR_OUTPUT q : BOOL; et : TIME; END_VAR
  VAR timer : TP; END_VAR
  timer(IN := in, PT := T#300ms);
  q  := timer.Q;
  et := timer.ET;
END_PROGRAM
";

#[test]
fn end_to_end_fb_tp_when_driven_through_timing_diagram_then_q_and_et_match_every_scan() {
    assert_timer_trace(
        TP_TRACE,
        &[
            // Idle from the start: no pulse.
            (false, false, 0),
            // Rising edge: a pulse of PT, with IN held TRUE throughout.
            (true, true, 0),
            (true, true, 100),
            (true, true, 200),
            (true, false, 300),
            // IN still TRUE: ET holds PT and no second pulse starts.
            (true, false, 300),
            // IN falls after the pulse: ET returns to zero.
            (false, false, 0),
            // A pulse that ignores IN falling and rising again during it, and
            // ends with IN TRUE.
            (true, true, 0),
            (false, true, 100),
            (true, true, 200),
            (true, false, 300),
            (false, false, 0),
            (false, false, 0),
            // A pulse that ends with IN FALSE: ET is zero at once.
            (true, true, 0),
            (false, true, 100),
            (false, true, 200),
            (false, false, 0),
            (false, false, 0),
        ],
    );
}
