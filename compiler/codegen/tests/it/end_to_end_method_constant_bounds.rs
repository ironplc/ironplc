//! End-to-end tests of an array in a method whose bound names the
//! method's own `VAR CONSTANT`, enabled by `--allow-constant-type-params`
//! (with `--allow-fb-inheritance` for the method) and by the dialects that
//! include both.

use ironplc_parser::options::{CompilerOptions, Dialect};
use rstest::rstest;

use crate::common::Snapshot;

fn flagged() -> CompilerOptions {
    CompilerOptions {
        allow_fb_inheritance: true,
        allow_constant_type_params: true,
        ..CompilerOptions::default()
    }
}

#[rstest]
#[case::flag(flagged())]
#[case::twincat(CompilerOptions::from_dialect(Dialect::TwinCat))]
fn end_to_end_when_method_array_bound_is_own_constant_then_every_element_holds_a_value(
    #[case] options: CompilerOptions,
) {
    // The TcUnit-Verifier shape: the constant block follows the array.
    let source = "
FUNCTION_BLOCK FB_Buffer
METHOD Sum : DINT
VAR
    buf : ARRAY[0..SIZE - 1] OF DINT;
    i : UINT;
END_VAR
VAR CONSTANT
    SIZE : UINT := 4;
END_VAR
    FOR i := 0 TO SIZE - 1 DO
        buf[i] := UINT_TO_DINT(i) + 1;
    END_FOR;
    Sum := 0;
    FOR i := 0 TO SIZE - 1 DO
        Sum := Sum + buf[i];
    END_FOR;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM main
VAR
    b : FB_Buffer;
    total : DINT;
END_VAR
    total := b.Sum();
END_PROGRAM
";
    let snapshot = Snapshot::run(source, &options);

    assert_eq!(10, snapshot.read_as::<i32>("total"));
}
