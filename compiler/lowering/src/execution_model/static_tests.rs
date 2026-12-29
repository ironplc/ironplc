//! Tests of the globals that hold `VAR_STAT` variables.

use ironplc_parser::options::{CompilerOptions, Dialect};
use spec_test_macro::spec_test;

use super::tests::{globals, resolve_source_with};

#[spec_test(REQ_EM_lowering_044)]
fn resolve_when_pous_declare_var_stat_then_static_globals_after_the_others() {
    let source = "
VAR_GLOBAL
  top : INT;
END_VAR
FUNCTION_BLOCK Tally
VAR_STAT shared : INT; END_VAR
METHOD Next : INT
VAR_STAT calls : INT; END_VAR
calls := calls + 1;
Next := calls;
END_METHOD
shared := shared + 1;
END_FUNCTION_BLOCK
FUNCTION Counter : INT
VAR_STAT count : INT; first : BOOL; END_VAR
count := count + 1;
Counter := count;
END_FUNCTION
PROGRAM main
VAR r : INT; END_VAR
r := Counter();
END_PROGRAM
";
    let model = resolve_source_with(source, &CompilerOptions::from_dialect(Dialect::TwinCat));

    assert_eq!(
        globals(&model),
        [
            "top: Declared(TopLevel)",
            "Counter.count: Static",
            "Counter.first: Static",
            "Tally.shared: Static",
            "Tally.Next.calls: Static",
        ]
    );
}

#[spec_test(REQ_EM_lowering_044)]
fn resolve_when_resource_runs_program_then_no_resource_lists_static_global() {
    let source = "
FUNCTION Counter : INT
VAR_STAT count : INT; END_VAR
count := count + 1;
Counter := count;
END_FUNCTION
PROGRAM main
VAR r : INT; END_VAR
r := Counter();
END_PROGRAM
CONFIGURATION config
  RESOURCE resource1 ON PLC
    PROGRAM instance1 : main;
  END_RESOURCE
END_CONFIGURATION
";
    let model = resolve_source_with(source, &CompilerOptions::from_dialect(Dialect::TwinCat));

    let listed: Vec<_> = model
        .configurations()
        .iter()
        .flat_map(|configuration| &configuration.resources)
        .flat_map(|resource| &resource.globals)
        .collect();
    assert!(listed.is_empty(), "{listed:?}");
    assert_eq!(globals(&model), ["Counter.count: Static"]);
}
