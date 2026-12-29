//! Behavioral conformance tests for compiler feature flags.
//!
//! ## Why this exists
//!
//! The `list_options` tool exposes one entry per dialect-extension flag in
//! [`CompilerOptions::FEATURE_DESCRIPTORS`]. It is tempting to test that surface
//! by *counting* flags (`assert_eq!(flags.len(), 16)`) or by asserting a flag's
//! boolean is set. Both couple the test suite to every feature commit — the
//! count must be bumped, or a state assertion added — and neither proves the
//! flag actually *does* anything: a flag can be wired into `CompilerOptions` and
//! `list_options` yet connected to no parser/analyzer rule (a dead flag), and a
//! count/state test passes anyway.
//!
//! ## What this tests instead
//!
//! For each flag we keep a [`FlagFixture`]: a single source snippet that is
//! rejected with the flag off and accepted with the flag on. Same input, one
//! variable changed (the flag), so the accept/reject flip is attributable to
//! that flag and nothing else — the strongest form of "this example is
//! supported, this other code is not".
//!
//! Every feature flag must have a fixture — there is no escape hatch for
//! "declared but not yet enforced". A flag that is surfaced by `list_options`
//! but gates no behavior is a dead flag, and the suite fails until it either
//! gains a fixture (enforcement lands) or is removed.
//!
//! Two meta-tests keep the table honest and decoupled:
//! - [`every_feature_flag_has_a_fixture`] fails when a new flag is added without
//!   a fixture (the reminder lives in the suite, not a reviewer's head),
//!   mirroring `spec_conformance::all_spec_requirements_have_tests`.
//! - [`fixture_keys_name_real_flags`] fails when a fixture entry names a flag or
//!   prerequisite that does not exist (typo or removed flag).
//!
//! Adding a flag therefore means adding *your own* fixture row (cohesion), not
//! editing a shared count or a neighbor's assertions (coupling).

use ironplc_parser::options::CompilerOptions;

use crate::tools;
use crate::tools::common::SourceInput;
use crate::tools::test_support::source;

/// A source snippet that isolates a single feature flag's effect.
struct FlagFixture {
    /// The `option_key` (== `CompilerOptions` field name) this fixture exercises.
    key: &'static str,
    /// Flags that must also be on merely to *reach* the behavior under test —
    /// e.g. `allow_ref_to` before `allow_ref_arithmetic`, whose snippet cannot
    /// parse without `REF_TO` recognized. Held constant across the off/on runs
    /// so that toggling `key` is the only difference.
    prereqs: &'static [&'static str],
    /// Source rejected with `key` off (prereqs on) and accepted with `key` on.
    source: &'static str,
    /// Further sources, each in the project it names, checked alongside
    /// `source`: for a flag whose syntax only a project makes valid, such as a
    /// library prefix naming the project that declares a type.
    project_files: &'static [ProjectFile],
}

/// A source that belongs to a project, checked alongside a fixture's source.
struct ProjectFile {
    project: &'static str,
    name: &'static str,
    content: &'static str,
}

/// One fixture per dialect-extension flag. Order mirrors
/// `FEATURE_DESCRIPTORS` for readability; the suite does not depend on ordering.
/// Snippets are adapted from the compiler's own positive/negative tests (parser
/// and analyzer) so they exercise the real enforcement path.
const FLAG_FIXTURES: &[FlagFixture] = &[
    // `//` line comment is a syntax error under strict IEC; the flag permits it.
    FlagFixture {
        key: "allow_c_style_comments",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nx : INT; // a comment\nEND_VAR\nx := 1;\nEND_PROGRAM",
        project_files: &[],
    },
    // The missing `;` after END_IF is inserted only when the flag is on.
    FlagFixture {
        key: "allow_missing_semicolon",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nx : BOOL;\nEND_VAR\nIF x THEN\nx := FALSE;\nEND_IF\nEND_PROGRAM",
        project_files: &[],
    },
    // An empty VAR block is rejected unless the flag is on.
    FlagFixture {
        key: "allow_empty_var_blocks",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // A VAR_GLOBAL block at the top level (outside CONFIGURATION) is rejected
    // with P4028 unless the flag is on.
    FlagFixture {
        key: "allow_top_level_var_global",
        prereqs: &[],
        source: "VAR_GLOBAL CONSTANT\nX : INT := 250;\nEND_VAR\nPROGRAM p\nEND_PROGRAM",
        project_files: &[],
    },
    // A constant reference in a type parameter (STRING length) is rejected with
    // P4029 unless the flag is on, which resolves it to the constant's value. A
    // POU-local VAR CONSTANT is used so the fixture needs no top-level-var-global
    // prerequisite.
    FlagFixture {
        key: "allow_constant_type_params",
        prereqs: &[],
        source: "FUNCTION_BLOCK fb1\nVAR CONSTANT\nSTRING_LENGTH : INT := 250;\nEND_VAR\nVAR_INPUT\nSTR : STRING[STRING_LENGTH];\nEND_VAR\nEND_FUNCTION_BLOCK\nPROGRAM p\nEND_PROGRAM",
        project_files: &[],
    },
    // TIME is a type keyword; using it as a function name needs the flag.
    FlagFixture {
        key: "allow_time_as_function_name",
        prereqs: &[],
        source: "FUNCTION TIME : INT\nVAR_INPUT x : INT; END_VAR\nTIME := x;\nEND_FUNCTION\nPROGRAM p\nEND_PROGRAM",
        project_files: &[],
    },
    // The IEC 61131-3:2013 long-time type LTIME and its literal. With the flag
    // off, LTIME is demoted to an identifier, so the `LTIME#...` duration
    // literal (which needs the LTIME keyword token) fails to parse; with it on,
    // both the type and the literal are recognized.
    FlagFixture {
        key: "allow_long_time_types",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nt : LTIME;\nEND_VAR\nt := LTIME#1000ms;\nEND_PROGRAM",
        project_files: &[],
    },
    // REF_TO / REF() without full Edition 3. With the flag off, REF_TO is
    // demoted to an identifier and the declaration fails to parse.
    FlagFixture {
        key: "allow_ref_to",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nx : REF_TO INT;\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // TwinCAT REFERENCE TO: without the flag, REFERENCE is a demoted identifier
    // and the declaration is a parse error; with it, the type parses.
    FlagFixture {
        key: "allow_reference_to",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nx : REFERENCE TO INT;\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // TwinCAT/CODESYS POINTER TO: without the flag, POINTER is a demoted
    // identifier and the declaration is a parse error; with it, the type
    // parses.
    FlagFixture {
        key: "allow_pointer_to",
        prereqs: &[],
        source: "PROGRAM main\nVAR\np : POINTER TO INT;\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // The ADR() address-of operator. With the flag off, ADR is an ordinary
    // identifier and the call is an undeclared function (P4017); with it on,
    // the call is rewritten to the reference address-of expression. Needs
    // allow_pointer_to for the destination pointer declaration.
    FlagFixture {
        key: "allow_adr",
        prereqs: &["allow_pointer_to"],
        source: "PROGRAM main\nVAR\nx : INT;\np : POINTER TO INT;\nEND_VAR\np := ADR(x);\nEND_PROGRAM",
        project_files: &[],
    },
    // Arithmetic on a REF_TO type (P2033). Needs REF_TO to parse at all.
    // Lowering does not lower it yet, so it is in a block no program
    // instantiates: `check` lowers only what a program reaches, and reports
    // here only what analysis decides.
    FlagFixture {
        key: "allow_ref_arithmetic",
        prereqs: &["allow_ref_to"],
        source: "FUNCTION_BLOCK Unused\nVAR\nx : INT;\nr : REF_TO INT := REF(x);\ny : INT;\nEND_VAR\ny := r + 1;\nEND_FUNCTION_BLOCK\nPROGRAM Main\nEND_PROGRAM",
        project_files: &[],
    },
    // REF() on a stack-allocated (function VAR_INPUT) variable (P2029).
    FlagFixture {
        key: "allow_ref_stack_variables",
        prereqs: &["allow_ref_to"],
        source: "FUNCTION MyFunc : INT\nVAR_INPUT\ninVal : INT;\nEND_VAR\nVAR\nr : REF_TO INT;\nEND_VAR\nr := REF(inVal);\nMyFunc := 0;\nEND_FUNCTION\nPROGRAM p\nEND_PROGRAM",
        project_files: &[],
    },
    // A reference to a variable of another type that is stored the same way
    // (P2032, type punning).
    FlagFixture {
        key: "allow_ref_type_punning",
        prereqs: &["allow_ref_to"],
        source: "PROGRAM Main\nVAR\nx : REAL;\nr : REF_TO DWORD;\nEND_VAR\nr := REF(x);\nEND_PROGRAM",
        project_files: &[],
    },
    // SIZEOF() operator — registered as a builtin only when the flag is on.
    FlagFixture {
        key: "allow_sizeof",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nx : INT;\ns : DINT;\nEND_VAR\ns := SIZEOF(x);\nEND_PROGRAM",
        project_files: &[],
    },
    // Implicit __SYSTEM_UP_TIME global, seeded only when the flag is on (P4007).
    FlagFixture {
        key: "allow_system_uptime_global",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nt : TIME;\nEND_VAR\nt := __SYSTEM_UP_TIME;\nEND_PROGRAM",
        project_files: &[],
    },
    // Implicit __SYSTEM_TIME_OF_DAY global, seeded only when the flag is on
    // (P4007).
    FlagFixture {
        key: "allow_system_time_of_day_global",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nt : TIME_OF_DAY;\nEND_VAR\nt := __SYSTEM_TIME_OF_DAY;\nEND_PROGRAM",
        project_files: &[],
    },
    // Cross-family widening: a BYTE arg to a strictly wider INT parameter
    // (P4026) is only allowed when the flag is on.
    FlagFixture {
        key: "allow_cross_family_widening",
        prereqs: &[],
        source: "FUNCTION TAKES_INT : INT\nVAR_INPUT\nx : INT;\nEND_VAR\nTAKES_INT := x;\nEND_FUNCTION\nPROGRAM main\nVAR\nresult : INT;\nb : BYTE;\nEND_VAR\nresult := TAKES_INT(b);\nEND_PROGRAM",
        project_files: &[],
    },
    // Cross-family conversion at equal width: a UDINT arg to a DWORD
    // parameter (or any bit string and the unsigned integer of its width) (P4026) is only allowed when the flag is on. This widens
    // nothing, which is why it is not the widening flag.
    FlagFixture {
        key: "allow_cross_family_conversion",
        prereqs: &[],
        source: "FUNCTION TAKES_DWORD : DWORD\nVAR_INPUT\nx : DWORD;\nEND_VAR\nTAKES_DWORD := x;\nEND_FUNCTION\nPROGRAM main\nVAR\nresult : DWORD;\nu : UDINT;\nEND_VAR\nresult := TAKES_DWORD(u);\nEND_PROGRAM",
        project_files: &[],
    },
    // Conversion of any integer to any other: a DINT arg to an INT parameter
    // (P4026) is only allowed when the flag is on. No dialect enables it.
    FlagFixture {
        key: "allow_implicit_integer_conversion",
        prereqs: &[],
        source: "FUNCTION TAKES_INT : INT\nVAR_INPUT\nx : INT;\nEND_VAR\nTAKES_INT := x;\nEND_FUNCTION\nPROGRAM main\nVAR\nresult : INT;\nd : DINT;\nEND_VAR\nresult := TAKES_INT(d);\nEND_PROGRAM",
        project_files: &[],
    },
    // Conversion of an LREAL to a REAL: an LREAL arg to a REAL parameter
    // (P4026) is only allowed when the flag is on. No dialect enables it.
    FlagFixture {
        key: "allow_implicit_real_narrowing",
        prereqs: &[],
        source: "FUNCTION TAKES_REAL : REAL\nVAR_INPUT\nx : REAL;\nEND_VAR\nTAKES_REAL := x;\nEND_FUNCTION\nPROGRAM main\nVAR\nresult : REAL;\nl : LREAL;\nEND_VAR\nresult := TAKES_REAL(l);\nEND_PROGRAM",
        project_files: &[],
    },
    // An integer whose width its context decides where a bit-string is
    // expected: TRUNC(r) -> BYTE arg (P4026) is only allowed when the flag is
    // on. An untyped literal needs no flag (ADR-0067).
    FlagFixture {
        key: "allow_untyped_int_to_bit_string",
        prereqs: &[],
        source: "FUNCTION TAKES_BYTE : BYTE\nVAR_INPUT\nx : BYTE;\nEND_VAR\nTAKES_BYTE := x;\nEND_FUNCTION\nPROGRAM main\nVAR\nresult : BYTE;\nr : REAL;\nEND_VAR\nresult := TAKES_BYTE(TRUNC(r));\nEND_PROGRAM",
        project_files: &[],
    },
    // Arithmetic on a bit-string operand: `b + 1` on BYTE (P4049) is only
    // allowed when the flag is on. It judges the bit string as the unsigned
    // integer of its width; it widens nothing.
    FlagFixture {
        key: "allow_bit_string_arithmetic",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nb : BYTE;\nEND_VAR\nb := b + 1;\nEND_PROGRAM",
        project_files: &[],
    },
    // `SHR(i, 1)` on an integer: rejected (P4131) when the flag is off.
    FlagFixture {
        key: "allow_integer_bit_shift",
        prereqs: &[],
        source: "PROGRAM main\nVAR\ni : INT;\nEND_VAR\ni := SHR(i, 1);\nEND_PROGRAM",
        project_files: &[],
    },
    // Partial-access bit syntax `.%Xn` as an alias for `.n` (P4033).
    FlagFixture {
        key: "allow_partial_access_syntax",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nb : BYTE;\nr : BOOL;\nEND_VAR\nr := b.%X0;\nEND_PROGRAM",
        project_files: &[],
    },
    // Curly-brace pragma skipped as trivia.
    FlagFixture {
        key: "allow_pragmas",
        prereqs: &[],
        source: "{attribute 'qualified_only'}\nPROGRAM p\nEND_PROGRAM",
        project_files: &[],
    },
    // AND_THEN short-circuit operator. With the flag off, AND_THEN is demoted
    // to an identifier and the expression fails to parse.
    FlagFixture {
        key: "allow_short_circuit_operators",
        prereqs: &[],
        source: "FUNCTION_BLOCK FB_Example\nVAR\na : BOOL;\nb : BOOL;\nresult : BOOL;\nEND_VAR\nresult := a AND_THEN b;\nEND_FUNCTION_BLOCK\nPROGRAM p\nEND_PROGRAM",
        project_files: &[],
    },
    // AT-located variable mixed with a plain variable in one VAR block (P4036).
    FlagFixture {
        key: "allow_mixed_located_var_declarations",
        prereqs: &[],
        source: "FUNCTION_BLOCK FB_Example\nVAR\ntempSensor AT%I* : INT;\nfbComm : BOOL;\nEND_VAR\nEND_FUNCTION_BLOCK\nPROGRAM p\nEND_PROGRAM",
        project_files: &[],
    },
    // `AT %I*` on a structure's element: rejected (P4138) when the flag is
    // off.
    FlagFixture {
        key: "allow_structure_member_address",
        prereqs: &[],
        source: "TYPE Io : STRUCT start AT %I* : BOOL; END_STRUCT; END_TYPE\nPROGRAM main\nVAR\nio : Io;\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // A VAR initializer that is a constant expression (not a bare literal).
    // The parser accepts this unconditionally; the flag gates a later
    // semantic fold pass (P4037 when off, even though the expression is
    // foldable).
    FlagFixture {
        key: "allow_constant_initializer_expressions",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nd2r : LREAL := 4.25/180.0;\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // A hex/binary/octal bit-string literal used as a CASE label. The parser
    // accepts it unconditionally; the flag gates a semantic rule (P4041 when
    // off).
    FlagFixture {
        key: "allow_radix_case_labels",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nx : DINT;\ny : DINT;\nEND_VAR\nCASE x OF\n16#D012: y := 1;\nEND_CASE;\nEND_PROGRAM",
        project_files: &[],
    },
    // `INT#5:`: rejected (P4136) when the flag is off.
    FlagFixture {
        key: "allow_typed_case_labels",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nn : INT;\nEND_VAR\nCASE n OF\nINT#5: n := 1;\nEND_CASE;\nEND_PROGRAM",
        project_files: &[],
    },
    // `CASE b OF` on a BYTE: rejected (P4133) when the flag is off.
    FlagFixture {
        key: "allow_bit_string_case_selector",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nb : BYTE;\ny : DINT;\nEND_VAR\nCASE b OF\n1: y := 1;\nEND_CASE;\nEND_PROGRAM",
        project_files: &[],
    },
    // The STRING(n) parenthesis length delimiter. The grammar accepts it
    // unconditionally; a token-stream rule rejects it (P4042) when the flag
    // is off. The standard STRING[n] bracket form is always accepted.
    FlagFixture {
        key: "allow_paren_string_length",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nhostName : STRING(255);\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // `STRING[2 * 5]`: rejected (P4139) when the flag is off.
    FlagFixture {
        key: "allow_string_length_expression",
        prereqs: &[],
        source: "PROGRAM main\nVAR\ns : STRING[2 * 5];\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // A general expression (pointer deref + member access) as a struct/FB
    // initializer value. The parser accepts it unconditionally; a semantic
    // rule rejects it (P4043) when the flag is off. Requires allow_ref_to for
    // the REF_TO deref in the value expression. Lowering does not lower such
    // an initializer yet, so it is in a block no program instantiates.
    FlagFixture {
        key: "allow_struct_initializer_expressions",
        prereqs: &["allow_ref_to"],
        source: "FUNCTION_BLOCK FB_Device\nVAR_INPUT\nDelta : INT;\nEND_VAR\nEND_FUNCTION_BLOCK\nTYPE MyStruct :\nSTRUCT\nx : INT;\nEND_STRUCT;\nEND_TYPE\nFUNCTION_BLOCK Unused\nVAR\npDevice : REF_TO FB_Device;\ns : MyStruct := (x := pDevice^.Delta);\nEND_VAR\nEND_FUNCTION_BLOCK\nPROGRAM main\nEND_PROGRAM",
        project_files: &[],
    },
    // The IEC 61131-3:2013 EXTENDS clause on a FUNCTION_BLOCK header. With the
    // flag off, EXTENDS demotes to a plain identifier, so two consecutive
    // identifiers after the FB name is a parse error. With the flag on, it
    // parses as the inheritance clause.
    FlagFixture {
        key: "allow_fb_inheritance",
        prereqs: &[],
        source: "FUNCTION_BLOCK FB_Base\nVAR\nx : INT;\nEND_VAR\nEND_FUNCTION_BLOCK\nFUNCTION_BLOCK FB_Derived EXTENDS FB_Base\nEND_FUNCTION_BLOCK",
        project_files: &[],
    },
    // A PROPERTY declaration: rejected (P4142) when the flag is off.
    // `allow_fb_inheritance` is what recognizes PROPERTY at all.
    FlagFixture {
        key: "allow_property",
        prereqs: &["allow_fb_inheritance"],
        source: "FUNCTION_BLOCK FB_Motor\nVAR\nx : INT;\nEND_VAR\nPROPERTY Speed : INT\nGET\nSpeed := x;\nEND_GET\nEND_PROPERTY\nEND_FUNCTION_BLOCK",
        project_files: &[],
    },
    // `THIS^`: rejected (P4143) when the flag is off. `allow_fb_inheritance`
    // is what recognizes METHOD and THIS at all.
    FlagFixture {
        key: "allow_this_pointer",
        prereqs: &["allow_fb_inheritance"],
        source: "FUNCTION_BLOCK FB_Motor\nMETHOD Stop\nEND_METHOD\nMETHOD Halt\nTHIS^.Stop();\nEND_METHOD\nEND_FUNCTION_BLOCK",
        project_files: &[],
    },
    // An explicit per-member value in an enum declaration. The parser accepts
    // it unconditionally; a semantic rule rejects it (P4055) when the flag is
    // off. A declaration whose members are all bare names is Edition 2 syntax
    // and is accepted either way.
    FlagFixture {
        key: "allow_enum_explicit_values",
        prereqs: &[],
        source: "TYPE\nE_ModeLanguage : (Deutsch := 1, English := 2);\nEND_TYPE\nPROGRAM main\nEND_PROGRAM",
        project_files: &[],
    },
    // The base-type suffix on an enum declaration. The parser accepts it
    // unconditionally; a semantic rule rejects it (P4056) when the flag is
    // off. A declaration without the suffix sizes automatically and is
    // accepted either way.
    FlagFixture {
        key: "allow_enum_base_type",
        prereqs: &[],
        source: "TYPE\nE_Small : (A, B) WORD;\nEND_TYPE\nPROGRAM main\nEND_PROGRAM",
        project_files: &[],
    },
    // A keyword (ON, STEP, R_EDGE, F_EDGE) as a name. The parser accepts it
    // unconditionally; a semantic rule rejects it (P4095) when the flag is
    // off.
    FlagFixture {
        key: "allow_keywords_as_names",
        prereqs: &[],
        source: "TYPE\nM : (Off, On);\nEND_TYPE\nPROGRAM main\nEND_PROGRAM",
        project_files: &[],
    },
    // A variable named `at`: rejected (P4141) when the flag is off.
    FlagFixture {
        key: "allow_at_as_name",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nat : INT;\nEND_VAR\nat := 1;\nEND_PROGRAM",
        project_files: &[],
    },
    // The Beckhoff TwinCAT/CODESYS PERSISTENT variable qualifier. With the
    // flag off, PERSISTENT demotes to a plain identifier, so it collides with
    // the following declaration name and fails to parse. With the flag on,
    // it parses as the qualifier.
    FlagFixture {
        key: "allow_persistent_var",
        prereqs: &["allow_top_level_var_global"],
        source: "VAR_GLOBAL PERSISTENT\nnCounter : DINT;\nEND_VAR",
        project_files: &[],
    },
    // A VAR_INST section in a method. With the flag off, VAR_INST demotes to
    // a plain identifier and the section does not parse.
    FlagFixture {
        key: "allow_var_inst",
        prereqs: &["allow_fb_inheritance"],
        source: "FUNCTION_BLOCK fb\nMETHOD m\nVAR_INST\nn : INT;\nEND_VAR\nn := 1;\nEND_METHOD\nEND_FUNCTION_BLOCK",
        project_files: &[],
    },
    // A VAR_STAT section in a function. With the flag off, VAR_STAT demotes
    // to a plain identifier and the section does not parse.
    FlagFixture {
        key: "allow_var_stat",
        prereqs: &[],
        source: "FUNCTION f : INT\nVAR_STAT\nn : INT;\nEND_VAR\nn := n + 1;\nf := n;\nEND_FUNCTION",
        project_files: &[],
    },
    // The Edition 3 CONTINUE statement. With the flag off, CONTINUE demotes
    // to a plain identifier, and an identifier alone is not a statement.
    FlagFixture {
        key: "allow_continue",
        prereqs: &[],
        source: "PROGRAM main\nVAR i : INT; END_VAR\nFOR i := 1 TO 3 DO\nCONTINUE;\nEND_FOR;\nEND_PROGRAM",
        project_files: &[],
    },
    // A hex bound on an array dimension. The grammar accepts it
    // unconditionally; a token-stream rule rejects it (P4096) when the flag
    // is off. A decimal bound is always accepted.
    FlagFixture {
        key: "allow_radix_subrange_bounds",
        prereqs: &[],
        source: "PROGRAM main\nVAR\na : ARRAY[16#0..16#F] OF INT;\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // `INT(1..5) := INT#3`: rejected (P4137) when the flag is off.
    FlagFixture {
        key: "allow_typed_subrange_default",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nn : INT(1..5) := INT#3;\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // `RETURN(cond)`: the grammar accepts it unconditionally; a token-stream
    // rule rejects it (P4098) when the flag is off. A plain `RETURN;` is
    // always accepted.
    FlagFixture {
        key: "allow_conditional_return",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nb : BOOL;\nEND_VAR\nRETURN(b);\nEND_PROGRAM",
        project_files: &[],
    },
    // A `;` after the POU header, before the first VAR block. The grammar
    // accepts it unconditionally; a token-stream rule rejects it (P4100)
    // when the flag is off.
    FlagFixture {
        key: "allow_pou_header_semicolon",
        prereqs: &[],
        source: "PROGRAM main;\nVAR\na : INT;\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // A call argument with no value (`b :=,`): the grammar accepts it
    // unconditionally; a token-stream rule rejects it (P4102) when the flag is
    // off.
    FlagFixture {
        key: "allow_omitted_call_argument",
        prereqs: &[],
        source: "FUNCTION_BLOCK FB_X\nVAR_INPUT\nb : INT;\nc : INT;\nEND_VAR\nEND_FUNCTION_BLOCK\nPROGRAM main\nVAR\nf : FB_X;\nEND_VAR\nf(b :=, c := 1);\nEND_PROGRAM",
        project_files: &[],
    },
    // A trailing comma in an argument list: rejected (P4103) when the flag is
    // off.
    FlagFixture {
        key: "allow_trailing_call_comma",
        prereqs: &[],
        source: "FUNCTION_BLOCK FB_X\nVAR_INPUT\nb : INT;\nc : INT;\nEND_VAR\nEND_FUNCTION_BLOCK\nPROGRAM main\nVAR\nf : FB_X;\nEND_VAR\nf(c := 1, );\nEND_PROGRAM",
        project_files: &[],
    },
    // Positional inputs before named ones: rejected (P4001) when the flag is
    // off.
    FlagFixture {
        key: "allow_positional_prefix_call",
        prereqs: &[],
        source: "FUNCTION F : INT\nVAR_INPUT\na : INT;\nb : INT := 1;\nEND_VAR\nF := a + b;\nEND_FUNCTION\nPROGRAM main\nVAR\nx : INT;\nEND_VAR\nx := F(1, b := 2);\nEND_PROGRAM",
        project_files: &[],
    },
    // Named first inputs before positional ones: rejected (P4145) when the
    // flag is off.
    FlagFixture {
        key: "allow_positional_after_named_call",
        prereqs: &[],
        source: "FUNCTION F : INT\nVAR_INPUT\na : INT;\nb : INT := 1;\nEND_VAR\nF := a + b;\nEND_FUNCTION\nPROGRAM main\nVAR\nx : INT;\nEND_VAR\nx := F(a := 1, 2);\nEND_PROGRAM",
        project_files: &[],
    },
    // A library prefix on a type name: rejected (P4105) when the flag is off.
    // The prefix must name the project that declares the type, so the
    // fixture checks that project's source alongside.
    FlagFixture {
        key: "allow_qualified_names",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nb : BROTLib.FB_Blinker;\nEND_VAR\nEND_PROGRAM",
        project_files: &[ProjectFile {
            project: "BROTLib",
            name: "brot.st",
            content: "FUNCTION_BLOCK FB_Blinker\nEND_FUNCTION_BLOCK",
        }],
    },
    // A function block instance in a program's VAR_TEMP: rejected (P4106)
    // when the flag is off.
    FlagFixture {
        key: "allow_var_temp_fb_instances",
        prereqs: &[],
        source: "FUNCTION_BLOCK FB_X\nEND_FUNCTION_BLOCK\nPROGRAM main\nVAR_TEMP\nf : FB_X;\nEND_VAR\nf();\nEND_PROGRAM",
        project_files: &[],
    },
    // A METHOD in a PROGRAM: rejected (P4108) when the flag is off.
    // `allow_fb_inheritance` is what recognizes METHOD at all.
    FlagFixture {
        key: "allow_program_methods",
        prereqs: &["allow_fb_inheritance"],
        source: "PROGRAM main\nVAR\nx : INT;\nEND_VAR\nMETHOD Reset\nx := 0;\nEND_METHOD\nx := x + 1;\nEND_PROGRAM",
        project_files: &[],
    },
    // `+x`: rejected (P4110) when the flag is off.
    FlagFixture {
        key: "allow_unary_plus",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nx : DINT;\nEND_VAR\nx := +x;\nEND_PROGRAM",
        project_files: &[],
    },
    // `F(x);`, a function called as a statement: rejected (P4113) when the
    // flag is off.
    FlagFixture {
        key: "allow_function_call_statement",
        prereqs: &[],
        source: "FUNCTION F : INT\nVAR_INPUT\na : INT;\nEND_VAR\nF := a;\nEND_FUNCTION\nPROGRAM main\nVAR\nx : INT;\nEND_VAR\nF(x);\nEND_PROGRAM",
        project_files: &[],
    },
    // A `BIT` structure member: `BIT` names no type (P2008) when the flag is
    // off.
    FlagFixture {
        key: "allow_bit_type",
        prereqs: &[],
        source: "TYPE S : STRUCT b : BIT; END_STRUCT; END_TYPE\nPROGRAM main\nVAR\ns : S;\nEND_VAR\ns.b := TRUE;\nEND_PROGRAM",
        project_files: &[],
    },
    // `a[2](...)`, a call of an element of an array of instances: rejected
    // (P4123) when the flag is off.
    FlagFixture {
        key: "allow_array_element_fb_call",
        prereqs: &[],
        source: "FUNCTION_BLOCK CNT\nVAR_INPUT\ninc : INT;\nEND_VAR\nEND_FUNCTION_BLOCK\nPROGRAM main\nVAR\na : ARRAY[1..3] OF CNT;\nEND_VAR\na[2](inc := 1);\nEND_PROGRAM",
        project_files: &[],
    },
    // `FOR o[1] := ...`, an array element as a FOR control variable:
    // rejected (P4134) when the flag is off.
    FlagFixture {
        key: "allow_array_element_for_control",
        prereqs: &[],
        source: "PROGRAM main\nVAR\no : ARRAY[1..2] OF DINT;\nn : DINT;\nEND_VAR\nFOR o[1] := 0 TO 3 DO\nn := n + 1;\nEND_FOR;\nEND_PROGRAM",
        project_files: &[],
    },
    // A function block instance in a function's VAR: rejected (P4124) when
    // the flag is off.
    FlagFixture {
        key: "allow_function_fb_instances",
        prereqs: &[],
        source: "FUNCTION_BLOCK FB_X\nVAR_OUTPUT\nq : INT;\nEND_VAR\nq := 1;\nEND_FUNCTION_BLOCK\nFUNCTION F : INT\nVAR\nx : FB_X;\nEND_VAR\nx();\nF := x.q;\nEND_FUNCTION\nPROGRAM main\nVAR\nr : INT;\nEND_VAR\nr := F();\nEND_PROGRAM",
        project_files: &[],
    },
    // `UNION ... END_UNION`: the keywords demote to identifiers when the
    // flag is off, so the declaration is a syntax error (P0002). No program
    // holds a union, so `check` does not lower it.
    FlagFixture {
        key: "allow_union",
        prereqs: &[],
        source: "TYPE U : UNION i : INT; r : REAL; END_UNION; END_TYPE\nPROGRAM main\nVAR\nx : INT;\nEND_VAR\nx := 1;\nEND_PROGRAM",
        project_files: &[],
    },
    // `FUNCTION F` with no return type: rejected (P4114) when the flag is
    // off.
    FlagFixture {
        key: "allow_function_without_return_type",
        prereqs: &[],
        source: "FUNCTION F\nVAR\nb : INT;\nEND_VAR\nb := 1;\nEND_FUNCTION",
        project_files: &[],
    },
    // `ARRAY[..] OF UINT(1..10)`: rejected (P4116) when the flag is off.
    FlagFixture {
        key: "allow_array_subrange_element",
        prereqs: &[],
        source: "PROGRAM main\nVAR\na : ARRAY[1..3] OF UINT(1..10);\nEND_VAR\na[1] := 2;\nEND_PROGRAM",
        project_files: &[],
    },
    // `FUNCTION F : UINT(0..10)`: rejected (P4118) when the flag is off.
    FlagFixture {
        key: "allow_subrange_return_type",
        prereqs: &[],
        source: "FUNCTION F : UINT(0..10)\nF := 1;\nEND_FUNCTION\nPROGRAM main\nVAR\nx : UINT;\nEND_VAR\nx := F();\nEND_PROGRAM",
        project_files: &[],
    },
    // `VAR_IN_OUT CONSTANT`: rejected (P4120) when the flag is off.
    FlagFixture {
        key: "allow_in_out_constant",
        prereqs: &[],
        source: "FUNCTION F : INT\nVAR_IN_OUT CONSTANT\nx : INT;\nEND_VAR\nF := x;\nEND_FUNCTION\nPROGRAM main\nVAR\na : INT;\nr : INT;\nEND_VAR\nr := F(x := a);\nEND_PROGRAM",
        project_files: &[],
    },
    // `VAR_INPUT CONSTANT`: rejected (P4126) when the flag is off.
    FlagFixture {
        key: "allow_input_constant",
        prereqs: &[],
        source: "FUNCTION F : INT\nVAR_INPUT CONSTANT\nx : INT;\nEND_VAR\nF := x;\nEND_FUNCTION\nPROGRAM main\nVAR\nr : INT;\nEND_VAR\nr := F(x := 1);\nEND_PROGRAM",
        project_files: &[],
    },
    // `ARRAY[*]` in `VAR_IN_OUT`: rejected (P4128) when the flag is off.
    FlagFixture {
        key: "allow_variable_length_arrays",
        prereqs: &[],
        source: "FUNCTION F : DINT\nVAR_IN_OUT\na : ARRAY[*] OF INT;\nEND_VAR\nF := LOWER_BOUND(a, 1);\nEND_FUNCTION\nPROGRAM main\nEND_PROGRAM",
        project_files: &[],
    },
    // `TOD#hh:mm`: rejected (P0014) when the flag is off.
    FlagFixture {
        key: "allow_time_of_day_without_seconds",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nt : TOD := TOD#12:30;\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // `us`/`ns` duration units: rejected (P0013) when the flag is off.
    FlagFixture {
        key: "allow_sub_millisecond_units",
        prereqs: &[],
        source: "PROGRAM main\nVAR\nt : TIME := T#1ms1000us;\nEND_VAR\nEND_PROGRAM",
        project_files: &[],
    },
    // `Type.value`: rejected (P4104) when the flag is off.
    FlagFixture {
        key: "allow_dotted_enum_value",
        prereqs: &[],
        source: "TYPE E_Blink : (off, slow); END_TYPE\nPROGRAM main\nVAR\ns : E_Blink;\nEND_VAR\nCASE s OF\nE_Blink.slow: ;\nEND_CASE;\nEND_PROGRAM",
        project_files: &[],
    },
];

/// The sources a fixture checks: its own, then its project files.
fn fixture_sources(fx: &FlagFixture) -> Vec<SourceInput> {
    let mut sources = source(fx.source);
    sources.extend(fx.project_files.iter().map(|file| SourceInput {
        name: file.name.into(),
        content: file.content.into(),
        project: Some(file.project.into()),
    }));
    sources
}

/// Builds an ed2 options object with the given flags enabled.
fn ed2_with(flags: &[&str]) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert(
        "dialect".into(),
        serde_json::Value::String("iec61131-3-ed2".into()),
    );
    for flag in flags {
        map.insert((*flag).to_string(), serde_json::Value::Bool(true));
    }
    serde_json::Value::Object(map)
}

/// Completeness: every feature flag must have a behavioral fixture. Adding a
/// flag without one fails here rather than passing silently — there is no
/// "not yet enforced" escape hatch.
#[test]
fn every_feature_flag_has_a_fixture() {
    for fd in CompilerOptions::FEATURE_DESCRIPTORS {
        let has_fixture = FLAG_FIXTURES.iter().any(|f| f.key == fd.option_key);
        assert!(
            has_fixture,
            "feature flag `{}` has no behavioral fixture. Add a source snippet to FLAG_FIXTURES \
             that is rejected with the flag off and accepted with it on. Every flag must gate \
             real behavior; a flag that gates nothing is a dead flag and must be removed instead.",
            fd.option_key
        );
    }
}

/// Consistency guard: every fixture key and prerequisite must name a real flag.
#[test]
fn fixture_keys_name_real_flags() {
    let is_flag = |key: &str| {
        CompilerOptions::FEATURE_DESCRIPTORS
            .iter()
            .any(|fd| fd.option_key == key)
    };

    for fx in FLAG_FIXTURES {
        assert!(
            is_flag(fx.key),
            "fixture key `{}` matches no FEATURE_DESCRIPTOR (typo or removed flag?)",
            fx.key
        );
        for prereq in fx.prereqs {
            assert!(
                is_flag(prereq),
                "fixture `{}` lists unknown prerequisite `{}`",
                fx.key,
                prereq
            );
        }
    }
}

/// Behavior: with prerequisites held constant, each flag flips its example
/// source from rejected (off) to accepted (on). This is what replaces the
/// count/state coupling — proof the flag gates real behavior.
#[test]
fn each_feature_flag_gates_its_example_source_off_then_on() {
    for fx in FLAG_FIXTURES {
        let mut on_flags = fx.prereqs.to_vec();
        on_flags.push(fx.key);

        let sources = fixture_sources(fx);
        let off = tools::check::build_response(&sources, &ed2_with(fx.prereqs));
        assert!(
            !off.ok,
            "flag `{}`: source expected to be REJECTED with the flag off (prereqs {:?}) but it \
             compiled cleanly. The fixture no longer isolates the flag.\nsource:\n{}",
            fx.key, fx.prereqs, fx.source
        );

        let on = tools::check::build_response(&sources, &ed2_with(&on_flags));
        assert!(
            on.ok,
            "flag `{}`: source expected to be ACCEPTED with the flag on but got diagnostics: \
             {:?}\nsource:\n{}",
            fx.key, on.diagnostics, fx.source
        );
    }
}
