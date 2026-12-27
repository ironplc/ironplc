//! A program that declares METHOD and PROPERTY members compiles and runs
//! its own body. Nothing can call the members yet (a program reaches its
//! methods by bare name, which is not resolved), so they are not compiled,
//! and declaring them must not disturb the program's variables.

use ironplc_parser::options::CompilerOptions;

use crate::common::Snapshot;

#[test]
fn end_to_end_when_program_declares_unused_members_then_body_runs() {
    let source = "
PROGRAM main
VAR
    nTotal : INT;
    nLast : INT := 5;
END_VAR
METHOD Sum2 : INT
VAR_INPUT
    a : INT;
    b : INT;
END_VAR
VAR
    tmp : INT := 7;
END_VAR
    tmp := a + b;
    Sum2 := tmp;
END_METHOD
PROPERTY Total : INT
GET
    Total := nTotal;
END_GET
SET
    nTotal := Total;
END_SET
END_PROPERTY
    nTotal := nTotal + nLast;
END_PROGRAM
";
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        allow_property: true,
        allow_program_methods: true,
        ..CompilerOptions::default()
    };
    let snapshot = Snapshot::run(source, &options);

    assert_eq!(snapshot.read_as::<i32>("nTotal"), 5);
    assert_eq!(snapshot.read_as::<i32>("nLast"), 5);
}
