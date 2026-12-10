//! What an error says (`specs/design/vm-variable-access.md` §1.6).

use ironplc_container::StringRef;
use ironplc_parser::options::CompilerOptions;
use ironplc_vm_variables::{AccessError, Value, Variables};
use spec_test_macro::spec_test;

use crate::common::{string_offset, variable, with_running};

const PROGRAM: &str = "
TYPE
  Point : STRUCT
    x : INT;
  END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    speed : INT;
    label : STRING[3];
    wide : WSTRING[3];
    point : Point;
  END_VAR
  VAR CONSTANT
    limit : INT := 3;
  END_VAR
  speed := limit;
END_PROGRAM
";

/// Asserts that `error`'s text contains each of `parts`.
fn assert_names(error: AccessError, parts: &[&str]) {
    let text = error.to_string();
    for part in parts {
        assert!(text.contains(part), "'{text}' does not name {part}");
    }
}

#[spec_test(REQ_VA_vm_variables_060)]
fn display_when_error_of_variable_then_names_it() {
    with_running(PROGRAM, CompilerOptions::default(), |container, vm| {
        let vars = Variables::new(container).unwrap();
        assert_names(vars.find("missing").unwrap_err(), &["missing"]);

        let label = variable(container, "label");
        assert_names(
            label.write(vm, &Value::String("abcd".into())).unwrap_err(),
            &["label"],
        );
        assert_names(
            label.write(vm, &Value::String("等".into())).unwrap_err(),
            &["label", "U+7B49"],
        );
        assert_names(
            variable(container, "limit")
                .write(vm, &Value::Int(1))
                .unwrap_err(),
            &["limit", "constant"],
        );

        vm.write_string(
            string_offset(container, "wide"),
            StringRef::wide(&[0x00, 0xDC]).unwrap(),
        )
        .unwrap();
        assert_names(variable(container, "wide").read(vm).unwrap_err(), &["wide"]);
    });
}

#[spec_test(REQ_VA_vm_variables_060)]
fn display_when_type_is_reason_then_names_variable_and_declared_type() {
    with_running(PROGRAM, CompilerOptions::default(), |container, vm| {
        let speed = variable(container, "speed");
        assert_names(
            speed.write(vm, &Value::Bool(true)).unwrap_err(),
            &["speed", "INT"],
        );
        assert_names(
            speed.write(vm, &Value::Int(40_000)).unwrap_err(),
            &["speed", "INT"],
        );
        assert_names(
            variable(container, "point").read(vm).unwrap_err(),
            &["point", "POINT"],
        );
    });
}
