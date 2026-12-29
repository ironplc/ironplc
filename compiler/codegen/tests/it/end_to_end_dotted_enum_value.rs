//! End-to-end tests for enumerated values written `Type.value`
//! (`--allow-dotted-enum-value`): `Type.value` is the value `Type#value` is,
//! in an initial value, in a CASE label and in an expression.

use crate::common::{member, Value};
use ironplc_parser::options::CompilerOptions;

e2e_with!(
    end_to_end_when_dotted_enumerated_values_then_runs_as_hash_spelling,
    CompilerOptions {
        allow_dotted_enum_value: true,
        ..CompilerOptions::default()
    },
    "TYPE E_Mode : (idle, run, stop); END_TYPE

FUNCTION_BLOCK FB_Step
VAR_INPUT
    mode : E_Mode;
END_VAR
VAR_OUTPUT
    code : DINT;
END_VAR
CASE mode OF
    E_Mode.idle: code := 10;
    E_Mode.run: code := 20;
ELSE
    code := 30;
END_CASE;
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : E_Mode := E_Mode.run;
    n : E_Mode := E_Mode.stop;
    fb : FB_Step;
    a : DINT;
    b : DINT;
END_VAR
fb(mode := m);
a := fb.code;
fb(mode := n);
b := fb.code;
END_PROGRAM",
    &[
        ("m", Value::from(member("RUN"))),
        ("n", Value::from(member("STOP"))),
        ("a", Value::from(20)),
        ("b", Value::from(30))
    ],
);

// In an expression `Type.value` is read as a variable first; it is the
// enumerated value because `Type` is an enumeration and no variable of that
// name is in scope.
e2e_with!(
    end_to_end_when_dotted_enumerated_values_in_expressions_then_uses_members,
    CompilerOptions {
        allow_dotted_enum_value: true,
        ..CompilerOptions::default()
    },
    "TYPE E_Color : (red, green, blue); END_TYPE
TYPE S_Light : STRUCT c : E_Color; END_STRUCT; END_TYPE

FUNCTION CODE_OF : DINT
VAR_INPUT
    c : E_Color;
END_VAR
IF c = E_Color.blue THEN
    CODE_OF := 30;
ELSE
    CODE_OF := 10;
END_IF;
END_FUNCTION

PROGRAM main
VAR
    c : E_Color;
    light : S_Light := (c := E_Color.blue);
    lit : E_Color;
    same : DINT;
    named : DINT;
    positional : DINT;
END_VAR
c := E_Color.green;
lit := light.c;
IF c = E_Color.green THEN
    same := 1;
END_IF;
named := CODE_OF(c := E_Color.blue);
positional := CODE_OF(E_Color.red);
END_PROGRAM",
    &[
        ("c", Value::from(member("GREEN"))),
        ("lit", Value::from(member("BLUE"))),
        ("same", Value::from(1)),
        ("named", Value::from(30)),
        ("positional", Value::from(10))
    ],
);

// An empty CASE branch followed by a dotted label (`--allow-missing-semicolon`
// fills in the branch's `;`). Taking the empty branch runs nothing: neither
// the next branch nor ELSE.
e2e_with!(
    end_to_end_when_empty_case_branch_before_dotted_label_taken_then_runs_nothing,
    CompilerOptions {
        allow_dotted_enum_value: true,
        allow_missing_semicolon: true,
        ..CompilerOptions::default()
    },
    "TYPE E_Mode : (idle, run, stop); END_TYPE

PROGRAM main
VAR
    m : E_Mode := E_Mode.idle;
    n : DINT := 1;
    r : E_Mode := E_Mode.run;
    k : DINT := 1;
END_VAR
CASE m OF
    E_Mode.idle:
        (* nothing *)
    E_Mode.run:
        n := 2;
ELSE
    n := 3;
END_CASE;
CASE r OF
    E_Mode.idle:
        (* nothing *)
    E_Mode.run:
        k := 2;
ELSE
    k := 3;
END_CASE;
END_PROGRAM",
    &[("n", Value::from(1)), ("k", Value::from(2))],
);
