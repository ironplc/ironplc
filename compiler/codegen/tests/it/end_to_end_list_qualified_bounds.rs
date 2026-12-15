//! End-to-end tests of types sized by a global variable list's constants
//! (`ARRAY[1..GVL.N]`, `UINT(0..GVL.N)`), as TcUnit sizes its result
//! arrays from `GVL_Param_TcUnit`. Each object is read from TwinCAT XML,
//! analyzed, compiled and run.

use crate::end_to_end_global_variable_list::{gvl, main_program, run};

/// A `qualified_only` list sizing the program's types.
fn param_list() -> (String, String) {
    gvl(
        "GVL_Param",
        "{attribute 'qualified_only'}
VAR_GLOBAL CONSTANT
\tMaxCount : UINT := 4;
\tFirst : INT := 2;
END_VAR",
    )
}

#[test]
fn end_to_end_when_array_sized_by_list_constant_then_last_element_holds_value() {
    let snapshot = run(&[
        param_list(),
        main_program(
            "\taValues : ARRAY[1..GVL_Param.MaxCount] OF DINT;
\taBuffer : ARRAY[0..GVL_Param.MaxCount - 1] OF DINT;
\tnSum : DINT;",
            "aValues[1] := 10;
aValues[4] := 40;
aBuffer[0] := 1;
aBuffer[3] := 3;
nSum := aValues[1] + aValues[4] + aBuffer[0] + aBuffer[3];",
        ),
    ]);

    assert_eq!(54, snapshot.read_as::<i32>("nSum"));
}

#[test]
fn end_to_end_when_subrange_bounded_by_list_constants_then_holds_value_in_range() {
    let snapshot = run(&[
        param_list(),
        main_program(
            "\tnCount : UINT(0..GVL_Param.MaxCount) := 0;
\tnPos : INT(GVL_Param.First..10);
\tnResult : DINT;",
            "nCount := 4;
nResult := UINT_TO_DINT(nCount) * 100 + INT_TO_DINT(nPos);",
        ),
    ]);

    // A subrange variable with no initial value starts at its lower bound.
    assert_eq!(402, snapshot.read_as::<i32>("nResult"));
}
