//! End-to-end tests for F_TRIG (falling edge detector) function block.
//!
//! Whether its first call with CLK FALSE is an edge is the behavior policy
//! `--policy-f-trig-first-call` (ADR-0049): `edge`, IEC 61131-3 table 45, is
//! the default, and the vendor profiles select `no-edge`.

use ironplc_parser::options::{CompilerOptions, FTrigFirstCall, Profile};
use rstest::rstest;

use crate::common::{drive_fb, expect, run, write, FbStep};

const PROGRAM: &str = "
PROGRAM main
  VAR
    edge : F_TRIG;
    clk : BOOL;
    result : BOOL;
  END_VAR
  edge(CLK := clk, Q => result);
END_PROGRAM
";

/// The default options with `--policy-f-trig-first-call first_call`.
fn options(first_call: FTrigFirstCall) -> CompilerOptions {
    CompilerOptions {
        policy_f_trig_first_call: first_call,
        ..CompilerOptions::default()
    }
}

#[rstest]
// Falling edge on CLK: Q pulses TRUE for one scan.
#[case::falling_edge(&[
    write("clk", 1), run(0), expect("result", 0),
    write("clk", 0), run(1), expect("result", 1),
])]
// CLK held FALSE after the edge: Q returns to FALSE on the next scan.
#[case::clk_stays_false(&[
    write("clk", 1), run(0),
    write("clk", 0), run(1), expect("result", 1),
    run(2), expect("result", 0),
])]
// A second falling edge makes Q pulse TRUE again.
#[case::second_falling_edge(&[
    write("clk", 1), run(0),
    write("clk", 0), run(1), expect("result", 1),
    write("clk", 1), run(2), expect("result", 0),
    write("clk", 0), run(3), expect("result", 1),
])]
fn end_to_end_fb_f_trig_when_either_policy_then_q_on_falling_edge(
    #[case] steps: &[FbStep],
    #[values(FTrigFirstCall::Edge, FTrigFirstCall::NoEdge)] first_call: FTrigFirstCall,
) {
    drive_fb(PROGRAM, &options(first_call), steps);
}

#[rstest]
// Table 45: the first call with CLK FALSE is an edge, and only that call.
#[case::edge(FTrigFirstCall::Edge, &[
    run(0), expect("result", 1),
    run(1), expect("result", 0),
    write("clk", 1), run(2), expect("result", 0),
    write("clk", 0), run(3), expect("result", 1),
])]
// Edition 1: no edge until CLK has been TRUE.
#[case::no_edge(FTrigFirstCall::NoEdge, &[
    run(0), expect("result", 0),
    run(1), expect("result", 0),
    write("clk", 1), run(2), expect("result", 0),
    write("clk", 0), run(3), expect("result", 1),
])]
fn end_to_end_fb_f_trig_when_first_call_clk_false_then_as_policy_says(
    #[case] first_call: FTrigFirstCall,
    #[case] steps: &[FbStep],
) {
    drive_fb(PROGRAM, &options(first_call), steps);
}

#[rstest]
#[case::ed2(Profile::Iec61131_3Ed2, 1)]
#[case::ed3(Profile::Iec61131_3Ed3, 1)]
#[case::rusty(Profile::Rusty, 0)]
#[case::codesys(Profile::Codesys, 0)]
#[case::twincat(Profile::TwinCat, 0)]
fn end_to_end_fb_f_trig_when_profile_then_first_call_as_it_selects(
    #[case] profile: Profile,
    #[case] first_q: i64,
) {
    drive_fb(
        PROGRAM,
        &CompilerOptions::from_profile(profile),
        &[run(0), expect("result", first_q)],
    );
}
