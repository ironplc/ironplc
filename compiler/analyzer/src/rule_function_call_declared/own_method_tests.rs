//! A call of the enclosing function block's own method by the method's bare
//! name is a call through `THIS^` (`xform_resolve_self_method_calls`), so it
//! is no function call this rule checks. A program's, as CODESYS and TwinCAT
//! allow, is not resolved yet: it is reported as not implemented (P9999)
//! rather than as an undeclared function (P4017).

use crate::test_helpers::{rule_codes, NOT_IMPLEMENTED_CODE};
use ironplc_parser::options::CompilerOptions;
use ironplc_problems::Problem;

fn oop_options() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        allow_program_methods: true,
        ..CompilerOptions::default()
    }
}

/// `rule_err!` cannot name P9999: `Problem::NotImplemented` is constructed
/// only through `Diagnostic::not_implemented`.
macro_rules! not_implemented {
    ($name:ident, $program:expr $(,)?) => {
        #[test]
        fn $name() {
            let codes = rule_codes(super::apply, $program, &oop_options());
            assert_eq!(codes, [NOT_IMPLEMENTED_CODE]);
        }
    };
}

/// A call this rule reports nothing for.
macro_rules! no_problem {
    ($name:ident, $program:expr $(,)?) => {
        #[test]
        fn $name() {
            let codes = rule_codes(super::apply, $program, &oop_options());
            assert!(codes.is_empty());
        }
    };
}

no_problem!(
    apply_when_block_calls_own_method_by_bare_name_then_ok,
    "
FUNCTION_BLOCK FB_Calc
VAR
    r : INT;
END_VAR
METHOD Sum2 : INT
VAR_INPUT
    a : INT;
    b : INT;
END_VAR
    Sum2 := a + b;
END_METHOD
    r := Sum2(1, 2);
END_FUNCTION_BLOCK"
);

no_problem!(
    apply_when_block_calls_inherited_method_by_bare_name_then_ok,
    "
FUNCTION_BLOCK FB_Base
METHOD Sum2 : INT
VAR_INPUT
    a : INT;
    b : INT;
END_VAR
    Sum2 := a + b;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Calc EXTENDS FB_Base
VAR
    r : INT;
END_VAR
    r := Sum2(1, 2);
END_FUNCTION_BLOCK"
);

not_implemented!(
    apply_when_program_calls_own_method_by_bare_name_then_not_implemented,
    "
PROGRAM main
VAR
    r : INT;
END_VAR
METHOD Sum2 : INT
VAR_INPUT
    a : INT;
    b : INT;
END_VAR
    Sum2 := a + b;
END_METHOD
    r := Sum2(1, 2);
END_PROGRAM"
);

not_implemented!(
    apply_when_method_calls_sibling_method_by_bare_name_then_not_implemented,
    "
PROGRAM main
METHOD Sum2 : INT
VAR_INPUT
    a : INT;
    b : INT;
END_VAR
    Sum2 := a + b;
END_METHOD
METHOD Twice : INT
VAR_INPUT
    a : INT;
END_VAR
    Twice := Sum2(a, a);
END_METHOD
END_PROGRAM"
);

// The method belongs to another POU, so the name is an undeclared function.
rule_err!(
    apply_when_program_calls_other_programs_method_by_bare_name_then_undeclared,
    "
PROGRAM helper
METHOD Sum2 : INT
VAR_INPUT
    a : INT;
    b : INT;
END_VAR
    Sum2 := a + b;
END_METHOD
END_PROGRAM

PROGRAM main
VAR
    r : INT;
END_VAR
    r := Sum2(1, 2);
END_PROGRAM",
    [Problem::FunctionCallUndeclared],
    oop_options()
);
