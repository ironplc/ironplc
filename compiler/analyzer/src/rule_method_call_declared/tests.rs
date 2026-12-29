//! Tests for `rule_method_call_declared`.
use super::*;
use crate::test_helpers::{
    diagnostic_codes, fb_inheritance_options, rule_diagnostics, NOT_IMPLEMENTED_CODE,
};
use spec_test_macro::spec_test;

rule_ok!(
    apply_when_method_declared_on_own_type_then_ok,
    "
FUNCTION_BLOCK FB_Motor
VAR
    bRunning : BOOL;
END_VAR
METHOD Start
    bRunning := TRUE;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.Start();
END_PROGRAM",
    fb_inheritance_options()
);

rule_ok!(
    apply_when_method_declared_on_base_via_extends_then_ok,
    "
FUNCTION_BLOCK FB_Base
METHOD Start
    ;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Derived;
END_VAR
m.Start();
END_PROGRAM",
    fb_inheritance_options()
);

rule_ok!(
    apply_when_method_declared_two_levels_up_extends_chain_then_ok,
    "
FUNCTION_BLOCK FB_Base
METHOD Start
    ;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Mid EXTENDS FB_Base
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Mid
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Derived;
END_VAR
m.Start();
END_PROGRAM",
    fb_inheritance_options()
);

rule_ok!(
    apply_when_this_and_super_methods_called_then_ok,
    "
FUNCTION_BLOCK FB_Base
METHOD Stop : BOOL
    Stop := TRUE;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Motor EXTENDS FB_Base
VAR
    ok : BOOL;
END_VAR
METHOD Start
VAR_INPUT
    speed : INT;
END_VAR
END_METHOD
METHOD Run
    THIS^.Start(speed := 3);
    ok := THIS^.Stop();
    ok := SUPER^.Stop();
END_METHOD
END_FUNCTION_BLOCK",
    fb_inheritance_options()
);

rule_err!(
    apply_when_this_method_not_declared_then_error,
    "
FUNCTION_BLOCK FB_Motor
METHOD Run
    THIS^.Nope();
END_METHOD
END_FUNCTION_BLOCK",
    [Problem::MethodNotFound],
    fb_inheritance_options()
);

rule_err!(
    apply_when_super_method_only_on_derived_then_error,
    "
FUNCTION_BLOCK FB_Base
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Motor EXTENDS FB_Base
METHOD Start
END_METHOD
METHOD Run
    SUPER^.Start();
END_METHOD
END_FUNCTION_BLOCK",
    [Problem::MethodNotFound],
    fb_inheritance_options()
);

#[spec_test(REQ_CB_analyzer_068)]
fn apply_when_this_call_of_method_a_derived_block_overrides_then_p9999() {
    let program = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Inc
    n := n + 1;
END_METHOD
METHOD Twice
    THIS^.Inc();
END_METHOD
    THIS^.Inc();
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Mid EXTENDS FB_Base
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Leaf EXTENDS FB_Mid
METHOD Inc
    n := n + 10;
END_METHOD
END_FUNCTION_BLOCK";

    let errors = rule_diagnostics(apply, program, &fb_inheritance_options());

    assert_eq!(
        diagnostic_codes(&errors),
        [NOT_IMPLEMENTED_CODE, NOT_IMPLEMENTED_CODE]
    );
    assert!(errors[0]
        .primary
        .message
        .contains("which FB_Leaf overrides, needs dynamic dispatch"));
}

rule_ok!(
    apply_when_this_call_of_method_no_derived_block_overrides_then_ok,
    "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Inc
    n := n + 1;
END_METHOD
    THIS^.Inc();
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Leaf EXTENDS FB_Base
END_FUNCTION_BLOCK",
    fb_inheritance_options()
);

#[spec_test(REQ_CB_analyzer_068)]
fn apply_when_bare_call_of_method_a_derived_block_overrides_then_p9999() {
    let program = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Inc
    n := n + 1;
END_METHOD
    Inc();
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
METHOD Inc
    n := n + 10;
END_METHOD
END_FUNCTION_BLOCK";

    let errors = rule_diagnostics(apply, program, &fb_inheritance_options());

    assert_eq!(diagnostic_codes(&errors), [NOT_IMPLEMENTED_CODE]);
    assert!(errors[0]
        .primary
        .message
        .contains("of the method Inc, which FB_Derived overrides"));
}

#[spec_test(REQ_CB_analyzer_068)]
fn apply_when_super_call_of_method_the_calling_block_overrides_then_ok() {
    let program = "
FUNCTION_BLOCK FB_Base
VAR
    n : INT;
END_VAR
METHOD Inc
    n := n + 1;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Leaf EXTENDS FB_Base
METHOD Inc
    SUPER^.Inc();
    n := n * 2;
END_METHOD
END_FUNCTION_BLOCK";

    let errors = rule_diagnostics(apply, program, &fb_inheritance_options());

    assert!(errors.is_empty());
}

#[test]
fn apply_when_method_called_through_interface_then_p9999() {
    let program = "
INTERFACE I_Comm
METHOD Send : BOOL
END_METHOD
END_INTERFACE

FUNCTION_BLOCK FB_Device
VAR
    comm : I_Comm;
    ok : BOOL;
END_VAR
    ok := comm.Send();
END_FUNCTION_BLOCK";

    let errors = rule_diagnostics(apply, program, &fb_inheritance_options());

    assert_eq!(diagnostic_codes(&errors), [NOT_IMPLEMENTED_CODE]);
}

rule_err!(
    apply_when_method_not_declared_anywhere_then_error,
    "
FUNCTION_BLOCK FB_Motor
VAR
    bRunning : BOOL;
END_VAR
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.Start();
END_PROGRAM",
    [Problem::MethodNotFound],
    fb_inheritance_options()
);

rule_err_at!(
    apply_when_method_call_has_wrong_arg_count_then_error,
    "
FUNCTION_BLOCK FB_Motor
METHOD SetSpeed
VAR_INPUT
    rSpeed : REAL;
END_VAR
    ;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.SetSpeed(1.0, 2.0);
END_PROGRAM",
    Problem::FunctionInvocationRequiresFormal,
    "m.SetSpeed(1.0, 2.0)",
    fb_inheritance_options()
);

rule_err!(
    apply_when_two_undeclared_methods_called_then_reports_both,
    "
FUNCTION_BLOCK FB_Motor
METHOD Start
    ;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.NopeOne();
m.NopeTwo();
END_PROGRAM",
    [Problem::MethodNotFound; 2],
    fb_inheritance_options()
);

// ---------------------------------------------------------------------
// Method calls in expression position.
// ---------------------------------------------------------------------

rule_ok!(
    apply_when_method_with_return_type_called_in_expression_then_ok,
    "
FUNCTION_BLOCK FB_Motor
METHOD IsRunning : BOOL
    IsRunning := TRUE;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
    b : BOOL;
END_VAR
b := m.IsRunning();
END_PROGRAM",
    fb_inheritance_options()
);

rule_ok!(
    /// The value is discarded, as in CODESYS and TwinCAT.
    apply_when_method_with_return_type_called_as_statement_then_ok,
    "
FUNCTION_BLOCK FB_Motor
METHOD IsRunning : BOOL
    IsRunning := TRUE;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.IsRunning();
END_PROGRAM",
    fb_inheritance_options()
);

rule_err!(
    apply_when_method_without_return_type_called_in_expression_then_error,
    "
FUNCTION_BLOCK FB_Motor
METHOD Start
    ;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
    b : BOOL;
END_VAR
b := m.Start();
END_PROGRAM",
    [Problem::MethodCallWithoutReturnValue],
    fb_inheritance_options()
);

rule_err!(
    /// A method called in an argument of a statement call is in expression
    /// position, even though the outer call is not.
    apply_when_void_method_is_argument_of_statement_call_then_error,
    "
FUNCTION_BLOCK FB_Motor
METHOD Start
    ;
END_METHOD
METHOD SetRunning
VAR_INPUT
    b : BOOL;
END_VAR
    ;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
END_VAR
m.SetRunning(m.Start());
END_PROGRAM",
    [Problem::MethodCallWithoutReturnValue],
    fb_inheritance_options()
);

rule_err!(
    /// Arguments are checked like any other call: before method calls could
    /// appear in expressions, this rule never looked inside them.
    apply_when_undeclared_method_is_argument_then_error,
    "
FUNCTION_BLOCK FB_Motor
METHOD Scaled : REAL
VAR_INPUT
    factor : REAL;
END_VAR
    Scaled := factor;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    m : FB_Motor;
    v : REAL;
END_VAR
v := m.Scaled(m.Nope());
END_PROGRAM",
    [Problem::MethodNotFound],
    fb_inheritance_options()
);

/// A program calling `call` on an instance of a block whose method `M`
/// declares an in-out between two inputs, the second with an initial
/// value.
fn method_call(call: &str) -> String {
    format!(
        "
FUNCTION_BLOCK FB
METHOD M
VAR_INPUT a : DINT; END_VAR
VAR_IN_OUT io : DINT; END_VAR
VAR_INPUT b : DINT := 7; END_VAR
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR inst : FB; t : DINT; END_VAR
{call}
END_PROGRAM"
    )
}

rule_ok!(
    apply_when_method_named_out_of_declaration_order_then_ok,
    &method_call("inst.M(b := 2, io := t, a := 1);"),
    fb_inheritance_options()
);

rule_err!(
    /// An initial value is not a default: a method's inputs are fresh on
    /// every call.
    #[spec_test(REQ_CB_analyzer_051)]
    apply_when_method_input_omitted_then_wrong_arg_count,
    &method_call("inst.M(a := 1, io := t);"),
    [Problem::FunctionCallWrongArgCount],
    fb_inheritance_options()
);

rule_err!(
    #[spec_test(REQ_CB_analyzer_051)]
    apply_when_method_inputs_and_in_out_omitted_then_wrong_arg_count_for_each,
    &method_call("inst.M();"),
    [Problem::FunctionCallWrongArgCount; 3],
    fb_inheritance_options()
);

rule_err!(
    /// A positional argument binds to a `VAR_INPUT`, never to a
    /// `VAR_IN_OUT`, so the in-out is omitted.
    #[spec_test(REQ_CB_analyzer_029)]
    apply_when_method_positional_then_in_out_omitted,
    &method_call("inst.M(1, 2);"),
    [Problem::FunctionCallWrongArgCount],
    fb_inheritance_options()
);

rule_err!(
    #[spec_test(REQ_CB_analyzer_024)]
    apply_when_method_input_named_twice_then_duplicate,
    &method_call("inst.M(a := 1, a := 3, io := t, b := 2);"),
    [Problem::FunctionCallDuplicateNamedArg],
    fb_inheritance_options()
);

rule_err!(
    /// The call's shape is in doubt, so nothing is said about what it
    /// omits.
    #[spec_test(REQ_CB_analyzer_023)]
    apply_when_method_mixed_then_only_mixed,
    &method_call("inst.M(1, io := t);"),
    [Problem::FunctionCallMixedArgTypes],
    fb_inheritance_options()
);

rule_err!(
    #[spec_test(REQ_CB_analyzer_051)]
    apply_when_inherited_method_input_omitted_then_wrong_arg_count,
    "
FUNCTION_BLOCK FB_Base
METHOD Scale : DINT
VAR_INPUT v : DINT; k : DINT; END_VAR
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
END_FUNCTION_BLOCK
PROGRAM main
VAR d : FB_Derived; r : DINT; END_VAR
r := d.Scale(v := 1);
END_PROGRAM",
    [Problem::FunctionCallWrongArgCount],
    fb_inheritance_options()
);

/// The options that bind positional inputs before named ones, with
/// methods.
fn positional_prefix() -> CompilerOptions {
    CompilerOptions {
        allow_positional_prefix_call: true,
        ..fb_inheritance_options()
    }
}

rule_ok!(
    /// The prefix binds to `VAR_INPUT`s only, so `b` is the second.
    #[spec_test(REQ_CB_analyzer_063)]
    apply_when_method_positional_prefix_allowed_then_ok,
    &method_call("inst.M(1, 2, io := t);"),
    positional_prefix()
);

rule_err!(
    /// A method's inputs are fresh on every call, so the prefix form
    /// supplies them all as a formal call does.
    #[spec_test(REQ_CB_analyzer_063)]
    apply_when_method_positional_prefix_omits_input_then_wrong_arg_count,
    &method_call("inst.M(1, io := t);"),
    [Problem::FunctionCallWrongArgCount],
    positional_prefix()
);

rule_err!(
    #[spec_test(REQ_CB_analyzer_064)]
    apply_when_method_positional_after_named_then_only_mixed,
    &method_call("inst.M(io := t, 1);"),
    [Problem::FunctionCallMixedArgTypes],
    positional_prefix()
);

rule_err!(
    #[spec_test(REQ_CB_analyzer_065)]
    apply_when_method_named_input_bound_by_position_then_duplicate,
    &method_call("inst.M(1, a := 2, io := t, b := 3);"),
    [Problem::FunctionCallDuplicateNamedArg],
    positional_prefix()
);

rule_err!(
    #[spec_test(REQ_CB_analyzer_066)]
    apply_when_method_positional_prefix_more_than_inputs_then_requires_formal,
    &method_call("inst.M(1, 2, 3, io := t);"),
    [Problem::FunctionInvocationRequiresFormal],
    positional_prefix()
);

/// A program that calls `call` on an instance of a block whose method `W`
/// has two inputs, as TcUnit's `FB_FileControl.Write` does.
fn write_call(call: &str) -> String {
    format!(
        "
FUNCTION_BLOCK FB
METHOD W : DINT
VAR_INPUT p : DINT; size : DINT; END_VAR
W := p + size;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM main
VAR inst : FB; r : DINT; END_VAR
{call}
END_PROGRAM"
    )
}

/// The options that bind named first inputs before positional ones.
fn positional_after_named() -> CompilerOptions {
    CompilerOptions {
        allow_positional_after_named_call: true,
        ..fb_inheritance_options()
    }
}

rule_ok!(
    #[spec_test(REQ_CB_analyzer_075)]
    apply_when_method_positional_after_named_allowed_then_ok,
    &write_call("r := inst.W(p := 1, 2);"),
    positional_after_named()
);

rule_err!(
    #[spec_test(REQ_CB_analyzer_076)]
    apply_when_method_positional_after_named_not_allowed_then_positional_after_named_not_allowed,
    &write_call("r := inst.W(p := 1, 2);"),
    [Problem::PositionalAfterNamedCallNotAllowed],
    fb_inheritance_options()
);

rule_err!(
    #[spec_test(REQ_CB_analyzer_077)]
    apply_when_method_positional_after_named_not_first_input_then_only_mixed,
    &write_call("r := inst.W(size := 2, 1);"),
    [Problem::FunctionCallMixedArgTypes],
    positional_after_named()
);

rule_err!(
    #[spec_test(REQ_CB_analyzer_078)]
    apply_when_method_positional_after_named_more_than_inputs_then_requires_formal,
    &write_call("r := inst.W(p := 1, 2, 3);"),
    [Problem::FunctionInvocationRequiresFormal],
    positional_after_named()
);

// --- Receivers that follow fields, subscripts and dereferences ---

/// TwinCAT, which has `POINTER TO`, `REFERENCE TO` and methods.
fn twincat() -> CompilerOptions {
    CompilerOptions::from_dialect(ironplc_parser::options::Dialect::TwinCat)
}

/// `FB_Motor` with a method with a result and one without, `FB_Axis` holding
/// a motor, and `FB_Fast`, which extends `FB_Motor` and overrides `Start`.
const MOTORS: &str = "
FUNCTION_BLOCK FB_Motor
VAR
    n : INT;
END_VAR
METHOD Start
VAR_INPUT
    speed : INT;
END_VAR
    n := speed;
END_METHOD
METHOD Rate : INT
    Rate := n;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Fast EXTENDS FB_Motor
METHOD Start
VAR_INPUT
    speed : INT;
END_VAR
    n := speed * 2;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Axis
VAR
    drive : FB_Motor;
    pDrive : POINTER TO FB_Motor;
    r : INT;
END_VAR
METHOD Run
    THIS^.drive.Start(speed := 1);
    r := THIS^.pDrive^.Rate();
END_METHOD
END_FUNCTION_BLOCK
";

/// `MOTORS` with a program that declares the receivers and runs `body`.
fn with_main(body: &str) -> String {
    format!(
        "{MOTORS}
PROGRAM main
VAR
    m : FB_Motor;
    axis : FB_Axis;
    motors : ARRAY[1..2] OF FB_Motor;
    p : POINTER TO FB_Motor;
    ps : ARRAY[1..2] OF POINTER TO FB_Motor;
    rf : REFERENCE TO FB_Motor;
    pi : POINTER TO INT;
    i : INT := 1;
    r : INT;
END_VAR
{body}
END_PROGRAM"
    )
}

fn receiver_codes(body: &str) -> Vec<String> {
    rule_diagnostics(apply, &with_main(body), &twincat())
        .iter()
        .map(|diagnostic| diagnostic.code.clone())
        .collect()
}

#[test]
fn apply_when_nested_field_receiver_then_ok() {
    assert!(receiver_codes("axis.drive.Start(speed := 1); r := axis.drive.Rate();").is_empty());
}

#[test]
fn apply_when_array_element_receiver_then_ok() {
    assert!(receiver_codes("motors[i].Start(speed := 1); r := motors[2].Rate();").is_empty());
}

#[test]
fn apply_when_rate_through_pointer_not_overridden_then_ok() {
    assert!(receiver_codes("p := ADR(m); r := p^.Rate();").is_empty());
}

#[test]
fn apply_when_rate_through_element_of_array_of_pointers_then_ok() {
    assert!(receiver_codes("r := ps[i]^.Rate() + 1;").is_empty());
}

#[test]
fn apply_when_self_ref_then_field_receiver_in_method_then_ok() {
    // `FB_Axis.Run` calls through `THIS^.drive` and `THIS^.pDrive^`.
    assert!(receiver_codes("axis.Run();").is_empty());
}

#[test]
fn apply_when_rate_through_reference_to_then_ok() {
    assert!(receiver_codes("rf REF= m; r := rf.Rate();").is_empty());
}

#[test]
fn apply_when_method_through_pointer_overridden_by_derived_block_then_p9999() {
    let errors = rule_diagnostics(apply, &with_main("p^.Start(speed := 1);"), &twincat());

    assert_eq!(diagnostic_codes(&errors), [NOT_IMPLEMENTED_CODE]);
    assert!(errors[0]
        .primary
        .message
        .contains("through p^, which may refer to an instance of FB_Fast, which overrides it"));
}

#[test]
fn apply_when_method_through_reference_to_overridden_by_derived_block_then_p9999() {
    assert_eq!(
        receiver_codes("rf.Start(speed := 1);"),
        [NOT_IMPLEMENTED_CODE]
    );
}

#[test]
fn apply_when_overridden_method_through_field_not_deref_then_ok() {
    // A field holds an instance of its declared type, so the call is static.
    assert!(receiver_codes("axis.drive.Start(speed := 1);").is_empty());
}

#[test]
fn apply_when_receiver_is_pointer_to_non_block_then_p4012_at_receiver() {
    let errors = rule_diagnostics(apply, &with_main("pi^.Start(speed := 1);"), &twincat());

    assert_eq!(
        diagnostic_codes(&errors),
        [Problem::FunctionBlockNotInScope.code()]
    );
    assert_eq!("Method receiver", errors[0].primary.message);
}

#[test]
fn apply_when_receiver_field_not_declared_then_p4012() {
    assert_eq!(
        receiver_codes("axis.missing.Start(speed := 1);"),
        [Problem::FunctionBlockNotInScope.code()]
    );
}

#[test]
fn apply_when_method_not_declared_on_receiver_block_then_p4046() {
    assert_eq!(
        receiver_codes("ps[i]^.Stop();"),
        [Problem::MethodNotFound.code()]
    );
}

#[test]
fn apply_when_method_without_result_in_expression_then_p4057() {
    assert_eq!(
        receiver_codes("r := axis.drive.Start(speed := 1);"),
        [Problem::MethodCallWithoutReturnValue.code()]
    );
}

#[test]
fn apply_when_receiver_field_is_interface_then_p9999() {
    let program = "
INTERFACE I_Comm
METHOD Send : BOOL
END_METHOD
END_INTERFACE

FUNCTION_BLOCK FB_Device
VAR
    comm : I_Comm;
END_VAR
END_FUNCTION_BLOCK

PROGRAM main
VAR
    d : FB_Device;
    ok : BOOL;
END_VAR
    ok := d.comm.Send();
END_PROGRAM";

    let errors = rule_diagnostics(apply, program, &twincat());

    assert_eq!(diagnostic_codes(&errors), [NOT_IMPLEMENTED_CODE]);
}

#[test]
fn apply_when_inherited_method_through_pointer_then_ok() {
    let program = format!(
        "{MOTORS}
FUNCTION_BLOCK FB_Slow EXTENDS FB_Motor
END_FUNCTION_BLOCK

PROGRAM main
VAR
    p : POINTER TO FB_Slow;
    r : INT;
END_VAR
    r := p^.Rate();
END_PROGRAM"
    );

    assert!(rule_diagnostics(apply, &program, &twincat()).is_empty());
}
