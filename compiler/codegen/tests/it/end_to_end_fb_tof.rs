//! End-to-end tests of the TOF off-delay timer's behaviour.
//!
//! These tests compile IEC 61131-3 source with a TOF instance and drive it
//! across scans, checking `Q` and `ET` against the TOF timing diagram
//! (IEC 61131-3 ed.3 table 46, ed.2 figure 15): `Q` is FALSE until `IN` is
//! first TRUE, follows `IN` while it is TRUE, and stays TRUE for `PT` after a
//! falling edge of `IN`. Only a falling edge starts the off-delay, so `IN`
//! being FALSE from the start never does.
//!
//! TIME values are 32-bit signed integers in milliseconds.
//! The VM cycle_time is in microseconds; timer intrinsics convert to ms internally.

use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

use crate::common::{drive_fb, expect, run, run_scans, write, Duration, FbStep};

const TOF_IN_TRUE: &str = "
PROGRAM main
  VAR
    timer : TOF;
    result : BOOL;
  END_VAR
  timer(IN := TRUE, PT := T#5s, Q => result);
END_PROGRAM
";

const TOF_ENABLE: &str = "
PROGRAM main
  VAR
    timer : TOF;
    enable : BOOL;
    result : BOOL;
  END_VAR
  timer(IN := enable, PT := T#5s, Q => result);
END_PROGRAM
";

const TOF_ENABLE_ET: &str = "
PROGRAM main
  VAR
    timer : TOF;
    enable : BOOL;
    elapsed : TIME;
  END_VAR
  timer(IN := enable, PT := T#10s, ET => elapsed);
END_PROGRAM
";

const TOF_ENABLE_Q_ET: &str = "
PROGRAM main
  VAR
    timer : TOF;
    enable : BOOL;
    result : BOOL;
    elapsed : TIME;
  END_VAR
  timer(IN := enable, PT := T#5s, Q => result, ET => elapsed);
END_PROGRAM
";

const TOF_PRESET: &str = "
PROGRAM main
  VAR
    timer : TOF;
    enable : BOOL;
    preset : TIME := T#5s;
    result : BOOL;
    elapsed : TIME;
  END_VAR
  timer(IN := enable, PT := preset, Q => result, ET => elapsed);
END_PROGRAM
";

const TOF_TWO: &str = "
PROGRAM main
  VAR
    timer1 : TOF;
    timer2 : TOF;
    enable : BOOL;
    q1 : BOOL;
    q2 : BOOL;
  END_VAR
  timer1(IN := enable, PT := T#3s, Q => q1);
  timer2(IN := enable, PT := T#7s, Q => q2);
END_PROGRAM
";

#[rstest]
// IN TRUE: Q is TRUE immediately.
#[case::in_true(TOF_IN_TRUE, &[run(0), expect("result", 1)])]
// IN never TRUE: there is no falling edge, so no off-delay. Q stays FALSE and
// ET stays zero, within PT of the start and long after it (issue 2545).
#[case::in_never_true(TOF_ENABLE_Q_ET, &[
    run(0), expect("result", 0), expect("elapsed", Duration::ZERO),
    run(1_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
    run(4_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
    run(6_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
    run(30_000_000), expect("result", 0), expect("elapsed", Duration::ZERO),
])]
// IN FALSE from the start, then TRUE: Q follows IN at once, and the delay
// is timed from the later falling edge, not from the start.
#[case::first_rising_edge_after_start(TOF_ENABLE_Q_ET, &[
    run(0), expect("result", 0),
    run(2_000_000), expect("result", 0),
    write("enable", 1), run(4_000_000), expect("result", 1), expect("elapsed", Duration::ZERO),
    write("enable", 0), run(6_000_000), expect("result", 1), expect("elapsed", Duration::ZERO),
    run(10_000_000), expect("result", 1), expect("elapsed", Duration::seconds(4)),
    run(11_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
])]
// While IN stays TRUE, Q stays TRUE and ET stays zero, however long.
#[case::in_held_true(TOF_ENABLE_Q_ET, &[
    write("enable", 1),
    run(0), expect("result", 1), expect("elapsed", Duration::ZERO),
    run(3_000_000), expect("result", 1), expect("elapsed", Duration::ZERO),
    run(30_000_000), expect("result", 1), expect("elapsed", Duration::ZERO),
])]
// In the scan IN falls in, Q is still TRUE and ET is zero.
#[case::falling_edge_scan(TOF_ENABLE_Q_ET, &[
    write("enable", 1), run(0),
    write("enable", 0), run(1_000_000), expect("result", 1), expect("elapsed", Duration::ZERO),
])]
// After the falling edge, Q stays TRUE while still within PT.
#[case::in_false_before_pt(TOF_ENABLE, &[
    write("enable", 1), run(0), expect("result", 1),
    write("enable", 0), run(1_000_000),
    run(3_000_000), expect("result", 1),
])]
// Past PT after the falling edge: Q goes FALSE.
#[case::in_false_after_pt(TOF_ENABLE, &[
    write("enable", 1), run(0),
    write("enable", 0), run(1_000_000),
    run(7_000_000), expect("result", 0),
])]
// ET reports 3s of off-delay elapsed.
#[case::reads_et(TOF_ENABLE_ET, &[
    write("enable", 1), run(0),
    write("enable", 0), run(1_000_000),
    run(4_000_000), expect("elapsed", Duration::seconds(3)),
])]
// IN rising during timing resets; a new falling edge restarts the delay.
#[case::in_rises_resets(TOF_ENABLE_Q_ET, &[
    write("enable", 1), run(0), expect("result", 1),
    write("enable", 0), run(1_000_000),
    run(3_000_000), expect("result", 1),
    write("enable", 1), run(4_000_000), expect("result", 1), expect("elapsed", Duration::ZERO),
    write("enable", 0), run(5_000_000),
    run(8_000_000), expect("result", 1),
    run(11_000_000), expect("result", 0),
])]
// ET == PT exactly: Q is FALSE.
#[case::at_exact_pt(TOF_ENABLE, &[
    write("enable", 1), run(0),
    write("enable", 0), run(1_000_000),
    run(6_000_000), expect("result", 0),
])]
// Two TOF timers with different PT run independently.
#[case::two_timers(TOF_TWO, &[
    write("enable", 1), run(0), expect("q1", 1), expect("q2", 1),
    write("enable", 0), run(1_000_000),
    run(5_000_000), expect("q1", 0), expect("q2", 1),
    run(9_000_000), expect("q1", 0), expect("q2", 0),
])]
// Once the delay has run out, Q stays FALSE and ET stays at PT for as long
// as IN stays FALSE.
#[case::q_and_et_hold_after_delay(TOF_ENABLE_Q_ET, &[
    write("enable", 1), run(0),
    write("enable", 0), run(1_000_000),
    run(7_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
    run(9_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
    run(30_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
])]
// IN rising after the delay has run out: Q is TRUE and ET zero again, and
// the next falling edge times a whole new delay.
#[case::in_rises_after_delay_ran_out(TOF_ENABLE_Q_ET, &[
    write("enable", 1), run(0),
    write("enable", 0), run(1_000_000),
    run(7_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
    write("enable", 1), run(8_000_000), expect("result", 1), expect("elapsed", Duration::ZERO),
    write("enable", 0), run(9_000_000), expect("result", 1), expect("elapsed", Duration::ZERO),
    run(13_000_000), expect("result", 1), expect("elapsed", Duration::seconds(4)),
    run(14_000_000), expect("result", 0), expect("elapsed", Duration::seconds(5)),
])]
// With PT zero, Q is still TRUE in the scan IN falls in and FALSE in the
// next, even one at the same time: the same one-scan step as TON.
#[case::zero_preset_reached_one_scan_after_edge(TOF_PRESET, &[
    write("enable", 1), write("preset", Duration::ZERO),
    run(0), expect("result", 1),
    write("enable", 0), run(0), expect("result", 1),
    run(0), expect("result", 0), expect("elapsed", Duration::ZERO),
])]
// Elapsed time is measured from the falling edge in microseconds, then cut
// to whole milliseconds: 999 us short of a millisecond counts for nothing.
#[case::elapsed_cut_to_whole_milliseconds(TOF_PRESET, &[
    write("enable", 1), write("preset", Duration::milliseconds(2)), run(0),
    write("enable", 0),
    run(999), expect("elapsed", Duration::ZERO),
    run(1_998), expect("elapsed", Duration::ZERO),
    run(1_999), expect("elapsed", Duration::milliseconds(1)), expect("result", 1),
    run(2_998), expect("elapsed", Duration::milliseconds(1)), expect("result", 1),
    run(2_999), expect("elapsed", Duration::milliseconds(2)), expect("result", 0),
])]
// PT is read on every call: lowering it below the time already elapsed ends
// the delay at once, with ET at the new PT.
#[case::preset_lowered_while_timing(TOF_PRESET, &[
    write("enable", 1), run(0),
    write("enable", 0), run(1_000_000),
    run(4_000_000), expect("result", 1), expect("elapsed", Duration::seconds(3)),
    write("preset", Duration::seconds(2)),
    run(5_000_000), expect("result", 0), expect("elapsed", Duration::seconds(2)),
])]
fn end_to_end_fb_tof(#[case] source: &str, #[case] steps: &[FbStep]) {
    drive_fb(source, &CompilerOptions::default(), steps);
}

/// The reproducer of issue 2545, verbatim: `in` is an input of the program
/// and `q` and `et` copy the timer's outputs.
const TOF_TRACE: &str = "
PROGRAM main
  VAR_INPUT  in : BOOL; END_VAR
  VAR_OUTPUT q : BOOL; et : TIME; END_VAR
  VAR timer : TOF; END_VAR
  timer(IN := in, PT := T#200ms);
  q  := timer.Q;
  et := timer.ET;
END_PROGRAM
";

/// Drives [`TOF_TRACE`] one scan per row of `trace`, 100 ms apart, writing
/// `in` before the scan and checking `q` and `et` after it.
///
/// Each row is (`in`, expected `q`, expected `et` in milliseconds).
fn assert_tof_trace(trace: &[(bool, bool, i64)]) {
    run_scans(TOF_TRACE, &CompilerOptions::default(), |session| {
        for (cycle, &(input, q, et)) in trace.iter().enumerate() {
            session.write("in", input);
            session.scan(cycle as u64 * 100_000).unwrap();
            assert_eq!(session.read("q"), q, "q in cycle {cycle}");
            assert_eq!(
                session.read("et"),
                Duration::milliseconds(et),
                "et in cycle {cycle}"
            );
        }
    });
}

#[test]
fn end_to_end_fb_tof_when_in_false_from_start_then_q_false_until_first_rising_edge() {
    // The trace of issue 2545: `in` left at its initial FALSE.
    assert_tof_trace(&[(false, false, 0), (false, false, 0), (false, false, 0)]);
}

#[test]
fn end_to_end_fb_tof_when_driven_through_timing_diagram_then_q_and_et_match_every_scan() {
    assert_tof_trace(&[
        // Idle from the start: no off-delay.
        (false, false, 0),
        (false, false, 0),
        (false, false, 0),
        // IN TRUE: Q follows it, ET stays zero.
        (true, true, 0),
        (true, true, 0),
        // Falling edge: the delay starts and runs out at PT.
        (false, true, 0),
        (false, true, 100),
        (false, false, 200),
        (false, false, 200),
        // IN TRUE again, then a delay that a rising edge aborts.
        (true, true, 0),
        (false, true, 0),
        (false, true, 100),
        (true, true, 0),
        // The next falling edge times a whole delay.
        (false, true, 0),
        (false, true, 100),
        (false, false, 200),
        (false, false, 200),
    ]);
}
