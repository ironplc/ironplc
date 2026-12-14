//! Which variables can be written (`specs/design/vm-variable-access.md` §1.5).

use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_vm::VmBuffers;
use ironplc_vm_variables::{AccessError, ReadOnlyReason, Value};
use spec_test_macro::spec_test;

use crate::common::{compile, compile_with, start, variable};

/// A configuration whose `main` program also declares `declarations` and
/// runs `body`, with the globals `declared_constant` and `never_written`.
fn configured(declarations: &str, body: &str) -> String {
    format!(
        "
CONFIGURATION config
  VAR_GLOBAL
    never_written : INT := 2;
  END_VAR
  RESOURCE resource1 ON PLC
    VAR_GLOBAL CONSTANT
      declared_constant : INT := 1;
    END_VAR
    TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
    PROGRAM plc_task_instance WITH plc_task : main;
  END_RESOURCE
END_CONFIGURATION

PROGRAM main
  VAR_EXTERNAL CONSTANT
    declared_constant : INT;
  END_VAR
  VAR_EXTERNAL
    never_written : INT;
  END_VAR
  {declarations}
  {body}
END_PROGRAM
"
    )
}

/// Asserts that a write of `value` to each of `names` is refused as
/// read-only for `reason`, and that `is_writable` agrees.
fn assert_read_only(
    source: &str,
    options: CompilerOptions,
    cases: &[(&str, Value)],
    reason: ReadOnlyReason,
) {
    let container = compile_with(source, options);
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);
    for (name, value) in cases {
        let var = variable(&container, name);
        assert!(!var.is_writable(), "{name}");
        assert_eq!(
            var.write(&mut vm, value),
            Err(AccessError::ReadOnly {
                variable: var.name().into(),
                reason,
            }),
            "{name}"
        );
    }
}

#[spec_test(REQ_VA_vm_variables_050)]
fn write_when_declared_constant_then_read_only() {
    let source = configured(
        "VAR CONSTANT\n    limit : INT := 3;\n  END_VAR\n  VAR\n    total : INT;\n  END_VAR",
        "total := limit + declared_constant;",
    );
    assert_read_only(
        &source,
        CompilerOptions::default(),
        &[
            ("limit", Value::Int(4)),
            ("declared_constant", Value::Int(4)),
        ],
        ReadOnlyReason::Constant,
    );
}

#[spec_test(REQ_VA_vm_variables_051)]
fn write_when_inferred_constant_then_read_only() {
    let source = configured(
        "VAR\n    cmd : STRING := 'IDLE';\n    n : INT;\n  END_VAR",
        "n := LEN(cmd) + never_written;",
    );
    assert_read_only(
        &source,
        CompilerOptions::default(),
        &[
            ("cmd", Value::String("START".into())),
            ("never_written", Value::Int(5)),
        ],
        ReadOnlyReason::Constant,
    );
}

#[spec_test(REQ_VA_vm_variables_052)]
fn write_when_global_vm_maintains_then_read_only() {
    let source = configured(
        "VAR_EXTERNAL\n    __SYSTEM_UP_TIME : TIME;\n  END_VAR\n  VAR\n    up : TIME;\n  END_VAR",
        "up := __SYSTEM_UP_TIME;",
    );
    assert_read_only(
        &source,
        CompilerOptions::from_dialect(Dialect::Rusty),
        &[
            ("__SYSTEM_UP_TIME", Value::Duration(0)),
            ("__SYSTEM_UP_LTIME", Value::Duration(0)),
        ],
        ReadOnlyReason::MaintainedByVm,
    );
}

#[spec_test(REQ_VA_vm_variables_053)]
fn write_when_container_does_not_record_read_only_variables_then_every_variable_read_only() {
    let mut container = compile(
        "
PROGRAM main
  VAR
    count : INT;
    label : STRING[10];
  END_VAR
  count := count + 1;
END_PROGRAM
",
    );
    container
        .debug_section
        .as_mut()
        .expect("the compiler emits a debug section")
        .read_only_vars = None;
    let mut bufs = VmBuffers::from_container(&container);
    let mut vm = start(&container, &mut bufs);

    for (name, value) in [
        ("count", Value::Int(1)),
        ("label", Value::String("a".into())),
    ] {
        let var = variable(&container, name);
        assert!(!var.is_writable(), "{name}");
        assert_eq!(
            var.write(&mut vm, &value),
            Err(AccessError::ReadOnly {
                variable: name.into(),
                reason: ReadOnlyReason::NotRecorded,
            }),
            "{name}"
        );
    }
}
