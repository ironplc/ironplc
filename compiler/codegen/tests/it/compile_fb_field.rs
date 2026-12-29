//! Tests of the fields of function block instances read and written from the
//! lowered program.

use ironplc_parser::options::CompilerOptions;
use rstest::rstest;

use crate::common::{try_parse_and_compile, Duration, Snapshot};
use crate::compile_body::{assert_compiles, compile_and_run, compile_and_run_agreeing, options};

/// A block with fields of several types, which no test calls.
const BLOCK: &str = "
    FUNCTION_BLOCK B
      VAR_INPUT a : DINT; w : WORD; t : TIME; END_VAR
      VAR_OUTPUT q : BOOL; END_VAR
      q := a > 0;
    END_FUNCTION_BLOCK";

/// A field of a user-defined and of a standard block is read and written
/// outside a call, a member initializer sets one, and a bit of a field is
/// written and read.
#[test]
fn run_when_block_fields_read_and_written_then_values() {
    let snapshot = compile_and_run(&format!(
        "{BLOCK}
         PROGRAM main
           VAR b : B := (t := T#250MS); c : CTU; s : TON := (PT := T#2S);
               r1 : DINT; r2 : BOOL; r3 : TIME; r4 : WORD; r5 : BOOL; r6 : INT; r7 : TIME;
               r8 : BOOL; END_VAR
           b.a := 41;
           b.a := b.a + 1;
           r1 := b.a;
           r2 := b.q;
           r3 := b.t;
           b.w.3 := TRUE;
           r4 := b.w;
           r5 := b.w.3;
           c.PV := 7;
           r6 := c.PV;
           r7 := s.PT;
           r8 := c.Q;
         END_PROGRAM"
    ));
    assert_eq!(snapshot.read_as::<i32>("r1"), 42);
    assert_eq!(snapshot.read_as::<u64>("r2"), 0);
    assert_eq!(snapshot.read("r3"), Duration::milliseconds(250));
    assert_eq!(snapshot.read_as::<u64>("r4"), 8);
    assert_eq!(snapshot.read_as::<u64>("r5"), 1);
    assert_eq!(snapshot.read_as::<i32>("r6"), 7);
    assert_eq!(snapshot.read("r7"), Duration::milliseconds(2000));
    assert_eq!(snapshot.read_as::<u64>("r8"), 0);
}

/// A field of a block lowers and compiles. A bit of a field is written with
/// the field addressed once (REQ-LOW-codegen-121).
#[rstest]
#[case::read("d := b.a;")]
#[case::read_output("x := b.q;")]
#[case::write("b.a := d;")]
#[case::write_constant("b.a := 7;")]
#[case::read_and_write("b.a := b.a + d;")]
#[case::bit_of_field("b.w.3 := x;")]
#[case::read_standard_block("d := c.CV;")]
#[case::read_standard_block_output("x := t.Q;")]
#[case::write_standard_block("c.PV := 7;")]
fn compile_when_block_field_lowered_then_compiles(#[case] statement: &str) {
    let source = format!(
        "{BLOCK}
         PROGRAM main
           VAR b : B; c : CTU; t : TON; d : DINT; x : BOOL; END_VAR
           {statement}
         END_PROGRAM"
    );
    assert_compiles(&source);
}

/// A statement in the body of a block whose variables include an array,
/// references and a string, which the block's lowered type holds in the
/// order it declares them (REQ-LOW-lowering-170), lowers and compiles, as
/// does a read of the output the block declares after them.
#[rstest]
#[case::ref_of_field("own := REF(n);")]
#[case::through_reference_field("own^ := own^ + 1;")]
#[case::reference_copied("copy := src;")]
#[case::element_through_reference("n := src^[1];")]
#[case::element_through_copied_reference("copy^[0] := 99;")]
fn compile_when_block_field_of_any_type_lowered_then_compiles(#[case] statement: &str) {
    let source = format!(
        "FUNCTION_BLOCK H
           VAR_INPUT src : REF_TO ARRAY[0..4] OF INT; END_VAR
           VAR a : ARRAY[0..4] OF INT; own : REF_TO DINT; copy : REF_TO ARRAY[0..4] OF INT;
               n : DINT; s : STRING[8]; END_VAR
           VAR_OUTPUT o : DINT; END_VAR
           {statement}
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR h : H; d : DINT; END_VAR
           d := h.o;
         END_PROGRAM"
    );
    assert_compiles(&source);
}

/// A block's string declared through a type alias has a run of the data
/// region, as one declared `STRING[20]` does, and an assignment to it in the
/// block's body lowers and compiles (REQ-LOW-codegen-199).
#[test]
fn compile_when_block_string_through_alias_then_compiles() {
    assert_compiles(
        "TYPE Name : STRING[20]; END_TYPE
         FUNCTION_BLOCK B
           VAR s : Name; END_VAR
           s := 'abc';
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR f : B; END_VAR
           f();
         END_PROGRAM",
    );
}

/// A block with string, wide-string, structure and array fields, whose body
/// reads none of them. Each keeps a run of the data region of its own, whose
/// offset its slot holds (REQ-LOW-codegen-219, REQ-LOW-codegen-235);
/// `end_to_end_block_string_field.rs` runs the strings.
const AGGREGATES: &str = "
    TYPE P : STRUCT x : DINT; END_STRUCT; END_TYPE
    FUNCTION_BLOCK S
      VAR_INPUT s : STRING; w : WSTRING; p : P; a : ARRAY[1..2] OF DINT; n : DINT; END_VAR
      VAR_OUTPUT qs : STRING; qw : WSTRING; q : DINT; END_VAR
      q := n + 1;
    END_FUNCTION_BLOCK
    FUNCTION LENGTH : DINT
      VAR_INPUT text : STRING; END_VAR
      LENGTH := LEN(text);
    END_FUNCTION";

/// A string, structure or array field of another instance, as a call's
/// input or output (REQ-LOW-lowering-069) or read or written outside a call,
/// lowers and compiles.
#[rstest]
#[case::string_input("f(s := t);")]
#[case::wide_string_input("f(w := u);")]
#[case::string_output("f(qs => t);")]
#[case::wide_string_output("f(qw => u);")]
#[case::string_literal_input("f(s := 'lit');")]
#[case::string_operation_input("f(s := CONCAT(t, t));")]
#[case::string_input_from_field("f(s := g.qs);")]
#[case::structure_input("f(p := v);")]
#[case::array_input("f(a := arr);")]
#[case::structure_input_from_field("f(p := g.p);")]
#[case::every_input_and_output(
    "f(s := t, w := u, p := v, a := arr, n := 1, qs => t, qw => u, q => r);"
)]
#[case::string_read("t := f.qs;")]
#[case::string_written("f.s := t;")]
#[case::string_literal_written("f.s := 'lit';")]
#[case::string_field_to_field("g.s := f.qs;")]
#[case::string_length("r := LEN(f.qs);")]
#[case::string_operand("t := CONCAT(f.qs, t);")]
#[case::string_compared("IF f.qs = t THEN r := 1; END_IF;")]
#[case::string_argument("r := LENGTH(text := f.qs);")]
#[case::string_in_subscript("arr[LEN(f.qs)] := 1;")]
#[case::structure_written("f.p := v;")]
#[case::array_written("f.a := arr;")]
#[case::structure_field_to_field("g.p := f.p;")]
fn compile_when_string_or_aggregate_field_lowered_then_compiles(#[case] statement: &str) {
    let source = format!(
        "{AGGREGATES}
         PROGRAM main
           VAR f : S; g : S; t : STRING := 'b'; u : WSTRING := \"c\"; v : P := (x := 5);
               arr : ARRAY[1..2] OF DINT; r : DINT; END_VAR
           {statement}
         END_PROGRAM"
    );
    assert_compiles(&source);
}

/// Calls that pass strings, a structure and an array, and a later write to
/// the arguments, leave every variable with the same values on every
/// backend, and the scalar input and output pass as they do for a block with
/// only scalar fields.
#[test]
fn run_when_string_and_aggregate_inputs_passed_then_backends_agree() {
    let snapshot = compile_and_run_agreeing(&format!(
        "{AGGREGATES}
         PROGRAM main
           VAR f : S; t : STRING := 'b'; v : P := (x := 5); arr : ARRAY[1..2] OF DINT;
               first : DINT; second : DINT; END_VAR
           f(s := t, p := v, a := arr, n := 1, qs => t, q => first);
           v.x := 9;
           arr[1] := 9;
           f.p := v;
           f(p := v, a := arr, n := first, q => second);
         END_PROGRAM"
    ));
    assert_eq!(snapshot.read_as::<i32>("first"), 2);
    assert_eq!(snapshot.read_as::<i32>("second"), 3);
}

/// An array and a structure that hold a string, a field of which has no run
/// of the data region of its own in a block (REQ-LOW-codegen-219), and a
/// block that takes such an array as a `VAR_IN_OUT`.
const NO_RUN: &str = "
    TYPE Names : ARRAY[0..1] OF STRING[5]; END_TYPE
    TYPE P : STRUCT a : INT; n : STRING[5]; END_STRUCT; END_TYPE
    FUNCTION_BLOCK G
      VAR_IN_OUT x : Names; END_VAR
    END_FUNCTION_BLOCK";

/// Fails unless compiling `source` is refused as not implemented yet, at
/// `labelled`, the text at the start of `anchor` in `source`.
fn assert_not_implemented_at(source: &str, anchor: &str, labelled: &str) {
    let diagnostic =
        try_parse_and_compile(source, &options()).expect_err("compile should refuse the program");
    assert_eq!(diagnostic.code, "P9999", "{diagnostic:?}");
    let start = source.find(anchor).unwrap();
    assert_eq!(
        (
            diagnostic.primary.location.start,
            diagnostic.primary.location.end
        ),
        (start, start + labelled.len()),
        "{:?}",
        &source[diagnostic.primary.location.start..diagnostic.primary.location.end]
    );
}

/// REQ-LOW-codegen-240: a structure or array field of a block that holds a
/// string has no run of its own, so its slot holds no offset of the field's
/// own, and an access through a reference to the field would read and write
/// another variable. The statement that makes the reference is refused:
/// `REF` of the field, in any section, and the field bound to a
/// `VAR_IN_OUT` of a call.
#[rstest]
#[case::array_of_strings("pn := REF(names);", ":= REF(names)", ":=")]
#[case::input("pn := REF(given);", ":= REF(given)", ":=")]
#[case::output("pn := REF(made);", ":= REF(made)", ":=")]
#[case::structure_with_string("pp := REF(p);", ":= REF(p)", ":=")]
#[case::array_of_structures_with_string("pps := REF(ps);", ":= REF(ps)", ":=")]
#[case::bound_to_in_out("g(x := names);", "g(x := names)", "g(x := names)")]
fn compile_when_reference_made_to_block_field_with_no_run_then_not_implemented(
    #[case] statement: &str,
    #[case] anchor: &str,
    #[case] labelled: &str,
) {
    let source = format!(
        "{NO_RUN}
         FUNCTION_BLOCK FB
           VAR_INPUT given : Names; END_VAR
           VAR_OUTPUT made : Names; END_VAR
           VAR names : Names; p : P; ps : ARRAY[0..1] OF P; g : G;
               pn : REF_TO Names; pp : REF_TO P; pps : REF_TO ARRAY[0..1] OF P; END_VAR
           {statement}
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR f : FB; END_VAR
           f();
         END_PROGRAM"
    );
    assert_not_implemented_at(&source, anchor, labelled);
}

/// REQ-LOW-codegen-240: the reference is refused where a method of the
/// block makes it, and where the body of a block that extends the block
/// does.
#[rstest]
#[case::in_method(
    "FUNCTION_BLOCK FB
       VAR names : Names; pn : REF_TO Names; END_VAR
       METHOD m : INT
         pn := REF(names);
         m := 1;
       END_METHOD
     END_FUNCTION_BLOCK"
)]
#[case::in_extending_block(
    "FUNCTION_BLOCK BASE
       VAR names : Names; pn : REF_TO Names; END_VAR
     END_FUNCTION_BLOCK
     FUNCTION_BLOCK FB EXTENDS BASE
       pn := REF(names);
     END_FUNCTION_BLOCK"
)]
fn compile_when_reference_made_to_block_field_with_no_run_from_another_body_then_not_implemented(
    #[case] blocks: &str,
) {
    let source = format!(
        "{NO_RUN}
         {blocks}
         PROGRAM main
           VAR f : FB; END_VAR
           f();
         END_PROGRAM"
    );
    assert_not_implemented_at(&source, ":= REF(names)", ":=");
}

/// REQ-LOW-codegen-240: a read through a reference to a block's array of
/// strings would give the string of the program that lies where the data
/// region starts, the offset the array's slot holds, so the program is
/// refused where it makes the reference.
#[test]
fn compile_when_block_array_of_strings_read_through_reference_then_not_implemented() {
    let source = "TYPE Names : ARRAY[0..1] OF STRING[5]; END_TYPE
         FUNCTION_BLOCK FB
           VAR names : Names; pn : REF_TO Names; t : STRING[5]; END_VAR
           VAR_OUTPUT seen : STRING[5]; END_VAR
           pn := REF(names);
           t := pn^[0];
           seen := t;
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR first : STRING[5] := 'zzzzz'; f : FB; r : STRING[5]; END_VAR
           f();
           r := f.seen;
         END_PROGRAM";
    assert_not_implemented_at(source, ":= REF(names)", ":=");
}

/// REQ-LOW-codegen-240: the slot of a block's input that is an array of
/// strings holds the offset of the caller's array, which a call stores
/// there, so a write through a reference to the input would change the
/// caller's variable, which an input is a copy of. The program is refused
/// where it makes the reference.
#[test]
fn compile_when_block_input_written_through_reference_then_not_implemented() {
    let source = "TYPE Names : ARRAY[0..1] OF STRING[5]; END_TYPE
         FUNCTION_BLOCK FB
           VAR_INPUT names : Names; END_VAR
           VAR pn : REF_TO Names; END_VAR
           pn := REF(names);
           pn^[0] := 'fbfb';
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR mine : Names; pm : REF_TO Names; f : FB; r1 : STRING[5]; END_VAR
           mine[0] := 'mine';
           pm := REF(mine);
           f(names := mine);
           r1 := mine[0];
         END_PROGRAM";
    assert_not_implemented_at(source, ":= REF(names)", ":=");
}

/// A block's array that holds no string has a run of its own in each
/// instance (REQ-LOW-codegen-219), and an array of strings in its
/// `VAR_TEMP` a run of its own too, so a reference to either names the
/// variable: what is read through it is what the block stored, not the
/// string of the program that lies where the data region starts.
#[test]
fn run_when_reference_made_to_block_variable_with_run_then_reads_variable() {
    let options = CompilerOptions {
        allow_ref_stack_variables: true,
        ..options()
    };
    let snapshot = Snapshot::run(
        "TYPE Names : ARRAY[0..1] OF STRING[5]; END_TYPE
         FUNCTION_BLOCK FB
           VAR a : ARRAY[0..2] OF INT; pa : REF_TO ARRAY[0..2] OF INT; pn : REF_TO Names; END_VAR
           VAR_TEMP names : Names; END_VAR
           VAR_OUTPUT n : INT; s : STRING[5]; END_VAR
           a[1] := 7;
           pa := REF(a);
           n := pa^[1];
           names[1] := 'temp';
           pn := REF(names);
           s := pn^[1];
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR first : STRING[5] := 'zzzzz'; f : FB; got : INT; text : STRING[5]; END_VAR
           f(n => got, s => text);
         END_PROGRAM",
        &options,
    );
    assert_eq!(snapshot.read_as::<i32>("got"), 7);
    assert_eq!(snapshot.read("text"), "temp");
    assert_eq!(snapshot.read("first"), "zzzzz");
}
