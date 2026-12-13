//! End-to-end tests for a STRING field of an array-of-struct element, such as
//! `MyBay.Devices.MeterQRScanner[i].LastCode` (#1382).
//!
//! Each element's copy of the field is one structure apart, so it is reached
//! through a strided STRING descriptor (ADR-0054), and its header is written
//! by one `STR_INIT_ARRAY` per field at initialization. So is that of each
//! string an element holds deeper, which a copy out of the element carries
//! into its destination.
//!
//! STRING values cannot be read as a slot, so `LEN` and comparisons witness
//! them. A comparison reads the field into a plain variable first: the
//! analyzer leaves an array-of-struct element field untyped inside an
//! expression, which codegen rejects for any field type (#1791).

use crate::common::{parse_and_try_run, try_parse_and_compile};
use ironplc_parser::options::CompilerOptions;
use ironplc_vm::error::Trap;

// Each element holds its own value, the primitive fields on either side of
// the STRING are untouched (a wrong stride would overwrite a neighbour), a
// longer value is truncated to the field's length, and the characters -- not
// only the length -- survive a copy out.
e2e_i32!(
    end_to_end_when_element_string_fields_written_in_loop_then_elements_and_neighbours_distinct,
    "
TYPE Item : STRUCT
  a : DINT;
  code : STRING[5];
  b : DINT;
END_STRUCT;
END_TYPE

TYPE Holder : STRUCT
  items : ARRAY[1..3] OF Item;
END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    len1 : DINT;
    len2 : DINT;
    len3 : DINT;
    sum_a : DINT;
    sum_b : DINT;
    same : DINT;
    h : Holder;
    i : INT;
    s : STRING[5];
  END_VAR
  FOR i := 1 TO 3 DO
    h.items[i].a := i;
    h.items[i].b := 10 * i;
  END_FOR;
  h.items[1].code := 'x';
  h.items[2].code := 'yy';
  h.items[3].code := 'zzzzzzz';
  FOR i := 1 TO 3 DO
    sum_a := sum_a + h.items[i].a;
    sum_b := sum_b + h.items[i].b;
  END_FOR;
  i := 1;
  len1 := LEN(h.items[i].code);
  i := 2;
  len2 := LEN(h.items[i].code);
  i := 3;
  len3 := LEN(h.items[i].code);
  s := h.items[2].code;
  IF s = 'yy' THEN
    same := 1;
  END_IF;
END_PROGRAM
",
    &[
        ("len1", 1),
        ("len2", 2),
        ("len3", 5),
        ("sum_a", 6),
        ("sum_b", 60),
        ("same", 1)
    ],
);

// The array of structures sits inside a nested structure, as in the reported
// program (`MyBay.Devices.MeterQRScanner[i].LastCode`).
e2e_i32!(
    end_to_end_when_element_string_field_in_nested_structure_written_in_loop_then_reads_back,
    "
TYPE QRScanner : STRUCT
  Trigger : BOOL;
  LastCode : STRING[50];
  ReadStatus : BOOL;
END_STRUCT;
END_TYPE

TYPE Devices : STRUCT
  Tag : STRING[20];
  MeterQRScanner : ARRAY[1..6] OF QRScanner;
END_STRUCT;
END_TYPE

TYPE Bay : STRUCT
  BayID : INT;
  Devices : Devices;
END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    r : DINT;
    flags : DINT;
    MyBay : Bay;
    i : INT;
    trig : BOOL;
    status : BOOL;
  END_VAR
  MyBay.Devices.Tag := 'tag';
  FOR i := 1 TO 6 DO
    MyBay.Devices.MeterQRScanner[i].Trigger := TRUE;
    MyBay.Devices.MeterQRScanner[i].LastCode := 'METER-CODE-001';
    MyBay.Devices.MeterQRScanner[i].ReadStatus := TRUE;
  END_FOR;
  r := LEN(MyBay.Devices.MeterQRScanner[6].LastCode);
  FOR i := 1 TO 6 DO
    trig := MyBay.Devices.MeterQRScanner[i].Trigger;
    status := MyBay.Devices.MeterQRScanner[i].ReadStatus;
    IF trig AND status THEN
      flags := flags + 1;
    END_IF;
  END_FOR;
END_PROGRAM
",
    &[("r", 14), ("flags", 6)],
);

// The array is a variable in its own right. The elements never written read
// as empty: their headers are initialized, so the read does not trap on a
// zero char_width.
e2e_i32!(
    end_to_end_when_top_level_array_of_struct_string_field_written_then_reads_back,
    "
TYPE Item : STRUCT
  n : DINT;
  name : STRING[8];
END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    r : DINT;
    others : DINT;
    arr : ARRAY[1..3] OF Item;
    i : INT;
  END_VAR
  i := 2;
  arr[i].name := 'hello';
  r := LEN(arr[2].name);
  others := LEN(arr[1].name) + LEN(arr[3].name);
END_PROGRAM
",
    &[("r", 5), ("others", 0)],
);

// Multi-dimensional, with two STRING fields in the element: the flat element
// index spans both dimensions, and each field has its own descriptor.
e2e_i32!(
    end_to_end_when_element_string_fields_of_2d_array_written_then_reads_back,
    "
TYPE Item : STRUCT
  code : STRING[6];
  n : DINT;
  tag : STRING[2];
END_STRUCT;
END_TYPE

TYPE Holder : STRUCT
  grid : ARRAY[1..2, 0..2] OF Item;
END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    r1 : DINT;
    r2 : DINT;
    r3 : DINT;
    h : Holder;
    i : INT;
    j : INT;
  END_VAR
  h.grid[1, 2].code := 'ab';
  i := 2;
  j := 0;
  h.grid[i, j].code := 'abcd';
  h.grid[i, j].tag := 'x';
  r1 := LEN(h.grid[1, 2].code);
  r2 := LEN(h.grid[2, 0].code);
  r3 := LEN(h.grid[2, 0].tag);
END_PROGRAM
",
    &[("r1", 2), ("r2", 4), ("r3", 1)],
);

// WSTRING field: wide elements, one structure apart. The store produces the
// value at the element's wide encoding.
e2e_i32!(
    end_to_end_when_element_wstring_field_written_then_reads_back,
    "
TYPE Item : STRUCT
  n : DINT;
  label : WSTRING[10];
END_STRUCT;
END_TYPE

TYPE Holder : STRUCT
  items : ARRAY[1..3] OF Item;
END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    r : DINT;
    same : DINT;
    h : Holder;
    i : INT;
    w : WSTRING[10];
  END_VAR
  i := 3;
  h.items[i].label := \"wide\";
  r := LEN(h.items[3].label);
  w := h.items[3].label;
  IF w = \"wide\" THEN
    same := 1;
  END_IF;
END_PROGRAM
",
    &[("r", 4), ("same", 1)],
);

// The descriptor counts elements, so an index one past the end traps even
// though the byte offset still lies inside the data region.
#[test]
fn end_to_end_when_element_string_field_index_past_end_then_traps() {
    let source = "
TYPE Item : STRUCT
  code : STRING[10];
END_STRUCT;
END_TYPE

TYPE Holder : STRUCT
  items : ARRAY[1..3] OF Item;
  tail : ARRAY[1..8] OF Item;
END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    h : Holder;
    i : INT;
  END_VAR
  i := 4;
  h.items[i].code := 'oops';
END_PROGRAM
";
    let result = parse_and_try_run(source, &CompilerOptions::default());

    let trap = result.expect_err("expected an out-of-bounds trap").trap;
    assert!(
        matches!(
            trap,
            Trap::ArrayIndexOutOfBounds {
                index: 3,
                total_elements: 3,
                ..
            }
        ),
        "got {trap:?}"
    );
}

// An array of STRING inside the element steps by the structure and by the
// string, and a descriptor carries one stride (#1791).
#[test]
fn compile_when_element_string_array_field_indexed_then_not_implemented() {
    let source = "
TYPE Item : STRUCT
  names : ARRAY[1..2] OF STRING[8];
END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    arr : ARRAY[1..3] OF Item;
    result : STRING[8];
  END_VAR
  result := arr[1].names[2];
END_PROGRAM
";
    let result = try_parse_and_compile(source, &CompilerOptions::default());

    assert_eq!(result.expect_err("expected rejection").code, "P9999");
}

// An array of STRING field of the element: each element's copy of each of
// its strings has its header written, so a copy of the field out of an
// element, before anything was written into it, carries working headers into
// the destination. A write past a string's length is truncated to it, which
// the header's maximum length decides.
e2e_i32!(
    end_to_end_when_element_string_array_field_copied_out_before_write_then_destination_strings_usable,
    "
TYPE
  Names : ARRAY[1..3] OF STRING[4];
  RecS : STRUCT n : DINT; names : Names; END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    recs : ARRAY[1..2] OF RecS;
    x : Names;
    y : Names;
    ok : DINT;
    first : DINT;
    last : DINT;
    empty : DINT;
  END_VAR
  x := recs[1].names;
  x[1] := 'abcdef';
  IF x[1] = 'abcd' THEN
    ok := 1;
  END_IF;
  y := recs[2].names;
  y[1] := 'pqrstu';
  y[3] := 'vwxyz0';
  first := LEN(y[1]);
  last := LEN(y[3]);
  empty := LEN(y[2]);
END_PROGRAM
",
    &[("ok", 1), ("first", 4), ("last", 4), ("empty", 0)],
);

// The same for WSTRING, whose headers carry the wide width.
e2e_i32!(
    end_to_end_when_element_wstring_array_field_copied_out_before_write_then_destination_strings_usable,
    "
TYPE
  Names : ARRAY[1..2] OF WSTRING[3];
  RecS : STRUCT names : Names; n : DINT; END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    recs : ARRAY[1..3] OF RecS;
    x : Names;
    ok : DINT;
  END_VAR
  x := recs[3].names;
  x[2] := \"wxyz\";
  IF x[2] = \"wxy\" THEN
    ok := 1;
  END_IF;
END_PROGRAM
",
    &[("ok", 1)],
);

// An array of arrays of STRING field: every string of every inner array has
// its header written, the last of the last inner array included.
e2e_i32!(
    end_to_end_when_element_array_of_string_arrays_field_copied_out_before_write_then_destination_strings_usable,
    "
TYPE
  Names : ARRAY[1..3] OF STRING[4];
  RecS : STRUCT n : DINT; nn : ARRAY[1..2] OF Names; END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    recs : ARRAY[1..2] OF RecS;
    x : ARRAY[1..2] OF Names;
    ok : DINT;
    first : DINT;
  END_VAR
  x := recs[2].nn;
  x[2][3] := 'abcdef';
  IF x[2][3] = 'abcd' THEN
    ok := 1;
  END_IF;
  x[1][1] := 'ghijkl';
  first := LEN(x[1][1]);
END_PROGRAM
",
    &[("ok", 1), ("first", 4)],
);

// A STRING field of a structure field of the element.
e2e_i32!(
    end_to_end_when_element_structure_field_with_string_copied_out_before_write_then_destination_string_usable,
    "
TYPE
  Inner : STRUCT a : DINT; s : STRING[4]; END_STRUCT;
  RecS : STRUCT n : DINT; inner : Inner; END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    recs : ARRAY[1..2] OF RecS;
    x : Inner;
    ok : DINT;
  END_VAR
  x := recs[2].inner;
  x.s := 'abcdef';
  IF x.s = 'abcd' THEN
    ok := 1;
  END_IF;
END_PROGRAM
",
    &[("ok", 1)],
);

// A STRING field of an element of an array of structures field of the
// element: each inner element's copy is one inner element further on, in
// each outer element.
e2e_i32!(
    end_to_end_when_element_array_of_structures_field_with_string_copied_out_before_write_then_destination_strings_usable,
    "
TYPE
  Leaf : STRUCT s : STRING[4]; k : DINT; END_STRUCT;
  RecS : STRUCT n : DINT; leaves : ARRAY[1..2] OF Leaf; END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    recs : ARRAY[1..2] OF RecS;
    x : ARRAY[1..2] OF Leaf;
    first : DINT;
    last : DINT;
  END_VAR
  x := recs[2].leaves;
  x[1].s := 'abcdef';
  x[2].s := 'ghijkl';
  first := LEN(x[1].s);
  last := LEN(x[2].s);
END_PROGRAM
",
    &[("first", 4), ("last", 4)],
);

// The array of structures is a field of a structure variable.
e2e_i32!(
    end_to_end_when_held_array_of_structures_element_string_array_field_copied_out_before_write_then_destination_strings_usable,
    "
TYPE
  Names : ARRAY[1..3] OF STRING[4];
  RecS : STRUCT n : DINT; names : Names; END_STRUCT;
  Holder : STRUCT k : DINT; recs : ARRAY[1..2] OF RecS; END_STRUCT;
END_TYPE

PROGRAM main
  VAR
    h : Holder;
    x : Names;
    ok : DINT;
  END_VAR
  x := h.recs[2].names;
  x[2] := 'abcdef';
  IF x[2] = 'abcd' THEN
    ok := 1;
  END_IF;
END_PROGRAM
",
    &[("ok", 1)],
);
