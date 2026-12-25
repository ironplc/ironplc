//! Duration literals written with the `us` and `ns` units.

use super::common::*;

/// A `us`/`ns` part renders as the fraction of a millisecond, which every
/// dialect parses (REQ-TTF-plc2plc-001), so the rendering does not need the
/// flag its source did.
#[rstest::rstest]
#[case::time("t : TIME := T#1ms500us;", "TIME#1.5ms")]
#[case::ltime(
    "t : LTIME := LTIME#1000D15H23M12S34MS2US44NS;",
    "LTIME#86455392034.002044ms"
)]
#[case::largest_twincat_ltime(
    "t : LTIME := LTIME#213503D23H34M33S709MS551US615NS;",
    "LTIME#18446744073709.551615ms"
)]
fn write_to_string_when_sub_millisecond_units_then_renders_fraction_of_millisecond(
    #[case] declaration: &str,
    #[case] expected: &str,
) {
    let source = format!("PROGRAM main\nVAR\n  {declaration}\nEND_VAR\nEND_PROGRAM");
    let rendered = assert_round_trips(&source, &edition3());
    assert!(rendered.contains(expected), "{rendered}");
}
