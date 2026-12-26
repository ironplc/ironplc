//! End-to-end tests of a `FOR` loop that counts with an element of an array
//! (`FOR o[1] := ...`, under `--allow-array-element-for-control`): the loop
//! runs the number of times its bounds give and leaves the element one step
//! past the end value, as a loop over a variable does (REQ-LOW-lowering-237).

use ironplc_parser::options::CompilerOptions;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_array_element_for_control: true,
        ..CompilerOptions::default()
    }
}

// The shape TcUnit's `AssertArray2dEquals_*` methods use: one element of a
// local array counts each dimension.
e2e_i32_with!(
    end_to_end_when_nested_loops_count_with_elements_then_runs_product_of_counts,
    options(),
    "
PROGRAM main
VAR
    o : ARRAY[1..2] OF DINT;
    n : DINT;
    a : DINT;
    b : DINT;
END_VAR
    FOR o[1] := 0 TO 3 DO
        FOR o[2] := 0 TO 2 DO
            n := n + 1;
        END_FOR;
    END_FOR;
    a := o[1];
    b := o[2];
END_PROGRAM
",
    &[("n", 12), ("a", 4), ("b", 3)],
);

// The body reads the element that counts, so each iteration sees its value.
e2e_i32_with!(
    end_to_end_when_body_reads_element_then_sees_each_value,
    options(),
    "
PROGRAM main
VAR
    o : ARRAY[1..3] OF DINT;
    total : DINT;
END_VAR
    FOR o[3] := 1 TO 4 DO
        total := total + o[3];
    END_FOR;
END_PROGRAM
",
    &[("total", 10)],
);

// A negative step counts down; an element narrower than its operation type
// is stored back at its own width.
e2e_i32_with!(
    end_to_end_when_element_counts_down_then_ends_below_end_value,
    options(),
    "
PROGRAM main
VAR
    o : ARRAY[0..1] OF INT;
    n : DINT;
    last : INT;
END_VAR
    FOR o[1] := 5 TO 1 BY -2 DO
        n := n + 1;
    END_FOR;
    last := o[1];
END_PROGRAM
",
    &[("n", 3), ("last", -1)],
);

// An element of a two-dimensional array counts, and the other elements are
// left as they were.
e2e_i32_with!(
    end_to_end_when_two_dimensional_element_counts_then_others_unchanged,
    options(),
    "
PROGRAM main
VAR
    m : ARRAY[1..2, 1..2] OF DINT := [7, 7, 7, 7];
    n : DINT;
    counted : DINT;
    other : DINT;
END_VAR
    FOR m[2, 1] := 1 TO 5 DO
        n := n + 1;
    END_FOR;
    counted := m[2, 1];
    other := m[1, 2];
END_PROGRAM
",
    &[("n", 5), ("counted", 6), ("other", 7)],
);

// `EXIT` leaves the loop with the element at the value it had then.
e2e_i32_with!(
    end_to_end_when_exit_in_body_then_element_keeps_value,
    options(),
    "
PROGRAM main
VAR
    o : ARRAY[1..2] OF DINT;
    stopped : DINT;
END_VAR
    FOR o[2] := 0 TO 10 DO
        IF o[2] = 4 THEN
            EXIT;
        END_IF;
    END_FOR;
    stopped := o[2];
END_PROGRAM
",
    &[("stopped", 4)],
);

// The array is a variable of a function block and of a function, as
// TcUnit's method locals are.
e2e_i32_with!(
    end_to_end_when_element_of_block_and_function_local_counts_then_runs,
    options(),
    "
FUNCTION_BLOCK Counter
VAR_OUTPUT n : DINT; END_VAR
VAR offset : ARRAY[1..2] OF DINT; END_VAR
    n := 0;
    FOR offset[1] := 1 TO 3 DO
        FOR offset[2] := 1 TO 2 DO
            n := n + 1;
        END_FOR;
    END_FOR;
END_FUNCTION_BLOCK
FUNCTION Count : DINT
VAR offset : ARRAY[1..2] OF DINT; END_VAR
    Count := 0;
    FOR offset[2] := 1 TO 7 DO
        Count := Count + 1;
    END_FOR;
END_FUNCTION
PROGRAM main
VAR
    c : Counter;
    fromBlock : DINT;
    fromFunction : DINT;
END_VAR
    c();
    fromBlock := c.n;
    fromFunction := Count();
END_PROGRAM
",
    &[("fromBlock", 6), ("fromFunction", 7)],
);
