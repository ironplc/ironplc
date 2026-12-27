//! `THIS^` and `SUPER^` pass analysis. Codegen compiles a method call
//! through either (REQ-LOW-codegen-222), but not yet a field reached through
//! one or a call of the base block's body. Each case is a program `check`
//! accepts. Compiling must refuse such a use with a diagnostic rather than
//! panic or emit code that reads the wrong slot.

use crate::common::try_parse_and_compile;
use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

#[rstest]
#[case::field_write("    THIS^.count := 1;")]
#[case::field_read("    count := THIS^.count;")]
#[case::inherited_field_through_super("    count := SUPER^.level;")]
#[case::base_body_call("    SUPER^();")]
fn compile_when_self_reference_then_diagnostic_not_panic(#[case] body: &str) {
    let source = format!(
        "
FUNCTION_BLOCK FB_Base
VAR
    level : INT;
END_VAR
METHOD Stop
    level := 0;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Motor EXTENDS FB_Base
VAR
    count : INT;
END_VAR
METHOD Start
    count := 1;
END_METHOD
METHOD Run
{body}
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
    m.Run();
END_PROGRAM
"
    );
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        allow_this_pointer: true,
        ..CompilerOptions::default()
    };

    let result = try_parse_and_compile(&source, &options);

    assert!(result.is_err());
    assert_eq!(result.unwrap_err().code, "P9999");
}

#[rstest]
#[case::method_call("    THIS^.Start();")]
#[case::super_method_call("    SUPER^.Stop();")]
fn compile_when_method_called_through_self_reference_then_compiles(#[case] body: &str) {
    let source = format!(
        "
FUNCTION_BLOCK FB_Base
VAR
    level : INT;
END_VAR
METHOD Stop
    level := 0;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Motor EXTENDS FB_Base
VAR
    count : INT;
END_VAR
METHOD Start
    count := 1;
END_METHOD
METHOD Run
{body}
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
    m.Run();
END_PROGRAM
"
    );
    let options = CompilerOptions {
        allow_fb_inheritance: true,
        allow_this_pointer: true,
        ..CompilerOptions::default()
    };

    assert!(try_parse_and_compile(&source, &options).is_ok());
}
