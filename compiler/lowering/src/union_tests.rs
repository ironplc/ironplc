//! Lowering does not lower a `UNION` yet: a declaration whose type is a
//! union, or holds one, is P9999 (specs/design/union-types.md).

use ironplc_analyzer::CompilerOptions;
use ironplc_dsl::diagnostic::Diagnostic;
use spec_test_macro::spec_test;

use crate::test_support::{lower_whole_with, options};

const TYPES: &str = "
TYPE
    U_Value :
    UNION
        i : INT;
        r : REAL;
    END_UNION;
    S_Holder :
    STRUCT
        value : U_Value;
    END_STRUCT;
END_TYPE
";

const CONFIGURATION: &str = "
CONFIGURATION config
  RESOURCE res ON PLC
    TASK t(INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM inst WITH t : main;
  END_RESOURCE
END_CONFIGURATION
";

/// The code and text of each problem lowering `main`, which declares
/// `declaration`, reports.
fn problems(declaration: &str) -> Vec<(String, String)> {
    let source = format!(
        "{TYPES}
PROGRAM main
  VAR {declaration} x : INT; END_VAR
  x := x + 1;
END_PROGRAM
{CONFIGURATION}"
    );
    let options = CompilerOptions {
        allow_union: true,
        ..options()
    };

    let diagnostics: Vec<Diagnostic> = lower_whole_with(&source, &options)
        .into_program()
        .expect_err("a union does not lower");

    diagnostics
        .iter()
        .map(|d| {
            let span = &d.primary.location;
            (d.code.clone(), source[span.start..span.end].to_string())
        })
        .collect()
}

fn at_main() -> Vec<(String, String)> {
    vec![("P9999".to_string(), "main".to_string())]
}

#[spec_test(REQ_UN_lowering_001)]
#[test]
fn lower_program_when_union_variable_then_p9999_at_pou() {
    assert_eq!(problems("u : U_Value;"), at_main());
}

#[spec_test(REQ_UN_lowering_001)]
#[test]
fn lower_program_when_structure_holds_union_then_p9999_at_pou() {
    assert_eq!(problems("s : S_Holder;"), at_main());
}

#[spec_test(REQ_UN_lowering_001)]
#[test]
fn lower_program_when_array_of_union_then_p9999_at_pou() {
    assert_eq!(problems("a : ARRAY[0..1] OF U_Value;"), at_main());
}
