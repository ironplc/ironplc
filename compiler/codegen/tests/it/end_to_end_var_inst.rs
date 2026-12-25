//! End-to-end tests for a method's `VAR_INST` variables, which each instance
//! of the block keeps between calls of the method.

use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

use crate::common::{assert_run_with, parse_and_compile, run_scans, Snapshot};

fn opts() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        allow_var_inst: true,
        ..CompilerOptions::default()
    }
}

/// A block whose `Advance` counts in a `VAR_INST` beside a `VAR`, and whose
/// `Other` counts in a `VAR_INST` of the same name.
const SEQUENCE: &str = "
FUNCTION_BLOCK FB_Seq
METHOD Advance : DINT
VAR_INST
    nStage : DINT;
END_VAR
VAR
    nLocal : DINT;
END_VAR
    nStage := nStage + 1;
    nLocal := nLocal + 1;
    Advance := nStage * 10 + nLocal;
END_METHOD
METHOD Other : DINT
VAR_INST
    nStage : DINT := 5;
END_VAR
    nStage := nStage + 1;
    Other := nStage;
END_METHOD
END_FUNCTION_BLOCK
";

#[rstest]
#[case::counts_across_calls_while_var_starts_again(
    "VAR s : FB_Seq; x : DINT; y : DINT; z : DINT; END_VAR
     x := s.Advance(); y := s.Advance(); z := s.Advance();",
    [11, 21, 31]
)]
#[case::each_instance_has_its_own(
    "VAR s : FB_Seq; t : FB_Seq; x : DINT; y : DINT; z : DINT; END_VAR
     x := s.Advance(); y := s.Advance(); z := t.Advance();",
    [11, 21, 11]
)]
#[case::each_method_has_its_own_and_initial_value_is_given_once(
    "VAR s : FB_Seq; x : DINT; y : DINT; z : DINT; END_VAR
     x := s.Other(); y := s.Advance(); z := s.Other();",
    [6, 11, 7]
)]
#[case::copy_of_instance_copies_it(
    "VAR s : FB_Seq; t : FB_Seq; x : DINT; y : DINT; z : DINT; END_VAR
     x := s.Advance(); y := s.Advance(); t := s; z := t.Advance();",
    [11, 21, 31]
)]
fn end_to_end_when_method_has_var_inst_then_keeps_value(
    #[case] program: &str,
    #[case] expected: [i32; 3],
) {
    let source = format!("{SEQUENCE}PROGRAM main\n{program}\nEND_PROGRAM\n");

    let snapshot = Snapshot::run(&source, &opts());

    let actual = ["x", "y", "z"].map(|name| snapshot.read_as::<i32>(name));
    assert_eq!(actual, expected);
}

#[test]
fn end_to_end_when_var_inst_has_name_of_block_variable_then_method_uses_its_own() {
    let source = "
FUNCTION_BLOCK FB_A
VAR
    n : DINT := 100;
END_VAR
METHOD M : DINT
VAR_INST
    n : DINT := 1;
END_VAR
    n := n + 1;
    M := n;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR
    fb : FB_A;
    x : DINT;
    y : DINT;
END_VAR
x := fb.M();
y := fb.n;
END_PROGRAM
";

    let snapshot = Snapshot::run(source, &opts());

    assert_eq!(snapshot.read_as::<i32>("x"), 2);
    assert_eq!(snapshot.read_as::<i32>("y"), 100);
}

/// A block whose `Next` counts from 5 in a `VAR_INST`, which a block that
/// extends it inherits.
const BASE: &str = "
FUNCTION_BLOCK FB_Base
METHOD Next : DINT
VAR_INST
    n : DINT := 5;
END_VAR
    n := n + 1;
    Next := n;
END_METHOD
END_FUNCTION_BLOCK
";

#[rstest]
#[case::inherited_method_starts_with_initial_value_and_keeps_its_own(
    "FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
     VAR extra : DINT := 7; END_VAR
     END_FUNCTION_BLOCK
     PROGRAM main
     VAR b : FB_Base; d : FB_Derived; x : DINT; y : DINT; z : DINT; END_VAR
     x := b.Next(); y := d.Next(); z := d.Next();
     END_PROGRAM",
    [6, 6, 7]
)]
#[case::overriding_method_has_its_own_beside_the_overridden(
    "FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
     METHOD Next : DINT
     VAR_INST n : DINT := 100; END_VAR
     n := n + 1;
     Next := n * 1000 + SUPER^.Next();
     END_METHOD
     END_FUNCTION_BLOCK
     PROGRAM main
     VAR d : FB_Derived; x : DINT; y : DINT; z : DINT; END_VAR
     x := d.Next(); y := d.Next(); z := d.Next();
     END_PROGRAM",
    [101_006, 102_007, 103_008]
)]
fn end_to_end_when_block_extends_block_with_var_inst_then_instance_holds_both(
    #[case] derived: &str,
    #[case] expected: [i32; 3],
) {
    let [x, y, z] = expected;

    assert_run_with(
        &format!("{BASE}{derived}"),
        &opts(),
        &[("x", x), ("y", y), ("z", z)],
    );
}

#[rstest]
#[case::array("v : ARRAY[1..3] OF DINT := [1, 2, 3];", "v[2] := v[2] + 1; M := v[2];", [3, 4])]
#[case::structure("v : ST_Pair;", "v.b := v.b + 1; M := v.b;", [5, 6])]
#[case::string("v : STRING := 'ab';", "v := CONCAT(v, 'c'); M := LEN(v);", [3, 4])]
#[case::function_block("v : FB_Sum;", "v(amount := 3); M := v.total;", [13, 16])]
fn end_to_end_when_var_inst_is_not_elementary_then_keeps_value(
    #[case] declaration: &str,
    #[case] body: &str,
    #[case] expected: [i32; 2],
) {
    let source = format!(
        "TYPE ST_Pair : STRUCT a : DINT; b : DINT := 4; END_STRUCT; END_TYPE
         FUNCTION_BLOCK FB_Sum
         VAR_INPUT amount : DINT; END_VAR
         VAR_OUTPUT total : DINT := 10; END_VAR
         total := total + amount;
         END_FUNCTION_BLOCK
         FUNCTION_BLOCK FB_A
         METHOD M : DINT
         VAR_INST {declaration} END_VAR
         {body}
         END_METHOD
         END_FUNCTION_BLOCK
         PROGRAM main
         VAR fb : FB_A; other : FB_A; x : DINT; y : DINT; z : DINT; END_VAR
         x := fb.M(); y := fb.M(); z := other.M();
         END_PROGRAM"
    );
    let [first, second] = expected;

    assert_run_with(
        &source,
        &opts(),
        &[("x", first), ("y", second), ("z", first)],
    );
}

#[test]
fn end_to_end_when_var_inst_is_timer_then_times_across_scans() {
    let source = "
FUNCTION_BLOCK FB_A
METHOD Elapsed : BOOL
VAR_INST
    timer : TON;
END_VAR
    timer(IN := TRUE, PT := T#50ms);
    Elapsed := timer.Q;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR
    fb : FB_A;
    done : BOOL;
END_VAR
done := fb.Elapsed();
END_PROGRAM
";

    run_scans(source, &opts(), |session| {
        session.scan(0).unwrap();
        assert_eq!(session.read("done"), false);
        session.scan(20_000).unwrap();
        assert_eq!(session.read("done"), false);
        session.scan(60_000).unwrap();
        assert_eq!(session.read("done"), true);
    });
}

#[test]
fn end_to_end_when_var_inst_then_debug_names_field_after_block_and_method() {
    let source = format!(
        "{SEQUENCE}PROGRAM main\nVAR s : FB_Seq; x : DINT; END_VAR\nx := s.Advance();\nEND_PROGRAM\n"
    );

    let container = parse_and_compile(&source, &opts());

    let debug = container.debug_section.as_ref().unwrap();
    assert!(debug
        .var_names
        .iter()
        .any(|entry| entry.name == "FB_Seq.Advance.nStage"));
}
