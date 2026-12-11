//! Unary plus, `+x` (`--allow-unary-plus`), round-trip. The renderer writes
//! a space after the `+`, which keeps `+ 0.5` a unary plus on re-parse
//! rather than turning it into the signed literal `+0.5`.

use super::common::*;

#[test]
fn write_to_string_when_unary_plus_then_round_trips() {
    let source = "
FUNCTION F_C : LREAL
VAR_INPUT
    x : LREAL;
END_VAR
    F_C := (+x) + ( +    0.5 * x) + +0.25;
END_FUNCTION
";
    let options = CompilerOptions {
        allow_unary_plus: true,
        ..CompilerOptions::default()
    };
    assert_round_trips(source, &options);
}
