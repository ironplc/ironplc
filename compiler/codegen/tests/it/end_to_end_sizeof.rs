//! End-to-end integration tests for the SIZEOF operator.

use ironplc_parser::options::CompilerOptions;

fn sizeof_options() -> CompilerOptions {
    CompilerOptions {
        allow_sizeof: true,
        ..CompilerOptions::default()
    }
}

e2e_i32_with!(
    end_to_end_when_sizeof_int_then_returns_2,
    sizeof_options(),
    "
PROGRAM main
  VAR
    x : INT;
    s : DINT;
  END_VAR
  s := SIZEOF(x);
END_PROGRAM
",
    &[("s", 2)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_dint_then_returns_4,
    sizeof_options(),
    "
PROGRAM main
  VAR
    x : DINT;
    s : DINT;
  END_VAR
  s := SIZEOF(x);
END_PROGRAM
",
    &[("s", 4)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_dword_then_returns_4,
    sizeof_options(),
    "
PROGRAM main
  VAR
    y : DWORD;
    s : DINT;
  END_VAR
  s := SIZEOF(y);
END_PROGRAM
",
    &[("s", 4)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_bool_then_returns_1,
    sizeof_options(),
    "
PROGRAM main
  VAR
    b : BOOL;
    s : DINT;
  END_VAR
  s := SIZEOF(b);
END_PROGRAM
",
    &[("s", 1)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_real_then_returns_4,
    sizeof_options(),
    "
PROGRAM main
  VAR
    r : REAL;
    s : DINT;
  END_VAR
  s := SIZEOF(r);
END_PROGRAM
",
    &[("s", 4)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_lreal_then_returns_8,
    sizeof_options(),
    "
PROGRAM main
  VAR
    r : LREAL;
    s : DINT;
  END_VAR
  s := SIZEOF(r);
END_PROGRAM
",
    &[("s", 8)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_of_int_then_returns_8,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[0..3] OF INT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 8)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_of_sint_then_returns_element_count,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[1..10] OF SINT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 10)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_of_dint_then_returns_4_per_element,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[0..4] OF DINT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 20)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_of_lint_then_returns_8_per_element,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[1..3] OF LINT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 24)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_of_real_then_returns_4_per_element,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[0..2] OF REAL;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 12)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_of_lreal_then_returns_8_per_element,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[0..1] OF LREAL;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 16)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_of_byte_then_returns_element_count,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[0..7] OF BYTE;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 8)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_of_word_then_returns_2_per_element,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[0..3] OF WORD;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 8)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_of_bool_then_returns_1_per_element,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[1..8] OF BOOL;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 8)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_with_negative_lower_bound_then_counts_every_element,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[-5..5] OF INT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 22)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_with_nonzero_lower_bound_then_counts_every_element,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[10..19] OF INT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 20)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_of_one_element_then_returns_element_size,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[5..5] OF DINT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 4)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_two_dimensional_array_then_returns_product_of_dimensions,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[1..3, 1..4] OF INT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 24)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_three_dimensional_array_then_returns_product_of_dimensions,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[0..1, 0..2, 0..3] OF DINT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 96)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_multi_dimensional_array_with_negative_bounds_then_counts_every_element,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[-1..1, 2..3] OF LINT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr);
END_PROGRAM
",
    &[("s", 48)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_array_element_then_returns_element_size,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[0..3] OF DINT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr[2]);
END_PROGRAM
",
    &[("s", 4)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_multi_dimensional_array_element_then_returns_element_size,
    sizeof_options(),
    "
PROGRAM main
  VAR
    arr : ARRAY[1..3, 1..4] OF LINT;
    s : DINT;
  END_VAR
  s := SIZEOF(arr[2, 3]);
END_PROGRAM
",
    &[("s", 8)],
);

e2e_i32_with!(
    end_to_end_when_sizeof_named_multi_dimensional_array_then_returns_product_of_dimensions,
    sizeof_options(),
    "
TYPE
  MATRIX : ARRAY[1..2, 1..5] OF REAL;
END_TYPE

PROGRAM main
  VAR
    m : MATRIX;
    s : DINT;
  END_VAR
  s := SIZEOF(m);
END_PROGRAM
",
    &[("s", 40)],
);

/// REQ-LOW-lowering-103: `SIZEOF` of a string is its capacity and
/// terminator, and of an enumeration its underlying type's size, as CODESYS,
/// TwinCAT and RuSTy give them.
#[test]
fn run_when_sizeof_string_or_enumeration_lowered_then_language_size() {
    let options = CompilerOptions {
        allow_enum_base_type: true,
        ..sizeof_options()
    };
    let source = "
TYPE
  COLOR : (RED, GREEN);
  SMALL : (A, B) BYTE;
END_TYPE

PROGRAM main
  VAR
    s : STRING[10];
    w : WSTRING[10];
    names : ARRAY[1..3] OF STRING[4];
    c : COLOR;
    b : SMALL;
    r_string : DINT;
    r_wstring : DINT;
    r_names : DINT;
    r_color : DINT;
    r_small : DINT;
  END_VAR
  r_string := SIZEOF(s);
  r_wstring := SIZEOF(w);
  r_names := SIZEOF(names);
  r_color := SIZEOF(c);
  r_small := SIZEOF(b);
END_PROGRAM
";
    let (library, context) = crate::common::parse(source, &options);
    let container = crate::common::compile_analyzed(&library, &context, &options)
        .expect("every statement lowers");
    let snapshot = crate::common::Snapshot::run_compiled(container);
    assert_eq!(snapshot.read_as::<i32>("r_string"), 11);
    assert_eq!(snapshot.read_as::<i32>("r_wstring"), 22);
    assert_eq!(snapshot.read_as::<i32>("r_names"), 15);
    assert_eq!(snapshot.read_as::<i32>("r_color"), 2);
    assert_eq!(snapshot.read_as::<i32>("r_small"), 1);
}

// An array, a structure and a named array type, with only `--allow-sizeof`.
// The structure has 2 bytes of padding before `b`.
e2e_i32_with!(
    end_to_end_when_sizeof_array_and_structure_then_returns_each_size,
    sizeof_options(),
    "
TYPE
  Pair : STRUCT
    a : INT;
    b : DINT;
  END_STRUCT;
  Row : ARRAY[1..4] OF DINT;
END_TYPE

PROGRAM main
  VAR
    arr : ARRAY[1..10] OF INT;
    p : Pair;
    r : Row;
    of_array : DINT;
    of_structure : DINT;
    of_named_array : DINT;
  END_VAR
  of_array := SIZEOF(arr);
  of_structure := SIZEOF(p);
  of_named_array := SIZEOF(r);
END_PROGRAM
",
    &[
        ("of_array", 20),
        ("of_structure", 8),
        ("of_named_array", 16)
    ],
);
