//! End-to-end tests of a constant expression as the length of a string
//! (`--allow-string-length-expression`): the string holds as many characters
//! as the expression's value.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::assert_run_with;

#[rstest]
#[case::flag(CompilerOptions {
    allow_string_length_expression: true,
    allow_paren_string_length: true,
    allow_top_level_var_global: true,
    ..CompilerOptions::default()
})]
#[case::rusty(CompilerOptions::from_dialect(Dialect::Rusty))]
fn end_to_end_when_string_length_is_expression_then_holds_its_value(
    #[case] options: CompilerOptions,
) {
    let source = "
VAR_GLOBAL CONSTANT
    N : INT := 3;
END_VAR
TYPE
    Name : STRING[N + 1];
END_TYPE
PROGRAM main
VAR CONSTANT
    M : INT := 5;
END_VAR
VAR
    a : STRING[N * 2];
    b : STRING(M - N);
    c : STRING[2 * 4];
    d : Name;
    e : ARRAY[1..2] OF STRING[-(N - 10)];
    element : STRING;
    la, lb, lc, ld, le : INT;
END_VAR
    a := 'abcdefghijkl';
    b := 'abcdefghijkl';
    c := 'abcdefghijkl';
    d := 'abcdefghijkl';
    e[2] := 'abcdefghijkl';
    element := e[2];
    la := LEN(a);
    lb := LEN(b);
    lc := LEN(c);
    ld := LEN(d);
    le := LEN(element);
END_PROGRAM";
    assert_run_with::<i32>(
        source,
        &options,
        &[("la", 6), ("lb", 2), ("lc", 8), ("ld", 4), ("le", 7)],
    );
}
