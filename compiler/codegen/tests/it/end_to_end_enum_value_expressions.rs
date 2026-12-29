//! End-to-end test for enumerated values written `Type#value` in an
//! expression: an assignment, a comparison, a condition and a call argument
//! each use the ordinal the value has in the enumeration written before it.

use crate::common::{member, Value};

e2e!(
    end_to_end_when_qualified_enumerated_values_in_expressions_then_uses_members,
    "TYPE COLOR : (RED, GREEN, BLUE); END_TYPE
TYPE LIGHT : (OFF, AMBER, GREEN); END_TYPE

FUNCTION CODE_OF : DINT
VAR_INPUT
    c : COLOR;
END_VAR
IF c = COLOR#BLUE THEN
    CODE_OF := 30;
ELSE
    CODE_OF := 10;
END_IF;
END_FUNCTION

PROGRAM main
VAR
    c : COLOR;
    l : LIGHT;
    same : DINT;
    named : DINT;
    positional : DINT;
END_VAR
c := COLOR#GREEN;
l := LIGHT#GREEN;
IF c = COLOR#GREEN THEN
    same := 1;
END_IF;
named := CODE_OF(c := COLOR#BLUE);
positional := CODE_OF(COLOR#RED);
END_PROGRAM",
    &[
        ("c", Value::from(member("GREEN"))),
        ("l", Value::from(member("GREEN"))),
        ("same", Value::from(1)),
        ("named", Value::from(30)),
        ("positional", Value::from(10))
    ],
);
