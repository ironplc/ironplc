//! End-to-end tests of `VAR_STAT` variables: each exists once for the whole
//! application, shared by every call of its function or method and every
//! instance of its function block, and starts with its initial value once.

use ironplc_parser::options::{CompilerOptions, Dialect};

use crate::common::run_scans;

fn options() -> CompilerOptions {
    CompilerOptions::from_dialect(Dialect::TwinCat)
}

/// Runs `source` for `scans` scans and compares each `(name, expected)`
/// after each scan: `expected[scan]` is the value after that scan.
fn assert_scans(source: &str, expected: &[(&str, &[i64])]) {
    let scans = expected.first().map_or(0, |(_, values)| values.len());
    run_scans(source, &options(), |session| {
        for scan in 0..scans {
            session.scan(0).unwrap();
            for (name, values) in expected {
                assert_eq!(
                    session.read(name),
                    values[scan],
                    "{name} after scan {}",
                    scan + 1
                );
            }
        }
    });
}

#[test]
fn end_to_end_when_function_var_stat_then_kept_across_calls_and_scans() {
    assert_scans(
        "
FUNCTION Counter : INT
VAR_STAT
    count : INT;
END_VAR
count := count + 1;
Counter := count;
END_FUNCTION
PROGRAM main
VAR r : INT; END_VAR
r := Counter();
r := Counter();
END_PROGRAM
",
        &[("r", &[2, 4, 6])],
    );
}

#[test]
fn end_to_end_when_var_stat_has_initial_value_then_starts_with_it_once() {
    assert_scans(
        "
FUNCTION Counter : DINT
VAR
    local : DINT := 100;
END_VAR
VAR_STAT
    count : DINT := 10;
END_VAR
count := count + 1;
local := local + 1;
Counter := count + local;
END_FUNCTION
PROGRAM main
VAR r : DINT; END_VAR
r := Counter();
END_PROGRAM
",
        // The `VAR` starts again at 100 on each call; the `VAR_STAT` does not.
        &[("r", &[112, 113, 114])],
    );
}

#[test]
fn end_to_end_when_two_functions_have_var_stat_of_same_name_then_each_has_its_own() {
    assert_scans(
        "
FUNCTION Up : INT
VAR_STAT n : INT; END_VAR
n := n + 1;
Up := n;
END_FUNCTION
FUNCTION Down : INT
VAR_STAT n : INT; END_VAR
n := n - 1;
Down := n;
END_FUNCTION
PROGRAM main
VAR up : INT; down : INT; END_VAR
up := Up();
down := Down();
END_PROGRAM
",
        &[("up", &[1, 2, 3]), ("down", &[-1, -2, -3])],
    );
}

#[test]
fn end_to_end_when_function_block_var_stat_then_shared_by_instances() {
    assert_scans(
        "
FUNCTION_BLOCK Tally
VAR_STAT shared : INT; END_VAR
VAR own : INT; END_VAR
VAR_OUTPUT total : INT; mine : INT; END_VAR
shared := shared + 1;
own := own + 1;
total := shared;
mine := own;
END_FUNCTION_BLOCK
PROGRAM main
VAR a : Tally; b : Tally; ra : INT; rb : INT; mine : INT; END_VAR
a();
b();
ra := a.total;
rb := b.total;
mine := a.mine;
END_PROGRAM
",
        &[("ra", &[1, 3, 5]), ("rb", &[2, 4, 6]), ("mine", &[1, 2, 3])],
    );
}

#[test]
fn end_to_end_when_method_var_stat_then_shared_by_instances() {
    assert_scans(
        "
FUNCTION_BLOCK Ticket
VAR_STAT issued : INT := 100; END_VAR
METHOD Next : INT
VAR_STAT calls : INT; END_VAR
calls := calls + 1;
issued := issued + 1;
Next := calls;
END_METHOD
METHOD Total : INT
Total := issued;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR a : Ticket; b : Ticket; ra : INT; rb : INT; total : INT; END_VAR
ra := a.Next();
rb := b.Next();
total := b.Total();
END_PROGRAM
",
        &[
            ("ra", &[1, 3, 5]),
            ("rb", &[2, 4, 6]),
            ("total", &[102, 104, 106]),
        ],
    );
}
