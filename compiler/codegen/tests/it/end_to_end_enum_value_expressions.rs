//! End-to-end test for enumerated values written `Type#value` in an
//! expression: an assignment, a comparison, a condition and a call argument
//! each use the ordinal the value has in the enumeration written before it.

e2e_i32!(
    end_to_end_when_qualified_enumerated_values_in_expressions_then_uses_ordinals,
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
        ("c", 1),
        ("l", 2),
        ("same", 1),
        ("named", 30),
        ("positional", 10)
    ],
);
