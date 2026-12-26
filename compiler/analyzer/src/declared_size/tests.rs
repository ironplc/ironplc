use super::*;
use crate::symbol_environment::ScopePath;
use ironplc_dsl::core::FileId;
use ironplc_parser::options::{CompilerOptions, Profile};
use ironplc_parser::parse_program;
use rstest::rstest;

/// The constant `N` is 9, and no other is known.
struct NIsNine;

impl ConstantValues for NIsNine {
    fn value(&self, constant: &ConstantRef) -> Option<u128> {
        (constant.name == Id::from("N")).then_some(9)
    }
}

/// The size of the type `T` that `types` declares, under the twincat
/// profile.
fn size_of_t(types: &str) -> Result<u128, SizeError> {
    size_of_t_with(types, &CompilerOptions::from_profile(Profile::TwinCat))
}

/// The size of the type `T` that `types` declares, under `options`.
fn size_of_t_with(types: &str, options: &CompilerOptions) -> Result<u128, SizeError> {
    let lib = parse_program(types, &FileId::default(), options).unwrap();
    DeclaredSizes::of(&lib, options).size_of(
        SizeofOperand::Name(&Id::from("T")),
        &ScopeKind::Global,
        &NIsNine,
    )
}

fn is_unsupported(result: Result<u128, SizeError>) -> bool {
    matches!(result, Err(SizeError::Unsupported(_)))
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
fn size_of_when_layout_needs_no_padding_then_twincat_size(
    #[case] types: &str,
    #[case] expected: u128,
) {
    assert_eq!(size_of_t(types), Ok(expected));
}

#[rstest]
#[case::padding_at_end("TYPE T : STRUCT a : DINT; b : BYTE; END_STRUCT; END_TYPE")]
#[case::padding_before_member("TYPE T : STRUCT a : BYTE; b : DINT; END_STRUCT; END_TYPE")]
#[case::padding_inside_nested_alignment(
    "TYPE P : STRUCT x : LINT; END_STRUCT; END_TYPE
TYPE T : STRUCT a : DINT; p : P; END_STRUCT; END_TYPE"
)]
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
fn size_of_when_twincat_size_not_computed_then_unsupported(#[case] types: &str) {
    assert!(is_unsupported(size_of_t(types)));
}

/// The twincat profile selects 80 characters, and the option replaces it.
#[rstest]
#[case::alias("TYPE T : STRING; END_TYPE", 81, 11)]
#[case::wide_alias("TYPE T : WSTRING; END_TYPE", 162, 22)]
#[case::member("TYPE T : STRUCT s : STRING; END_STRUCT; END_TYPE", 81, 11)]
#[case::array_element("TYPE T : ARRAY[1..2] OF STRING; END_TYPE", 162, 22)]
fn size_of_when_string_without_length_then_policy_selects_length(
    #[case] types: &str,
    #[case] with_80: u128,
    #[case] with_10: u128,
) {
    let of_10 = CompilerOptions {
        policy_default_string_length: 10,
        ..CompilerOptions::from_profile(Profile::TwinCat)
    };

    assert_eq!(size_of_t(types), Ok(with_80));
    assert_eq!(size_of_t_with(types, &of_10), Ok(with_10));
}

#[test]
fn size_of_when_name_is_not_a_declared_type_then_not_a_type() {
    assert_eq!(
        size_of_t("TYPE Other : DINT; END_TYPE"),
        Err(SizeError::NotAType)
    );
}

/// The size of `Rec`, named in the scope `scope` of a program where some
/// scopes declare a variable of the same name.
#[rstest]
#[case::own_variable(&["own"], Err(SizeError::NotAType))]
#[case::variable_of_enclosing_block(&["own", "m"], Err(SizeError::NotAType))]
#[case::inherited_variable(&["derived"], Err(SizeError::NotAType))]
#[case::method_variable(&["other", "m"], Err(SizeError::NotAType))]
#[case::variable_of_method_not_in_block(&["other"], Ok(4))]
#[case::no_such_variable(&["unrelated"], Ok(4))]
fn size_of_when_variable_has_name_of_type_then_type_only_where_variable_not_in_scope(
    #[case] scope: &[&str],
    #[case] expected: Result<u128, SizeError>,
) {
    let source = "
TYPE Rec : STRUCT a : DWORD; END_STRUCT; END_TYPE
FUNCTION_BLOCK own
VAR rec : LINT; END_VAR
METHOD m END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK derived EXTENDS own END_FUNCTION_BLOCK
FUNCTION_BLOCK other
METHOD m
VAR Rec : LINT; END_VAR
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK unrelated
VAR x : LINT; END_VAR
END_FUNCTION_BLOCK";
    let options = CompilerOptions::from_profile(Profile::TwinCat);
    let lib = parse_program(source, &FileId::default(), &options).unwrap();
    let scope = ScopeKind::Named(ScopePath::new(scope.iter().map(|s| Id::from(s)).collect()));

    let size = DeclaredSizes::of(&lib, &options).size_of(
        SizeofOperand::Name(&Id::from("Rec")),
        &scope,
        &NIsNine,
    );

    assert_eq!(size, expected);
}

#[test]
fn size_of_when_types_name_each_other_then_unsupported() {
    assert!(is_unsupported(size_of_t(
        "TYPE T : U; END_TYPE
TYPE U : T; END_TYPE"
    )));
}

/// `name(operands)`, a call with positional operands.
fn call(qualifier: Option<&str>, name: &str, operands: Vec<ExprKind>) -> ExprKind {
    ExprKind::Function(Function {
        qualifier: qualifier.map(Id::from),
        name: Id::from(name),
        param_assignment: operands
            .into_iter()
            .map(|kind| {
                ParamAssignmentKind::PositionalInput(PositionalInput {
                    expr: Expr::new(kind),
                })
            })
            .collect(),
    })
}

#[rstest]
#[case::bare_name(call(None, "SIZEOF", vec![ExprKind::late_bound("ST_Rec")]), Some("ST_Rec"))]
#[case::lower_case_function(call(None, "sizeof", vec![ExprKind::named_variable("ST_Rec")]), Some("ST_Rec"))]
#[case::name_in_list(call(None, "SIZEOF", vec![ExprKind::Variable(Variable::structured("GVL", "ST_Rec"))]), None)]
#[case::library_prefix(call(Some("Lib"), "SIZEOF", vec![ExprKind::late_bound("ST_Rec")]), None)]
#[case::two_operands(call(None, "SIZEOF", vec![ExprKind::late_bound("A"), ExprKind::late_bound("B")]), None)]
#[case::other_function(call(None, "ABS", vec![ExprKind::late_bound("ST_Rec")]), None)]
#[case::not_a_call(ExprKind::late_bound("ST_Rec"), None)]
fn sizeof_operand_when_expression_then_name_of_bare_operand(
    #[case] kind: ExprKind,
    #[case] expected: Option<&str>,
) {
    let expected = expected.map(Id::from);

    assert_eq!(
        sizeof_operand(&kind),
        expected.as_ref().map(SizeofOperand::Name)
    );
}

#[test]
fn sizeof_operand_when_elementary_type_then_type() {
    let lreal = TypeName::from("LREAL");
    let kind = call(None, "SIZEOF", vec![ExprKind::TypeName(lreal.clone())]);

    assert_eq!(sizeof_operand(&kind), Some(SizeofOperand::Type(&lreal)));
}
