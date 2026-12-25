//! Tests of what lowering keeps of each declaration: the section of a
//! variable, and the direct address, the retention and whether it is
//! `CONSTANT` of a variable or field (REQ-LOW-lowering-006,
//! REQ-LOW-lowering-023, REQ-LOW-lowering-024, REQ-LOW-lowering-214).

use ironplc_ir::lowered::{
    AddressArea, AddressSize, DirectAddress, Field, Retention, Section, TypeKind,
};

use crate::test_support::{lower, Outcome};

/// The section of each variable lowering allocated, by name.
fn sections(outcome: &Outcome) -> Vec<(String, Section)> {
    outcome
        .variables
        .iter()
        .map(|variable| (variable.name().to_string(), variable.section()))
        .collect()
}

/// The field `name` of the instance the body's instance parameter `THIS`
/// refers to.
fn instance_field<'o>(outcome: &'o Outcome, name: &str) -> &'o Field {
    let this = outcome
        .variables
        .iter()
        .find(|variable| variable.name().to_string() == "THIS")
        .expect("the body has an instance parameter");
    let (instance, _) = outcome.types.reference(this.ty()).unwrap();
    outcome
        .types
        .fields(instance)
        .unwrap()
        .iter()
        .find(|field| field.name.to_string() == name)
        .expect("the instance has the field")
}

/// REQ-LOW-lowering-006: each variable of a function carries the section
/// that declares it, its result an output.
#[test]
fn lower_statement_when_function_variables_then_each_has_its_section() {
    let outcome = lower(
        "FUNCTION F : DINT
         VAR_INPUT a : DINT; END_VAR
         VAR_IN_OUT b : DINT; END_VAR
         VAR_OUTPUT o : DINT; END_VAR
         VAR c : DINT; END_VAR
         VAR_TEMP t : DINT; END_VAR
            c := a + b;
            t := c;
            o := t;
            F := o;
         END_FUNCTION",
        "F",
    );

    let sections = sections(&outcome);
    for (name, section) in [
        ("a", Section::Input),
        ("b", Section::InOut),
        ("c", Section::Local),
        ("t", Section::Temporary),
        ("o", Section::Output),
        ("F", Section::Output),
    ] {
        assert!(
            sections.contains(&(name.to_string(), section)),
            "{name} is not a {section:?}: {sections:?}"
        );
    }
}

/// REQ-LOW-lowering-006, REQ-LOW-lowering-024: a body's instance parameter is
/// an `Instance`, and a global reached through a `VAR_EXTERNAL` is a `Global`
/// declared as the global is, `RETAIN` included.
#[test]
fn lower_statement_when_program_reaches_global_then_instance_and_global_sections() {
    let outcome = lower(
        "CONFIGURATION config
           VAR_GLOBAL RETAIN g : DINT; END_VAR
           RESOURCE res ON PLC
             TASK t (INTERVAL := T#10ms, PRIORITY := 1);
             PROGRAM inst WITH t : main;
           END_RESOURCE
         END_CONFIGURATION
         PROGRAM main
         VAR_EXTERNAL g : DINT; END_VAR
         VAR x : DINT; END_VAR
            x := g;
         END_PROGRAM",
        "main",
    );

    assert_eq!(
        sections(&outcome),
        [
            ("THIS".to_string(), Section::Instance),
            ("g".to_string(), Section::Global)
        ]
    );
    let global = &outcome.variables[1];
    assert_eq!(global.retention(), Retention::Retain);
    assert_eq!(global.location(), None);
}

/// REQ-LOW-lowering-023, REQ-LOW-lowering-024: a located global reached
/// through a `VAR_EXTERNAL` carries the address and the retention its
/// `VAR_GLOBAL` declares, not the external's, which declares neither.
#[test]
fn lower_statement_when_program_reaches_located_global_then_global_keeps_address() {
    let outcome = lower(
        "CONFIGURATION config
           VAR_GLOBAL RETAIN lamp AT %QX0.1 : BOOL; END_VAR
           RESOURCE res ON PLC
             PROGRAM inst : main;
           END_RESOURCE
         END_CONFIGURATION
         PROGRAM main
         VAR_EXTERNAL lamp : BOOL; END_VAR
            lamp := TRUE;
         END_PROGRAM",
        "main",
    );

    let global = &outcome.variables[1];
    assert_eq!(global.name().to_string(), "lamp");
    assert_eq!(global.section(), Section::Global);
    assert_eq!(
        global.location(),
        Some(&DirectAddress {
            area: AddressArea::Output,
            size: AddressSize::Bit,
            path: vec![0, 1],
        })
    );
    assert_eq!(global.retention(), Retention::Retain);
}

/// REQ-LOW-lowering-023, REQ-LOW-lowering-024: a program's located or
/// retained variable is a field of its instance that carries its address or
/// retention.
#[test]
fn lower_statement_when_program_variable_located_or_retained_then_field_keeps_it() {
    let outcome = lower(
        "PROGRAM main
         VAR x AT %IX0.1 : BOOL; END_VAR
         VAR RETAIN r : DINT; END_VAR
         VAR plain : DINT; END_VAR
            r := r + 1;
         END_PROGRAM",
        "main",
    );

    let located = instance_field(&outcome, "x");
    assert_eq!(
        located.location,
        Some(DirectAddress {
            area: AddressArea::Input,
            size: AddressSize::Bit,
            path: vec![0, 1],
        })
    );
    assert_eq!(located.retention, Retention::None);
    assert_eq!(instance_field(&outcome, "r").retention, Retention::Retain);
    assert_eq!(instance_field(&outcome, "plain").location, None);
    assert_eq!(instance_field(&outcome, "plain").retention, Retention::None);
}

/// REQ-LOW-lowering-024: a function block's retained variable is a field of
/// its type that carries its retention.
#[test]
fn lower_statement_when_block_variable_retained_then_block_field_keeps_it() {
    let outcome = lower(
        "FUNCTION_BLOCK Counter
         VAR RETAIN n : DINT; END_VAR
         VAR_INPUT delta : DINT; END_VAR
            n := n + delta;
         END_FUNCTION_BLOCK",
        "Counter",
    );

    assert_eq!(instance_field(&outcome, "n").retention, Retention::Retain);
    assert_eq!(instance_field(&outcome, "delta").retention, Retention::None);
    let this = &outcome.variables[0];
    let (block, _) = outcome.types.reference(this.ty()).unwrap();
    assert!(matches!(
        outcome.types.kind(block),
        Some(TypeKind::FunctionBlock { .. })
    ));
}

/// REQ-LOW-lowering-024: a function block's `PERSISTENT` input and its
/// `RETAIN PERSISTENT` output, in either order, are fields that carry
/// `Persistent`.
#[test]
fn lower_statement_when_block_io_persistent_then_block_field_is_persistent() {
    let outcome = lower(
        "FUNCTION_BLOCK Counter
         VAR_INPUT PERSISTENT start : DINT; END_VAR
         VAR_OUTPUT RETAIN PERSISTENT count : DINT; END_VAR
         VAR PERSISTENT RETAIN total : DINT; END_VAR
            count := start;
            total := count;
         END_FUNCTION_BLOCK",
        "Counter",
    );

    for name in ["start", "count", "total"] {
        assert_eq!(
            instance_field(&outcome, name).retention,
            Retention::Persistent,
            "{name}"
        );
    }
}

/// Whether the variable `name` lowering allocated is `CONSTANT`.
fn variable_is_constant(outcome: &Outcome, name: &str) -> bool {
    outcome
        .variables
        .iter()
        .find(|variable| variable.name().to_string() == name)
        .expect("lowering allocated the variable")
        .is_constant()
}

/// REQ-LOW-lowering-214: a global is `CONSTANT` when its declaration is, or
/// when the analyzer inferred it to be because nothing writes it; a global
/// the program writes is not.
#[test]
fn lower_statement_when_global_declared_or_inferred_constant_then_global_is_constant() {
    let outcome = lower(
        "CONFIGURATION config
           VAR_GLOBAL CONSTANT declared : DINT := 1; END_VAR
           RESOURCE res ON PLC
             VAR_GLOBAL inferred : DINT := 2; written : DINT := 3; END_VAR
             PROGRAM inst : main;
           END_RESOURCE
         END_CONFIGURATION
         PROGRAM main
         VAR_EXTERNAL CONSTANT declared : DINT; END_VAR
         VAR_EXTERNAL inferred : DINT; written : DINT; END_VAR
            written := declared + inferred;
         END_PROGRAM",
        "main",
    );

    assert!(variable_is_constant(&outcome, "declared"));
    assert!(variable_is_constant(&outcome, "inferred"));
    assert!(!variable_is_constant(&outcome, "written"));
}

/// REQ-LOW-lowering-214: a function's variable is `CONSTANT` when declared
/// so or inferred to be; an input is never inferred.
#[test]
fn lower_statement_when_function_variable_constant_then_variable_is_constant() {
    let outcome = lower(
        "FUNCTION F : DINT
         VAR_INPUT a : DINT := 4; END_VAR
         VAR CONSTANT declared : DINT := 1; END_VAR
         VAR inferred : DINT := 2; written : DINT := 3; END_VAR
            written := a + declared + inferred;
            F := written;
         END_FUNCTION",
        "F",
    );

    assert!(variable_is_constant(&outcome, "declared"));
    assert!(variable_is_constant(&outcome, "inferred"));
    assert!(!variable_is_constant(&outcome, "written"));
    assert!(!variable_is_constant(&outcome, "a"));
}

/// REQ-LOW-lowering-214: a program's variable, a field of its instance, is
/// `CONSTANT` when declared so or inferred to be.
#[test]
fn lower_statement_when_program_variable_constant_then_field_is_constant() {
    let outcome = lower(
        "PROGRAM main
         VAR CONSTANT declared : DINT := 1; END_VAR
         VAR inferred : DINT := 2; written : DINT := 3; END_VAR
            written := declared + inferred;
         END_PROGRAM",
        "main",
    );

    assert!(instance_field(&outcome, "declared").constant);
    assert!(instance_field(&outcome, "inferred").constant);
    assert!(!instance_field(&outcome, "written").constant);
}

/// REQ-LOW-lowering-214: a function block's variable, a field of its type,
/// is `CONSTANT` when declared so or inferred to be; an input is never
/// inferred.
#[test]
fn lower_statement_when_block_variable_constant_then_block_field_is_constant() {
    let outcome = lower(
        "FUNCTION_BLOCK Counter
         VAR_INPUT delta : DINT := 1; END_VAR
         VAR CONSTANT declared : DINT := 1; END_VAR
         VAR inferred : DINT := 2; written : DINT := 3; END_VAR
            written := written + delta + declared + inferred;
         END_FUNCTION_BLOCK",
        "Counter",
    );

    assert!(instance_field(&outcome, "declared").constant);
    assert!(instance_field(&outcome, "inferred").constant);
    assert!(!instance_field(&outcome, "written").constant);
    assert!(!instance_field(&outcome, "delta").constant);
}

/// REQ-LOW-lowering-214: a `VAR_INPUT CONSTANT` is not `CONSTANT` in the
/// lowered program, since the caller sets it: neither a function's input nor
/// a field of a block's or a program's instance.
#[test]
fn lower_statement_when_input_constant_then_not_constant() {
    let source = "FUNCTION F : DINT
         VAR_INPUT CONSTANT k : DINT := 1; END_VAR
            F := k;
         END_FUNCTION
         FUNCTION_BLOCK Counter
         VAR_INPUT CONSTANT k : DINT := 1; END_VAR
         VAR_OUTPUT q : DINT; END_VAR
            q := k;
         END_FUNCTION_BLOCK
         PROGRAM main
         VAR_INPUT CONSTANT k : DINT := 1; END_VAR
         VAR_OUTPUT q : DINT; END_VAR
            q := k;
         END_PROGRAM";

    assert!(!variable_is_constant(&lower(source, "F"), "k"));
    assert!(!instance_field(&lower(source, "Counter"), "k").constant);
    assert!(!instance_field(&lower(source, "main"), "k").constant);
}

/// REQ-LOW-lowering-170: a derived block's body reaches a field it inherits
/// through `EXTENDS` as a field of its instance, as it does its own.
#[test]
fn lower_statement_when_derived_body_names_inherited_field_then_field_of_instance() {
    let outcome = lower(
        "FUNCTION_BLOCK Base VAR count : DINT; END_VAR END_FUNCTION_BLOCK
         FUNCTION_BLOCK Derived EXTENDS Base
           VAR speed : DINT; END_VAR
           speed := count + 1;
         END_FUNCTION_BLOCK
         PROGRAM main VAR d : Derived; END_VAR d(); END_PROGRAM",
        "Derived",
    );
    assert_eq!(
        outcome.statements,
        ["assign v0^.f1 (add i32s (read i32s v0^.f0) (const i32s 1))"]
    );
}
