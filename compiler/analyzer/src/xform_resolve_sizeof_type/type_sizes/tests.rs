use super::*;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Profile};
use ironplc_parser::parse_program;
use rstest::rstest;

fn twincat() -> CompilerOptions {
    CompilerOptions::from_profile(Profile::TwinCat)
}

/// The size of the type `T` that `types` declares, under the twincat
/// profile. `N` is a constant of 9.
fn size_of_t(types: &str) -> Result<i128, UnsizedPart> {
    size_of_t_with(types, &twincat())
}

/// The size of the type `T` that `types` declares, under `options`.
fn size_of_t_with(types: &str, options: &CompilerOptions) -> Result<i128, UnsizedPart> {
    let source = format!("VAR_GLOBAL CONSTANT N : INT := 9; END_VAR {types}");
    let options = CompilerOptions {
        allow_top_level_var_global: true,
        ..*options
    };
    let lib = parse_program(&source, &FileId::default(), &options).unwrap();
    TypeSizes::of(&lib, &options).size_of(&TypeName::from("T"))
}

#[rstest]
#[case::alias_of_elementary("TYPE T : DINT; END_TYPE", 4)]
#[case::alias_of_time("TYPE T : TIME; END_TYPE", 4)]
#[case::alias_of_long_date_and_time("TYPE T : LDT; END_TYPE", 8)]
#[case::string_type("TYPE T : STRING(255); END_TYPE", 256)]
#[case::wide_string_type("TYPE T : WSTRING(10); END_TYPE", 22)]
#[case::string_length_constant("TYPE T : STRING(N); END_TYPE", 10)]
#[case::array_type("TYPE T : ARRAY[1..10] OF INT; END_TYPE", 20)]
#[case::array_bound_constant("TYPE T : ARRAY[0..N] OF BYTE; END_TYPE", 10)]
#[case::array_bound_expression("TYPE T : ARRAY[0..2 * N - 1] OF BYTE; END_TYPE", 18)]
#[case::array_bound_negative("TYPE T : ARRAY[-3..3] OF BYTE; END_TYPE", 7)]
#[case::two_dimensional_array("TYPE T : ARRAY[1..2, 1..3] OF DWORD; END_TYPE", 24)]
#[case::enumeration_without_base("TYPE T : (A, B); END_TYPE", 2)]
#[case::enumeration_with_base("TYPE T : (A, B) DWORD; END_TYPE", 4)]
#[case::subrange("TYPE T : UINT(1..10); END_TYPE", 2)]
#[case::alias_of_structure(
    "TYPE S : STRUCT a : LINT; END_STRUCT; END_TYPE
TYPE T : S; END_TYPE",
    8
)]
#[case::structure_of_strings(
    "TYPE T : STRUCT mask : DWORD; fmt : STRING(255); arg : STRING(255); END_STRUCT; END_TYPE",
    516
)]
#[case::structure_with_aligned_members(
    "TYPE T : STRUCT a : LINT; b : DINT; c : INT; d : BYTE; e : BOOL; END_STRUCT; END_TYPE",
    16
)]
#[case::structure_with_named_string_member(
    "TYPE S : STRING(3); END_TYPE
TYPE T : STRUCT a : DWORD; s : S; END_STRUCT; END_TYPE",
    8
)]
#[case::nested_structure(
    "TYPE P : STRUCT x : REAL; y : REAL; END_STRUCT; END_TYPE
TYPE T : STRUCT a : P; b : P; c : DINT; d : DINT; END_STRUCT; END_TYPE",
    24
)]
#[case::structure_with_array_member(
    "TYPE T : STRUCT a : ARRAY[1..3] OF INT; b : INT; END_STRUCT; END_TYPE",
    8
)]
#[case::members_with_initial_values(
    "TYPE T : STRUCT a : DINT := 5; e : (X, Y); f : INT := 1; s : STRING[3] := 'ab'; END_STRUCT; END_TYPE",
    12
)]
#[case::structure_member_with_initial_value(
    "TYPE P : STRUCT x : DINT; END_STRUCT; END_TYPE
TYPE T : STRUCT p : P := (x := 1); END_STRUCT; END_TYPE",
    4
)]
#[case::structure_initialization_type(
    "TYPE P : STRUCT x : DINT; END_STRUCT; END_TYPE
TYPE T : P := (x := 1); END_TYPE",
    4
)]
#[case::array_of_strings("TYPE T : ARRAY[1..2] OF STRING[3]; END_TYPE", 8)]
#[case::member_of_named_array_type(
    "TYPE A : ARRAY[1..2] OF INT; END_TYPE
TYPE T : STRUCT a : A; END_STRUCT; END_TYPE",
    4
)]
fn size_of_when_no_padding_then_twincat_size(#[case] types: &str, #[case] expected: i128) {
    assert_eq!(size_of_t(types), Ok(expected));
}

#[rstest]
#[case::bit_member("TYPE T : STRUCT a : BIT; b : BIT; END_STRUCT; END_TYPE")]
#[case::union("TYPE T : UNION a : DINT; b : REAL; END_UNION; END_TYPE")]
#[case::function_block_member(
    "FUNCTION_BLOCK FB END_FUNCTION_BLOCK
TYPE T : STRUCT f : FB; END_STRUCT; END_TYPE"
)]
#[case::pointer_type("TYPE T : POINTER TO INT; END_TYPE")]
#[case::unknown_bound_constant("TYPE T : ARRAY[0..M] OF BYTE; END_TYPE")]
#[case::unknown_length_constant("TYPE T : STRING(M); END_TYPE")]
#[case::reversed_array_bounds("TYPE T : ARRAY[3..1] OF INT; END_TYPE")]
#[case::string_too_large("TYPE T : STRING(340282366920938463463374607431768211455); END_TYPE")]
#[case::array_too_large(
    "TYPE T : ARRAY[0..170141183460469231731687303715884105726, 1..9] OF LINT; END_TYPE"
)]
#[case::types_that_name_each_other("TYPE T : U; END_TYPE TYPE U : T; END_TYPE")]
fn size_of_when_twincat_size_not_computed_then_unsupported(#[case] types: &str) {
    assert!(size_of_t(types).is_err());
}

/// The twincat profile selects 80 characters, and the option replaces it.
#[rstest]
#[case::alias("TYPE T : STRING; END_TYPE", 81, 11)]
#[case::wide_alias("TYPE T : WSTRING; END_TYPE", 162, 22)]
#[case::member("TYPE T : STRUCT s : STRING; END_STRUCT; END_TYPE", 81, 11)]
#[case::array_element("TYPE T : ARRAY[1..2] OF STRING; END_TYPE", 162, 22)]
fn size_of_when_string_without_length_then_policy_selects_length(
    #[case] types: &str,
    #[case] with_80: i128,
    #[case] with_10: i128,
) {
    let of_10 = CompilerOptions {
        policy_default_string_length: 10,
        ..twincat()
    };

    assert_eq!(size_of_t(types), Ok(with_80));
    assert_eq!(size_of_t_with(types, &of_10), Ok(with_10));
}

/// The size of a structure `T` of `members`, with `pack_mode` above it if
/// there is one.
fn size_of_structure(pack_mode: Option<&str>, members: &str) -> Result<i128, UnsizedPart> {
    let attribute = pack_mode
        .map(|value| format!("{{attribute 'pack_mode' := '{value}'}}"))
        .unwrap_or_default();
    size_of_t(&format!(
        "{attribute} TYPE T : STRUCT {members} END_STRUCT; END_TYPE"
    ))
}

/// The samples of Beckhoff's page on alignment, with the sizes it gives.
#[rstest]
#[case::largest_first(None, "f : LREAL; n1 : DINT; n2 : SINT;", 16)]
#[case::largest_last(None, "n2 : SINT; n1 : DINT; f : LREAL;", 16)]
#[case::largest_between(None, "n2 : SINT; f : LREAL; n1 : DINT;", 24)]
#[case::largest_first_packed(Some("1"), "f : LREAL; n1 : DINT; n2 : SINT;", 13)]
#[case::largest_last_packed(Some("1"), "n2 : SINT; n1 : DINT; f : LREAL;", 13)]
#[case::largest_between_packed(Some("1"), "n2 : SINT; f : LREAL; n1 : DINT;", 13)]
#[case::wider_than_packing(Some("4"), "d : DWORD; l : LWORD;", 12)]
#[case::as_wide_as_packing(Some("8"), "d : DWORD; l : LWORD;", 16)]
fn size_of_when_sample_of_alignment_page_then_documented_size(
    #[case] pack_mode: Option<&str>,
    #[case] members: &str,
    #[case] expected: i128,
) {
    assert_eq!(size_of_structure(pack_mode, members), Ok(expected));
}

/// The three samples of the vendors' pages on `pack_mode`, whose tables give
/// each member's offset. The size is where the last member ends, padded to
/// the structure's alignment.
#[rstest]
#[case::sample_1("a : BOOL; b : INT; c : INT; d : BOOL; e : BOOL;", [7, 7, 8, 8, 8])]
#[case::sample_2(
    "a : BOOL; b : BYTE; c : WORD; d : BYTE; e : DWORD; f : BYTE; g : BYTE; h : DWORD;",
    [15, 15, 16, 20, 20]
)]
#[case::sample_3(
    "a : BYTE; b : LWORD; c : BYTE; d : BYTE; e : DWORD; f : BYTE; g : BYTE; h : WORD;",
    [19, 19, 20, 24, 32]
)]
fn size_of_when_sample_of_pack_mode_page_then_size_for_each_mode(
    #[case] members: &str,
    #[case] expected: [i128; 5],
) {
    let sizes = ["0", "1", "2", "4", "8"].map(|mode| size_of_structure(Some(mode), members));

    assert_eq!(sizes, expected.map(Ok));
    assert_eq!(size_of_structure(None, members), Ok(expected[4]));
}

const PACKED: &str = "{attribute 'pack_mode' := '1'}
TYPE P : STRUCT a : BYTE; b : DINT; END_STRUCT; END_TYPE
";
const PADDED: &str = "TYPE P : STRUCT a : BYTE; b : DINT; END_STRUCT; END_TYPE
";

#[rstest]
#[case::string_at_byte_address(
    "",
    "TYPE T : STRUCT a : BYTE; s : STRING[3]; b : DINT; END_STRUCT; END_TYPE",
    12
)]
#[case::array_aligned_as_its_element(
    "",
    "TYPE T : STRUCT a : BYTE; b : ARRAY[1..2] OF INT; END_STRUCT; END_TYPE",
    6
)]
#[case::nested_aligned_as_its_largest_member(
    PADDED,
    "TYPE T : STRUCT a : BYTE; p : P; b : BYTE; END_STRUCT; END_TYPE",
    16
)]
#[case::nested_keeps_its_padding_when_outer_is_packed(
    PADDED,
    "{attribute 'pack_mode' := '1'} TYPE T : STRUCT a : BYTE; p : P; END_STRUCT; END_TYPE",
    9
)]
#[case::array_of_padded(PADDED, "TYPE T : ARRAY[1..3] OF P; END_TYPE", 24)]
#[case::array_of_packed(PACKED, "TYPE T : ARRAY[1..3] OF P; END_TYPE", 15)]
#[case::packed_in_packed(
    PACKED,
    "{attribute 'pack_mode' := '1'} TYPE T : STRUCT a : BYTE; p : P; END_STRUCT; END_TYPE",
    6
)]
#[case::packed_at_aligned_offset(
    PACKED,
    "TYPE T : STRUCT a : DINT; p : P; b : BYTE; END_STRUCT; END_TYPE",
    12
)]
#[case::wide_string_at_even_offset(
    "",
    "TYPE T : STRUCT a : BYTE; b : INT; w : WSTRING[1]; END_STRUCT; END_TYPE",
    8
)]
#[case::wide_string_in_packed(
    "",
    "{attribute 'pack_mode' := '1'} TYPE T : STRUCT a : BYTE; w : WSTRING[1]; END_STRUCT; END_TYPE",
    5
)]
fn size_of_when_structure_holds_other_types_then_twincat_size(
    #[case] nested: &str,
    #[case] types: &str,
    #[case] expected: i128,
) {
    assert_eq!(size_of_t(&format!("{nested}{types}")), Ok(expected));
}

/// The reason names the part of the type that has no size, not only the type
/// asked for.
#[rstest]
#[case::wide_string_at_odd_offset(
    "",
    "TYPE T : STRUCT a : BYTE; w : WSTRING[1]; END_STRUCT; END_TYPE",
    "the structure 'T', where IronPLC does not know the padding before 'w'"
)]
#[case::wide_string_before_odd_end(
    "",
    "TYPE T : STRUCT w : WSTRING[1]; a : BYTE; END_STRUCT; END_TYPE",
    "the structure 'T', where IronPLC does not know the padding at the end"
)]
#[case::packed_in_padded(
    PACKED,
    "TYPE T : STRUCT a : BYTE; p : P; END_STRUCT; END_TYPE",
    "the structure 'T', where IronPLC does not know the padding before 'p'"
)]
#[case::unknown_pack_mode(
    "{attribute 'pack_mode' := '3'}
TYPE P : STRUCT a : BYTE; END_STRUCT; END_TYPE
",
    "TYPE T : ARRAY[1..2] OF P; END_TYPE",
    "the structure 'P', whose pack_mode '3' IronPLC does not know"
)]
#[case::pack_mode_without_value(
    "{attribute 'pack_mode'}
TYPE P : STRUCT a : BYTE; END_STRUCT; END_TYPE
",
    "TYPE T : P; END_TYPE",
    "the structure 'P', whose pack_mode '' IronPLC does not know"
)]
fn size_of_when_layout_not_documented_then_reason(
    #[case] nested: &str,
    #[case] types: &str,
    #[case] expected: &str,
) {
    assert_eq!(
        size_of_t(&format!("{nested}{types}")),
        Err(expected.to_string())
    );
}

#[rstest]
#[case::declared("T", true)]
#[case::other_case("t", true)]
#[case::undeclared("U", false)]
#[case::constant("N", false)]
fn declares_when_name_then_whether_type_declares_it(#[case] name: &str, #[case] expected: bool) {
    let source = "VAR_GLOBAL CONSTANT N : INT := 9; END_VAR TYPE T : INT; END_TYPE";
    let options = CompilerOptions {
        allow_top_level_var_global: true,
        ..twincat()
    };
    let lib = parse_program(source, &FileId::default(), &options).unwrap();

    let sizes = TypeSizes::of(&lib, &options);

    assert_eq!(sizes.declares(&Id::from(name)), expected);
}
