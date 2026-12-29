//! A function, method or property whose return type is a subrange spelled
//! in place (`--allow-subrange-return-type`, `FUNCTION F : UINT(0..10)`)
//! returns its value as one returning a named subrange does: the result
//! starts at the lower bound and is stored at the width of the base type.

use ironplc_parser::options::{CompilerOptions, Dialect};

use crate::common::Snapshot;

fn options() -> CompilerOptions {
    CompilerOptions {
        allow_subrange_return_type: true,
        allow_fb_inheritance: true,
        allow_property: true,
        ..CompilerOptions::default()
    }
}

#[test]
fn end_to_end_when_function_returns_subrange_then_caller_gets_value() {
    let source = "
FUNCTION F : UINT(0..10)
    F := 7;
END_FUNCTION
PROGRAM main
VAR
    x : UINT;
END_VAR
    x := F();
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options());

    assert_eq!(snapshot.read_as::<i32>("x"), 7);
}

#[test]
fn end_to_end_when_function_returns_subrange_unassigned_then_result_is_lower_bound() {
    let source = "
FUNCTION F : INT(5..10)
VAR
    unused : INT;
END_VAR
    unused := 1;
END_FUNCTION
PROGRAM main
VAR
    x : INT;
END_VAR
    x := F();
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options());

    assert_eq!(snapshot.read_as::<i32>("x"), 5);
}

#[test]
fn end_to_end_when_function_returns_lint_subrange_then_result_is_64_bits() {
    let source = "
FUNCTION F : LINT(0..10000000000)
    F := 4294967297;
END_FUNCTION
PROGRAM main
VAR
    x : LINT;
END_VAR
    x := F();
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options());

    assert_eq!(snapshot.read_as::<i64>("x"), 4294967297);
}

#[test]
fn end_to_end_when_method_returns_subrange_with_constant_bound_then_caller_gets_value() {
    let source = "
VAR_GLOBAL CONSTANT
    MaxN : UINT := 100;
END_VAR
FUNCTION_BLOCK FB_A
VAR
    n : UINT(0..MaxN) := 42;
END_VAR
METHOD GetN : UINT(0..MaxN)
    GetN := n;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR
    fb : FB_A;
    x : UINT;
END_VAR
    x := fb.GetN();
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &CompilerOptions::from_dialect(Dialect::TwinCat));

    assert_eq!(snapshot.read_as::<i32>("x"), 42);
}

/// Property accessors are not compiled yet for any type (nothing can call
/// them), so this checks that declaring a property of a subrange type does
/// not disturb the block's fields or methods.
#[test]
fn end_to_end_when_fb_declares_subrange_property_then_methods_and_fields_still_work() {
    let source = "
FUNCTION_BLOCK FB_A
VAR
    stored : UINT(0..10) := 4;
END_VAR
PROPERTY Level : UINT(0..10)
GET
    Level := stored;
END_GET
SET
    stored := Level;
END_SET
END_PROPERTY
METHOD GetStored : UINT(0..10)
    GetStored := stored;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR
    fb : FB_A;
    x : UINT;
END_VAR
    x := fb.GetStored();
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options());

    assert_eq!(snapshot.read_as::<i32>("x"), 4);
}

/// The shape TcUnit's `FB_Test.GetTestOrder` has, under the dialect TcUnit
/// is written for.
#[test]
fn end_to_end_when_twincat_method_returns_subrange_then_runs() {
    let source = "
FUNCTION_BLOCK FB_A
VAR
    order : UINT(0..10) := 3;
END_VAR
METHOD INTERNAL GetOrder : UINT(0..10);
    GetOrder := order;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR
    fb : FB_A;
    x : UINT;
END_VAR
    x := fb.GetOrder();
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &CompilerOptions::from_dialect(Dialect::TwinCat));

    assert_eq!(snapshot.read_as::<i32>("x"), 3);
}
