//! End-to-end tests of a function block whose only instance is a global
//! (issue 2936): its body is lowered and runs as a local instance's does.

use ironplc_parser::options::{CompilerOptions, Dialect};

e2e_i32!(
    /// The issue's program: the instance is a configuration's global, reached
    /// through `VAR_EXTERNAL`.
    end_to_end_when_block_only_instance_is_configuration_global_then_runs,
    "
FUNCTION_BLOCK CNT
VAR_INPUT inc : INT; END_VAR
VAR_OUTPUT q : INT; END_VAR
q := q + inc;
END_FUNCTION_BLOCK

PROGRAM main
VAR_EXTERNAL g : CNT; END_VAR
VAR r : INT; END_VAR
g(inc := 4);
r := g.q;
END_PROGRAM

CONFIGURATION config
  VAR_GLOBAL g : CNT; END_VAR
  RESOURCE res ON PLC
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM plc_task_instance WITH plc_task : main;
  END_RESOURCE
END_CONFIGURATION
",
    &[("r", 4)],
);

e2e_i32_with!(
    /// A TwinCAT top-level `VAR_GLOBAL`, called directly from the program.
    end_to_end_when_block_only_instance_is_top_level_global_then_runs,
    CompilerOptions::from_dialect(Dialect::TwinCat),
    "
FUNCTION_BLOCK CNT
VAR_INPUT inc : INT; END_VAR
VAR_OUTPUT q : INT; END_VAR
q := q + inc;
END_FUNCTION_BLOCK

VAR_GLOBAL
  g : CNT;
END_VAR

PROGRAM main
VAR r : INT; END_VAR
g(inc := 4);
r := g.q;
END_PROGRAM
",
    &[("r", 4)],
);

e2e_i32_with!(
    /// A global that only points to a block needs the block's type, so the
    /// program compiles and runs although nothing calls the block.
    end_to_end_when_global_only_points_to_block_then_runs,
    CompilerOptions::from_dialect(Dialect::TwinCat),
    "
FUNCTION_BLOCK FB_Suite
VAR nTests : INT; END_VAR
nTests := nTests + 1;
END_FUNCTION_BLOCK

VAR_GLOBAL
  pCurrent : POINTER TO FB_Suite;
END_VAR

PROGRAM main
VAR n : INT; END_VAR
n := n + 1;
END_PROGRAM
",
    &[("n", 1)],
);
