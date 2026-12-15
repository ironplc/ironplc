//! A bound that names a constant through a named global variable list
//! (`GVL.N`) round-trips as written, in an array, a subrange variable, a
//! subrange type, a structure field and a method's return type.

use super::common::*;

#[test]
fn write_to_string_when_bounds_name_list_constants_then_round_trips() {
    let source = "
TYPE
    T_Count : UINT(0..GVL.N);
    ST_Result : STRUCT
        Identity : UINT(GVL.A..GVL.N);
        Values : ARRAY[1..GVL.N] OF UINT(1..GVL.M);
    END_STRUCT;
END_TYPE

FUNCTION_BLOCK FB_Suite
VAR
    count : UINT(0..GVL.N) := 0;
    buffer : ARRAY[0..GVL.N - 1] OF BYTE;
END_VAR
METHOD GetCount : UINT(0..GVL.N)
GetCount := count;
END_METHOD
END_FUNCTION_BLOCK
";
    assert_round_trips(source, &CompilerOptions::from_dialect(Dialect::TwinCat));
}
