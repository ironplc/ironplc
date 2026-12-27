//! End-to-end tests of the default string length policy: the most
//! characters a `STRING` or `WSTRING` declared without a length holds, as the
//! profile selects it (`specs/design/behavior-policies.md`, the fourth
//! application).

use ironplc_parser::options::{CompilerOptions, Profile};
use rstest::rstest;

use crate::common::Snapshot;

/// Stores a 300-character value in an unsized `STRING` and `WSTRING`, and
/// takes the size of each.
fn source() -> String {
    format!(
        "
PROGRAM main
  VAR
    s : STRING;
    w : WSTRING;
    s_size : DINT;
    w_size : DINT;
  END_VAR
  s := '{narrow}';
  w := \"{wide}\";
  s_size := SIZEOF(s);
  w_size := SIZEOF(w);
END_PROGRAM
",
        narrow = "a".repeat(300),
        wide = "b".repeat(300),
    )
}

/// `profile`'s options, with `SIZEOF`, which the IEC profiles lack.
fn options(profile: Profile) -> CompilerOptions {
    CompilerOptions {
        allow_sizeof: true,
        ..CompilerOptions::from_profile(profile)
    }
}

#[rstest]
#[case::ed2(Profile::Iec61131_3Ed2, 254)]
#[case::ed3(Profile::Iec61131_3Ed3, 254)]
#[case::rusty(Profile::Rusty, 80)]
#[case::codesys(Profile::Codesys, 80)]
#[case::twincat(Profile::TwinCat, 80)]
#[case::oip(Profile::Oip, 80)]
fn end_to_end_when_profile_then_unsized_string_holds_its_default_length(
    #[case] profile: Profile,
    #[case] length: usize,
) {
    let snapshot = Snapshot::run(&source(), &options(profile));

    assert_eq!(snapshot.read("s"), "a".repeat(length));
    assert_eq!(snapshot.read("w"), "b".repeat(length));
}

#[rstest]
#[case::ed2(Profile::Iec61131_3Ed2, 255, 510)]
#[case::twincat(Profile::TwinCat, 81, 162)]
fn end_to_end_when_profile_then_sizeof_unsized_string_agrees_with_its_length(
    #[case] profile: Profile,
    #[case] narrow_size: i32,
    #[case] wide_size: i32,
) {
    let snapshot = Snapshot::run(&source(), &options(profile));

    assert_eq!(snapshot.read_as::<i32>("s_size"), narrow_size);
    assert_eq!(snapshot.read_as::<i32>("w_size"), wide_size);
}

#[test]
fn end_to_end_when_default_string_length_selected_then_replaces_profile_length() {
    let options = CompilerOptions {
        policy_default_string_length: 100,
        ..options(Profile::TwinCat)
    };
    let snapshot = Snapshot::run(&source(), &options);

    assert_eq!(snapshot.read("s"), "a".repeat(100));
    assert_eq!(snapshot.read("w"), "b".repeat(100));
    assert_eq!(snapshot.read_as::<i32>("s_size"), 101);
}

#[test]
fn end_to_end_when_twincat_then_unsized_string_initial_value_cut_to_80() {
    let source = format!(
        "
PROGRAM main
  VAR
    s : STRING := '{value}';
  END_VAR
END_PROGRAM
",
        value = "c".repeat(100),
    );
    let snapshot = Snapshot::run(&source, &options(Profile::TwinCat));

    assert_eq!(snapshot.read("s"), "c".repeat(80));
}
