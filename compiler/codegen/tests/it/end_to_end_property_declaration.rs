//! A function block that declares PROPERTY members compiles and runs. The
//! accessors are not compiled yet (nothing can call them), and declaring them
//! must not disturb the instance's fields or its methods.

use ironplc_parser::options::CompilerOptions;

use crate::common::Snapshot;

#[test]
fn end_to_end_when_fb_declares_unused_properties_then_methods_and_fields_still_work() {
    let source = "
FUNCTION_BLOCK FB_Motor
VAR
    _speed : REAL;
END_VAR
PROPERTY Speed : REAL
GET
    Speed := _speed;
END_GET
SET
    _speed := Speed;
END_SET
END_PROPERTY
METHOD SetSpeed
VAR_INPUT
    value : REAL;
END_VAR
    _speed := value;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
    x : REAL;
END_VAR
m.SetSpeed(1.5);
x := m._speed;
END_PROGRAM
";
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        allow_property: true,
        ..CompilerOptions::default()
    };
    let snapshot = Snapshot::run(source, &options);

    assert_eq!(snapshot.read_as::<f32>("x"), 1.5);
}
