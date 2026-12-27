//! Tests of the object table the compiler writes, which lists each
//! variable a reference can name, and of the form each access through a
//! reference states (`specs/design/pointer-memory-model.md`, "The check").

use ironplc_container::{
    opcode, CharWidth, Container, FunctionId, HeldField, HeldType, ObjectTable, ScalarForm,
    ValueForm, VarIndex,
};
use ironplc_parser::options::{CompilerOptions, Dialect};
use ironplc_vm::error::Trap;
use rstest::rstest;
use spec_test_macro::spec_test;

use crate::common::{parse_and_compile, vm_var_index, Snapshot};
use crate::compile_body::options;

/// The capacity of a `STRING` declared with no length.
const DEFAULT_STRING_LENGTH: u16 = 254;

/// The object table of `source`, compiled.
fn compile(source: &str) -> (Container, ObjectTable) {
    let container = parse_and_compile(source, &options());
    let table = container
        .type_section
        .as_ref()
        .expect("the compiled container has a type section")
        .object_table
        .clone();
    (container, table)
}

/// The held type of each slot the table lists, by the slot's index.
fn listed_slots(table: &ObjectTable) -> Vec<(VarIndex, HeldType)> {
    table
        .slots
        .iter()
        .map(|slot| {
            (
                slot.var_index,
                table.held_types[usize::from(slot.held_type)].clone(),
            )
        })
        .collect()
}

/// The held type of each run the table lists, in the order they lie.
fn listed_runs(table: &ObjectTable) -> Vec<HeldType> {
    table
        .runs
        .iter()
        .map(|run| table.held_types[usize::from(run.held_type)].clone())
        .collect()
}

/// The index of the held type `held` in `table`.
fn held_index(table: &ObjectTable, held: &HeldType) -> u16 {
    table
        .held_types
        .iter()
        .position(|listed| listed == held)
        .expect("the table has the held type") as u16
}

/// The slot of the variable named `name` of a function, which the debug
/// section names.
fn function_var_index(container: &Container, name: &str) -> VarIndex {
    let debug = container.debug_section.as_ref().unwrap();
    debug
        .var_names
        .iter()
        .find(|variable| variable.name == name)
        .expect("the function's variable has a name")
        .var_index
}

/// REQ-PMM-codegen-020: a variable a reference is made to is listed: one
/// in a slot by its slot, as it is held, and a string by its run.
#[spec_test(REQ_PMM_codegen_020)]
fn compile_when_reference_made_to_variable_then_listed() {
    let (container, table) = compile(
        "PROGRAM main
           VAR x : INT; s : STRING; p : REF_TO INT; ps : REF_TO STRING; END_VAR
           p := REF(x);
           ps := REF(s);
         END_PROGRAM",
    );

    assert_eq!(
        listed_slots(&table),
        vec![(
            vm_var_index(&container, "x"),
            HeldType::Scalar(ScalarForm::S16)
        )]
    );
    assert_eq!(
        listed_runs(&table),
        vec![HeldType::String {
            char_width: CharWidth::Narrow,
            max_length: DEFAULT_STRING_LENGTH,
        }]
    );
}

/// REQ-PMM-codegen-021: a reference to an element of an array or a field
/// of a structure lists the run of the whole variable, and for a variable
/// of a function block, its run in each instance.
#[spec_test(REQ_PMM_codegen_021)]
fn compile_when_reference_made_to_element_then_whole_run_listed() {
    let source = "TYPE P : STRUCT a : DINT; b : INT; END_STRUCT; END_TYPE
         FUNCTION BUMP : BOOL VAR_IN_OUT v : INT; END_VAR
           v := v + 1;
           BUMP := TRUE;
         END_FUNCTION
         FUNCTION_BLOCK FB
           VAR arr : ARRAY[0..1] OF INT; ok : BOOL; END_VAR
           VAR_OUTPUT seen : INT; END_VAR
           ok := BUMP(arr[1]);
           seen := arr[1];
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR a : ARRAY[1..3] OF INT; s : P; f1 : FB; f2 : FB; ok : BOOL;
               first : INT; second : INT; END_VAR
           ok := BUMP(a[2]);
           ok := BUMP(s.b);
           f1();
           f2();
           f2();
           first := f1.seen;
           second := f2.seen;
         END_PROGRAM";
    let (_, table) = compile(source);

    let int = held_index(&table, &HeldType::Scalar(ScalarForm::S16));
    let dint = held_index(&table, &HeldType::Scalar(ScalarForm::B32));
    let mut runs = listed_runs(&table);
    runs.sort_by_key(|held| format!("{held:?}"));
    let of_block = HeldType::Array {
        element: int,
        count: 2,
        stride: 8,
    };
    let mut expected = vec![
        HeldType::Array {
            element: int,
            count: 3,
            stride: 8,
        },
        HeldType::Structure {
            size: 16,
            fields: vec![
                HeldField {
                    offset: 0,
                    held_type: dint,
                },
                HeldField {
                    offset: 8,
                    held_type: int,
                },
            ],
        },
        of_block.clone(),
        of_block,
    ];
    expected.sort_by_key(|held| format!("{held:?}"));
    assert_eq!(runs, expected);

    // Each instance's own array is reached, and the program's variables.
    let snapshot = Snapshot::run(source, &options());
    assert_eq!(snapshot.read_as::<i64>("first"), 1);
    assert_eq!(snapshot.read_as::<i64>("second"), 2);
}

/// REQ-PMM-codegen-022: a variable passed to a `VAR_IN_OUT` parameter is
/// listed, and so is the variable of a callee whose output a call reads.
#[spec_test(REQ_PMM_codegen_022)]
fn compile_when_in_out_argument_and_output_read_then_listed() {
    let (container, table) = compile(
        "FUNCTION F : BOOL
           VAR_IN_OUT v : DINT; END_VAR
           VAR_OUTPUT c : SINT; END_VAR
           v := v + 1;
           c := 2;
           F := TRUE;
         END_FUNCTION
         PROGRAM main
           VAR x : DINT; b : SINT; ok : BOOL; END_VAR
           ok := F(v := x, c => b);
         END_PROGRAM",
    );

    let mut expected = vec![
        (
            vm_var_index(&container, "x"),
            HeldType::Scalar(ScalarForm::B32),
        ),
        (
            function_var_index(&container, "c"),
            HeldType::Scalar(ScalarForm::S8),
        ),
    ];
    expected.sort_by_key(|(index, _)| index.raw());
    assert_eq!(listed_slots(&table), expected);
    assert_eq!(table.runs, vec![]);
}

/// REQ-PMM-codegen-023: a variable no reference is made to is not listed.
#[spec_test(REQ_PMM_codegen_023)]
fn compile_when_no_reference_made_to_variable_then_not_listed() {
    let (_, none) = compile(
        "PROGRAM main
           VAR x : INT; a : ARRAY[1..3] OF INT; s : STRING[10]; END_VAR
           x := a[1];
         END_PROGRAM",
    );
    assert_eq!(none, ObjectTable::default());

    let (container, one) = compile(
        "PROGRAM main
           VAR x : INT; y : INT; p : REF_TO INT; END_VAR
           p := REF(x);
           y := p^;
         END_PROGRAM",
    );
    assert_eq!(
        listed_slots(&one),
        vec![(
            vm_var_index(&container, "x"),
            HeldType::Scalar(ScalarForm::S16)
        )]
    );
}

/// Every instruction of the scan function of `container` with the opcode
/// `op`, as its operand bytes.
fn operands_of(container: &Container, op: u8) -> Vec<Vec<u8>> {
    let bytecode = container
        .code
        .get_function_bytecode(FunctionId::new(1))
        .unwrap();
    opcode::decode_body(bytecode)
        .map(|instruction| instruction.unwrap())
        .filter(|instruction| instruction.opcode == op)
        .map(|instruction| instruction.operands.to_vec())
        .collect()
}

/// REQ-PMM-codegen-024: a load and a store through a reference state the
/// form of the value's type: its width, its sign when it is narrower than
/// 32 bits, or that it is a reference.
#[spec_test(REQ_PMM_codegen_024)]
#[rstest]
#[case::bool("BOOL", ValueForm::Scalar(ScalarForm::Bool))]
#[case::sint("SINT", ValueForm::Scalar(ScalarForm::S8))]
#[case::usint("USINT", ValueForm::Scalar(ScalarForm::U8))]
#[case::byte("BYTE", ValueForm::Scalar(ScalarForm::U8))]
#[case::int("INT", ValueForm::Scalar(ScalarForm::S16))]
#[case::uint("UINT", ValueForm::Scalar(ScalarForm::U16))]
#[case::word("WORD", ValueForm::Scalar(ScalarForm::U16))]
#[case::dint("DINT", ValueForm::Scalar(ScalarForm::B32))]
#[case::udint("UDINT", ValueForm::Scalar(ScalarForm::B32))]
#[case::real("REAL", ValueForm::Scalar(ScalarForm::B32))]
#[case::lint("LINT", ValueForm::Scalar(ScalarForm::B64))]
#[case::lreal("LREAL", ValueForm::Scalar(ScalarForm::B64))]
#[case::reference("REF_TO INT", ValueForm::Reference)]
fn compile_when_value_followed_through_reference_then_states_its_form(
    #[case] ty: &str,
    #[case] form: ValueForm,
) {
    let (container, _) = compile(&format!(
        "PROGRAM main
           VAR x : {ty}; y : {ty}; p : REF_TO {ty}; END_VAR
           p := REF(x);
           y := p^;
           p^ := y;
         END_PROGRAM"
    ));

    assert_eq!(
        operands_of(&container, opcode::LOAD_INDIRECT),
        vec![vec![form.as_u8()]]
    );
    assert_eq!(
        operands_of(&container, opcode::STORE_INDIRECT),
        vec![vec![form.as_u8()]]
    );
}

/// An element read and written through a reference to an array states the
/// form of the element's type, after the reference's slot and the array's
/// descriptor.
#[test]
fn compile_when_element_followed_through_reference_then_states_its_form() {
    let (container, _) = compile(
        "PROGRAM main
           VAR a : ARRAY[1..3] OF INT; pa : REF_TO ARRAY[1..3] OF INT; y : INT; END_VAR
           pa := REF(a);
           y := pa^[2];
           pa^[2] := y;
         END_PROGRAM",
    );
    let form = ValueForm::Scalar(ScalarForm::S16).as_u8();

    for op in [opcode::LOAD_ARRAY_DEREF, opcode::STORE_ARRAY_DEREF] {
        let operands = operands_of(&container, op);
        assert_eq!(operands.len(), 1, "one instruction of opcode {op:#x}");
        assert_eq!(operands[0].len(), 5);
        assert_eq!(operands[0][4], form);
    }
}

/// REQ-PMM-codegen-025: a pointer the compiler binds to a variable of
/// another type that is held the same way reads and writes the variable,
/// as it did before the check.
#[spec_test(REQ_PMM_codegen_025)]
fn run_when_pointer_bound_to_variable_held_the_same_way_then_reads_and_writes_it() {
    let snapshot = Snapshot::run(
        "PROGRAM main
           VAR r : REAL := 1.0; d : DINT := -1; w : WORD;
               pd : POINTER TO DWORD; pu : POINTER TO UDINT; pw : POINTER TO UINT;
               bits : DWORD; high : UDINT; END_VAR
           pd := ADR(r);
           bits := pd^;
           pu := ADR(d);
           high := pu^;
           pw := ADR(w);
           pw^ := 65535;
         END_PROGRAM",
        &CompilerOptions::from_dialect(Dialect::Codesys),
    );

    assert_eq!(snapshot.read_as::<i64>("bits"), 0x3F80_0000);
    assert_eq!(snapshot.read_as::<i64>("high"), 0xFFFF_FFFF);
    assert_eq!(snapshot.read_as::<i64>("w"), 65535);
}

/// A reference to a whole array or structure names the variable's slot,
/// which holds the offset of its run, so the slot and the run are both
/// listed. A variable of a function block has a run in each instance.
#[test]
fn compile_when_reference_made_to_whole_array_then_slot_and_runs_listed() {
    let source = "TYPE V2 : ARRAY[0..1] OF INT; V3 : ARRAY[0..2] OF INT; END_TYPE
         FUNCTION_BLOCK FB
           VAR vals : V2; pv : REF_TO V2; END_VAR
           VAR_OUTPUT seen : INT; END_VAR
           pv := REF(vals);
           pv^[1] := pv^[1] + 3;
           seen := vals[1];
         END_FUNCTION_BLOCK
         PROGRAM main
           VAR f : FB; g : FB; a : V3; pa : REF_TO V3;
               r1 : INT; r2 : INT; r3 : INT; END_VAR
           f(); g(); g();
           pa := REF(a);
           pa^[2] := 9;
           r1 := f.seen; r2 := g.seen; r3 := a[2];
         END_PROGRAM";
    let options = CompilerOptions::from_dialect(Dialect::Codesys);
    let container = parse_and_compile(source, &options);
    let table = &container.type_section.as_ref().unwrap().object_table;

    let int = held_index(table, &HeldType::Scalar(ScalarForm::S16));
    let of = |count| HeldType::Array {
        element: int,
        count,
        stride: 8,
    };
    let mut slots: Vec<HeldType> = listed_slots(table)
        .into_iter()
        .map(|(_, held)| held)
        .collect();
    slots.sort_by_key(|held| format!("{held:?}"));
    assert_eq!(slots, vec![of(2), of(3)]);
    let mut runs = listed_runs(table);
    runs.sort_by_key(|held| format!("{held:?}"));
    assert_eq!(runs, vec![of(2), of(2), of(3)]);

    let snapshot = Snapshot::run(source, &options);
    assert_eq!(snapshot.read_as::<i64>("r1"), 3);
    assert_eq!(snapshot.read_as::<i64>("r2"), 6);
    assert_eq!(snapshot.read_as::<i64>("r3"), 9);
}

/// REQ-PMM-codegen-026: an output of a function that the function passes
/// on to a `VAR_IN_OUT` parameter is listed as the value its own variable
/// holds, and so is the result of a function whose field is passed on.
#[spec_test(REQ_PMM_codegen_026)]
fn compile_when_reference_made_to_output_or_result_then_listed_as_its_value() {
    let source = "TYPE P : STRUCT a : INT; b : INT; END_STRUCT; END_TYPE
         FUNCTION BUMP : BOOL VAR_IN_OUT v : INT; END_VAR
           v := v + 1;
           BUMP := TRUE;
         END_FUNCTION
         FUNCTION F : INT
           VAR_OUTPUT o : INT; END_VAR
           VAR ok : BOOL; END_VAR
           o := 1;
           ok := BUMP(o);
           F := o;
         END_FUNCTION
         FUNCTION G : P
           VAR ok : BOOL; END_VAR
           G.a := 5;
           G.b := 7;
           ok := BUMP(G.b);
           ok := BUMP(G.a);
         END_FUNCTION
         PROGRAM main
           VAR s : P; r : INT; r1 : INT; r2 : INT; END_VAR
           r := F();
           s := G();
           r1 := s.a;
           r2 := s.b;
         END_PROGRAM";
    let (container, table) = compile(source);

    let int = held_index(&table, &HeldType::Scalar(ScalarForm::S16));
    assert_eq!(
        listed_slots(&table),
        vec![(
            function_var_index(&container, "o"),
            HeldType::Scalar(ScalarForm::S16)
        )]
    );
    assert_eq!(
        listed_runs(&table),
        vec![HeldType::Structure {
            size: 16,
            fields: vec![
                HeldField {
                    offset: 0,
                    held_type: int,
                },
                HeldField {
                    offset: 8,
                    held_type: int,
                },
            ],
        }]
    );

    let snapshot = Snapshot::run(source, &options());
    assert_eq!(snapshot.read_as::<i64>("r"), 2);
    assert_eq!(snapshot.read_as::<i64>("r1"), 6);
    assert_eq!(snapshot.read_as::<i64>("r2"), 8);
}

/// A `VAR_IN_OUT` parameter passed on to another call hands on the
/// reference its caller made, so nothing is listed for it: what the
/// reference names was listed where it was made.
#[test]
fn compile_when_in_out_parameter_passed_on_then_only_the_callers_variable_listed() {
    let source = "FUNCTION BUMP : BOOL VAR_IN_OUT v : INT; END_VAR
           v := v + 1;
           BUMP := TRUE;
         END_FUNCTION
         FUNCTION TWICE : BOOL VAR_IN_OUT v : INT; END_VAR
           TWICE := BUMP(v) AND BUMP(v);
         END_FUNCTION
         PROGRAM main
           VAR x : INT; ok : BOOL; END_VAR
           ok := TWICE(x);
         END_PROGRAM";
    let (container, table) = compile(source);

    assert_eq!(
        listed_slots(&table),
        vec![(
            vm_var_index(&container, "x"),
            HeldType::Scalar(ScalarForm::S16)
        )]
    );
    assert_eq!(table.runs, vec![]);
    assert_eq!(Snapshot::run(source, &options()).read_as::<i64>("x"), 2);
}

/// REQ-PMM-vm-009, end to end: an array of strings of a function block
/// has no run of its own, so a reference to it leads to no variable. The
/// program stops, and does not read the string of the program that lies
/// at the offset the array's slot holds.
#[test]
fn run_when_reference_made_to_block_variable_with_no_run_then_invalid_reference() {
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

    let (snapshot, fault) =
        Snapshot::try_run(source, &CompilerOptions::from_dialect(Dialect::Codesys));

    let fault = fault.expect("the scan traps");
    assert!(
        matches!(fault.trap, Trap::InvalidReference(_)),
        "trapped with {:?}",
        fault.trap
    );
    assert_eq!(snapshot.read("first"), "zzzzz");
    assert_eq!(snapshot.read("r"), "");
}
