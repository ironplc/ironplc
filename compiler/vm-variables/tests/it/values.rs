//! What each declared type reads and writes as
//! (`specs/design/vm-variable-access.md` §1.2).

use ironplc_container::Container;
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_vm::VmRunning;
use ironplc_vm_variables::{AccessError, Value};
use spec_test_macro::spec_test;

use crate::common::{variable, with_running};

const PROGRAM: &str = "
TYPE
  Small : INT(-10..10);
  Colour : (Red, Green, Blue);
  Point : STRUCT
    x : INT;
  END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    b : BOOL;
    si : SINT; i : INT; di : DINT; li : LINT;
    usi : USINT; ui : UINT; udi : UDINT; uli : ULINT;
    bt : BYTE; w : WORD; dw : DWORD; lw : LWORD;
    r : REAL; lr : LREAL;
    t : TIME; lt : LTIME;
    s : STRING[10]; ws : WSTRING[10];
    small : Small;
    colour : Colour;
    day : DATE; clock_time : TIME_OF_DAY; stamp : DATE_AND_TIME;
    point : Point;
    numbers : ARRAY[1..3] OF INT;
    timer : TON;
    target : REF_TO INT;
  END_VAR
  timer(IN := b, PT := T#1s);
END_PROGRAM
";

/// Runs `test` on the program declaring a variable of each type.
fn with_program(test: impl FnOnce(&Container, &mut VmRunning<'_>)) {
    with_running(
        PROGRAM,
        CompilerOptions::from_dialect(Dialect::Iec61131_3Ed3),
        test,
    );
}

/// Writes `value` to `name`, then reads the variable back.
fn write_then_read(
    container: &Container,
    vm: &mut VmRunning<'_>,
    name: &str,
    value: Value,
) -> Result<Value, AccessError> {
    let var = variable(container, name);
    var.write(vm, &value)?;
    var.read(vm)
}

/// Asserts that every `(name, value)` in `cases` reads back as written.
fn assert_round_trips(container: &Container, vm: &mut VmRunning<'_>, cases: Vec<(&str, Value)>) {
    for (name, value) in cases {
        assert_eq!(
            write_then_read(container, vm, name, value.clone()),
            Ok(value),
            "{name}"
        );
    }
}

/// Asserts that writing each `(name, value)` in `cases` is refused as out of
/// range.
fn assert_out_of_range(container: &Container, vm: &mut VmRunning<'_>, cases: Vec<(&str, Value)>) {
    for (name, value) in cases {
        let error = variable(container, name).write(vm, &value).unwrap_err();
        assert!(
            matches!(error, AccessError::OutOfRange { .. }),
            "{name} {value:?}: {error:?}"
        );
    }
}

#[spec_test(REQ_VA_vm_variables_010)]
fn bool_when_written_then_reads_back() {
    with_program(|container, vm| {
        assert_round_trips(
            container,
            vm,
            vec![("b", Value::Bool(true)), ("b", Value::Bool(false))],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_011)]
fn integer_when_written_at_bounds_then_reads_back() {
    with_program(|container, vm| {
        assert_round_trips(
            container,
            vm,
            vec![
                ("si", Value::Int(i8::MIN.into())),
                ("si", Value::Int(i8::MAX.into())),
                ("i", Value::Int(i16::MIN.into())),
                ("di", Value::Int(i32::MIN.into())),
                ("li", Value::Int(i64::MIN.into())),
                ("li", Value::Int(i64::MAX.into())),
                ("usi", Value::Int(u8::MAX.into())),
                ("ui", Value::Int(u16::MAX.into())),
                ("udi", Value::Int(u32::MAX.into())),
                ("uli", Value::Int(u64::MAX.into())),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_011)]
fn integer_when_outside_type_range_then_out_of_range() {
    with_program(|container, vm| {
        assert_out_of_range(
            container,
            vm,
            vec![
                ("si", Value::Int(128)),
                ("i", Value::Int(-32769)),
                ("di", Value::Int(i128::from(i32::MAX) + 1)),
                ("li", Value::Int(i128::from(i64::MAX) + 1)),
                ("usi", Value::Int(-1)),
                ("ui", Value::Int(65536)),
                ("udi", Value::Int(-1)),
                ("uli", Value::Int(i128::from(u64::MAX) + 1)),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_012)]
fn bit_string_when_written_at_full_width_then_reads_back() {
    with_program(|container, vm| {
        assert_round_trips(
            container,
            vm,
            vec![
                ("bt", Value::Bits(0xFF)),
                ("w", Value::Bits(0xFFFF)),
                ("dw", Value::Bits(0xFFFF_FFFF)),
                ("lw", Value::Bits(u64::MAX)),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_012)]
fn bit_string_when_wider_than_type_then_out_of_range() {
    with_program(|container, vm| {
        assert_out_of_range(
            container,
            vm,
            vec![
                ("bt", Value::Bits(0x100)),
                ("w", Value::Bits(0x1_0000)),
                ("dw", Value::Bits(0x1_0000_0000)),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_013)]
fn lreal_when_written_then_reads_back() {
    with_program(|container, vm| {
        assert_round_trips(
            container,
            vm,
            vec![
                ("lr", Value::Real(1.1)),
                ("lr", Value::Real(-0.0)),
                ("lr", Value::Real(f64::MAX)),
                ("lr", Value::Real(f64::NEG_INFINITY)),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_014)]
fn real_when_written_then_reads_nearest_real() {
    with_program(|container, vm| {
        assert_eq!(
            write_then_read(container, vm, "r", Value::Real(1.1)),
            Ok(Value::Real(f64::from(1.1f32)))
        );
        assert_eq!(
            write_then_read(container, vm, "r", Value::Real(f64::INFINITY)),
            Ok(Value::Real(f64::INFINITY))
        );
    });
}

#[spec_test(REQ_VA_vm_variables_014)]
fn real_when_finite_beyond_range_then_out_of_range() {
    with_program(|container, vm| {
        assert_out_of_range(
            container,
            vm,
            vec![("r", Value::Real(1e39)), ("r", Value::Real(-1e39))],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_015)]
fn duration_when_whole_milliseconds_then_reads_back() {
    with_program(|container, vm| {
        assert_round_trips(
            container,
            vm,
            vec![
                ("t", Value::Duration(-1_500_000_000)),
                ("t", Value::Duration(i128::from(i32::MAX) * 1_000_000)),
                ("lt", Value::Duration(i128::from(i64::MIN) * 1_000_000)),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_015)]
fn duration_when_finer_than_millisecond_or_beyond_range_then_out_of_range() {
    with_program(|container, vm| {
        assert_out_of_range(
            container,
            vm,
            vec![
                ("t", Value::Duration(1)),
                ("lt", Value::Duration(1_500_001)),
                ("t", Value::Duration((i128::from(i32::MAX) + 1) * 1_000_000)),
                (
                    "lt",
                    Value::Duration((i128::from(i64::MAX) + 1) * 1_000_000),
                ),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_016)]
fn string_when_latin1_characters_then_reads_back() {
    with_program(|container, vm| {
        assert_round_trips(
            container,
            vm,
            vec![
                ("s", Value::String("A°ÿ$'\u{0}".into())),
                ("s", Value::String(String::new())),
            ],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_016)]
fn string_when_character_above_latin1_then_not_representable() {
    with_program(|container, vm| {
        assert_eq!(
            variable(container, "s").write(vm, &Value::String("ab等".into())),
            Err(AccessError::CharacterNotRepresentable {
                variable: "s".into(),
                character: '等',
                position: 2,
            })
        );
    });
}

#[spec_test(REQ_VA_vm_variables_017)]
fn wstring_when_basic_plane_characters_then_reads_back() {
    with_program(|container, vm| {
        assert_round_trips(
            container,
            vm,
            vec![("ws", Value::String("Wörld等\u{FFFF}".into()))],
        );
    });
}

#[spec_test(REQ_VA_vm_variables_017)]
fn wstring_when_character_above_basic_plane_then_not_representable() {
    with_program(|container, vm| {
        assert_eq!(
            variable(container, "ws").write(vm, &Value::String("a😀".into())),
            Err(AccessError::CharacterNotRepresentable {
                variable: "ws".into(),
                character: '😀',
                position: 1,
            })
        );
    });
}

#[spec_test(REQ_VA_vm_variables_018)]
fn subrange_when_written_outside_its_bounds_then_reads_back_as_base_type() {
    with_program(|container, vm| {
        assert_round_trips(container, vm, vec![("small", Value::Int(1000))]);
    });
}

#[spec_test(REQ_VA_vm_variables_019)]
fn unsupported_type_when_read_or_written_then_unsupported() {
    with_program(|container, vm| {
        for name in [
            "colour",
            "day",
            "clock_time",
            "stamp",
            "point",
            "numbers",
            "timer",
            "target",
        ] {
            let var = variable(container, name);
            let unsupported = AccessError::Unsupported {
                variable: name.into(),
                declared_type: var.type_name().into(),
            };
            assert_eq!(var.read(vm), Err(unsupported.clone()), "{name}");
            assert_eq!(var.write(vm, &Value::Int(0)), Err(unsupported), "{name}");
        }
    });
}

#[spec_test(REQ_VA_vm_variables_020)]
fn value_of_other_kind_when_written_then_type_mismatch() {
    with_program(|container, vm| {
        for (name, value, declared_type) in [
            ("b", Value::Int(1), "BOOL"),
            ("bt", Value::Int(255), "BYTE"),
            ("i", Value::Real(1.0), "INT"),
            ("t", Value::Int(1000), "TIME"),
            ("s", Value::Int(1), "STRING"),
        ] {
            assert_eq!(
                variable(container, name).write(vm, &value),
                Err(AccessError::TypeMismatch {
                    variable: name.into(),
                    declared_type: declared_type.into(),
                }),
                "{name}"
            );
        }
    });
}
