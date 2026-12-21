use std::path::PathBuf;

use clap::Parser;

use ironplc_cli::cli;
use ironplc_cli::logger;
use ironplc_cli::lsp;
use ironplc_parser::options::{
    describe_dialects, BcdInvalidDigit, BcdOverflow, BehaviorPolicy, CompilerOptions, Dialect,
    FTrigFirstCall, StringToNumFailure, StringToNumNonNumeric,
};
use ironplc_sources::LibraryName;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Parser, Debug)]
#[command(name = "ironplcc", about = "IronPLC compiler")]
struct Args {
    /// Turn on verbose logging. Repeat to increase verbosity.
    #[arg(short, long, action = clap::ArgAction::Count)]
    verbose: u8,

    /// Sets the logging to write to a file.
    #[arg(short, long)]
    log_file: Option<PathBuf>,

    /// Selects the subcommand.
    #[command(subcommand)]
    action: Action,
}

/// Newtype around [`Dialect`] used only as a `clap::ValueEnum` adapter.
///
/// We cannot implement `ValueEnum` directly on `Dialect` because of Rust's
/// orphan rule: both `clap::ValueEnum` and `Dialect` live in foreign crates.
/// Adding clap as a dep to the parser crate is undesirable.
#[derive(Clone, Copy, Debug, Default)]
struct ClapDialect(Dialect);

impl From<ClapDialect> for Dialect {
    fn from(c: ClapDialect) -> Self {
        c.0
    }
}

impl clap::ValueEnum for ClapDialect {
    fn value_variants<'a>() -> &'a [Self] {
        // Mirrors `Dialect::ALL`. A test below guards the two against drift.
        &[
            ClapDialect(Dialect::Iec61131_3Ed2),
            ClapDialect(Dialect::Iec61131_3Ed3),
            ClapDialect(Dialect::Rusty),
            ClapDialect(Dialect::Codesys),
            ClapDialect(Dialect::TwinCat),
        ]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        Some(clap::builder::PossibleValue::new(self.0.cli_name()).help(self.0.description()))
    }
}

/// Declares a `clap::ValueEnum` newtype around a behavior policy enum, for
/// the same orphan-rule reason as [`ClapDialect`]. The variants, their CLI
/// names and their help text all come from the policy's own
/// [`BehaviorPolicy`] impl, so the CLI cannot drift from the compiler.
macro_rules! clap_policy {
    ($name:ident, $policy:ident) => {
        #[derive(Clone, Copy, Debug)]
        struct $name($policy);

        impl clap::ValueEnum for $name {
            fn value_variants<'a>() -> &'a [Self] {
                // SAFETY-free transmute avoidance: build the slice once from
                // the policy's own list.
                static VARIANTS: std::sync::OnceLock<Vec<$name>> = std::sync::OnceLock::new();
                VARIANTS.get_or_init(|| $policy::ALL.iter().map(|p| $name(*p)).collect())
            }

            fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
                Some(
                    clap::builder::PossibleValue::new(self.0.cli_name()).help(self.0.description()),
                )
            }
        }
    };
}

clap_policy!(ClapStringToNumNonNumeric, StringToNumNonNumeric);
clap_policy!(ClapStringToNumFailure, StringToNumFailure);
clap_policy!(ClapFTrigFirstCall, FTrigFirstCall);
clap_policy!(ClapBcdInvalidDigit, BcdInvalidDigit);
clap_policy!(ClapBcdOverflow, BcdOverflow);

/// Shared arguments for commands that operate on source files.
#[derive(clap::Args, Debug)]
struct FileArgs {
    /// Files to include. Directory names can be given to
    /// add all files in the given directory.
    files: Vec<PathBuf>,

    /// Select the language dialect.
    /// Defaults to strict IEC 61131-3:2003 (Edition 2).
    /// Individual --allow-* flags can override the dialect's defaults.
    #[arg(long, default_value = "iec61131-3-ed2")]
    dialect: ClapDialect,

    /// Allow missing semicolons after keyword statements like END_IF and END_STRUCT.
    #[arg(long)]
    allow_missing_semicolon: bool,

    /// Allow VAR_GLOBAL declarations at the top level (outside CONFIGURATION).
    /// This is an extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_top_level_var_global: bool,

    /// Allow constant references in type parameters (e.g., STRING[MY_CONST])
    /// and constant expressions as array bounds (e.g., ARRAY[0..N - 1]).
    /// This is an extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_constant_type_params: bool,

    /// Allow empty variable blocks (VAR END_VAR, VAR_INPUT END_VAR, etc.).
    /// This is an extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_empty_var_blocks: bool,

    /// Allow TIME to be used as a function name (e.g., TIME()).
    /// Required for OSCAT compatibility where TIME() reads the PLC system clock.
    #[arg(long)]
    allow_time_as_function_name: bool,

    /// Allow C-style comments (// line comments and /* block comments */).
    /// These are not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_c_style_comments: bool,

    /// Allow the IEC 61131-3:2013 long-time-type keywords (LTIME, LDATE, LTOD,
    /// LDT). Without this flag those words remain available as identifiers.
    #[arg(long)]
    allow_long_time_types: bool,

    /// Allow REF_TO, REF(), and NULL syntax (standardized in IEC 61131-3:2013)
    /// without enabling the rest of Edition 3. This is useful for libraries like
    /// OSCAT that use references but also use Edition 3 type names (LDT, LTIME)
    /// as identifiers.
    #[arg(long)]
    allow_ref_to: bool,

    /// Allow the Beckhoff TwinCAT/CODESYS `REFERENCE TO` reference type and the
    /// `REF=` binding operator. This is an extension, an alternative to
    /// `--allow-ref-to`; the `twincat` and `codesys` dialects enable it.
    #[arg(long)]
    allow_reference_to: bool,

    /// Allow the Beckhoff TwinCAT/CODESYS `POINTER TO` pointer type with
    /// explicit dereference (^). This is an extension; the `twincat` and
    /// `codesys` dialects enable it.
    #[arg(long)]
    allow_pointer_to: bool,

    /// Allow the ADR() address-of operator, which returns a typed pointer to
    /// a variable. This is an extension; the `twincat` and `codesys` dialects
    /// enable it.
    #[arg(long)]
    allow_adr: bool,

    /// Allow the `PERSISTENT` variable qualifier, alone or combined with
    /// `RETAIN` in either order, on `VAR`, `VAR_GLOBAL`, `VAR_INPUT` and
    /// `VAR_OUTPUT` blocks.
    /// This is an extension, not part of the IEC 61131-3 standard; the
    /// `twincat` and `codesys` dialects enable it.
    #[arg(long)]
    allow_persistent_var: bool,

    /// Allow a `VAR_INST` section in a method, whose variables keep their
    /// values between calls. This is an extension, not part of the
    /// IEC 61131-3 standard; the `twincat` and `codesys` dialects enable it.
    #[arg(long)]
    allow_var_inst: bool,

    /// Allow a `VAR_STAT` section in a function, function block or method,
    /// whose variables exist once and keep their values between calls. This
    /// is an extension, not part of the IEC 61131-3 standard; the `twincat`
    /// and `codesys` dialects enable it.
    #[arg(long)]
    allow_var_stat: bool,

    /// Allow arithmetic (+, -) and ordering comparisons (<, >, <=, >=) on REF_TO types.
    /// This is an extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_ref_arithmetic: bool,

    /// Allow REF() on stack-allocated variables (VAR_TEMP, FUNCTION VAR_INPUT/VAR_OUTPUT).
    /// Required for OSCAT type-punning patterns where the reference doesn't escape.
    #[arg(long)]
    allow_ref_stack_variables: bool,

    /// Allow assigning between REF_TO types of different base types (type punning).
    /// Required for OSCAT patterns like interpreting REAL bits as DWORD via
    /// REF(real_var) into a REF_TO DWORD.
    #[arg(long)]
    allow_ref_type_punning: bool,

    /// Allow integer literals (0 or 1) as BOOL variable initializers.
    /// This is an extension supported by CoDeSys, TwinCAT, and RuSTy.
    #[arg(long)]
    allow_int_to_bool_initializer: bool,

    /// Allow SIZEOF() operator that returns the size in bytes of a variable or type.
    /// This is an extension supported by CODESYS, TwinCAT, and RuSTy.
    #[arg(long)]
    allow_sizeof: bool,

    /// Expose __SYSTEM_UP_TIME (TIME) and __SYSTEM_UP_LTIME (LTIME) as implicit
    /// VAR_GLOBALs containing the VM's monotonic uptime in milliseconds.
    #[arg(long)]
    allow_system_uptime_global: bool,

    /// Allow implicit widening from a bit-string type to a strictly wider
    /// integer type (e.g. BYTE→INT). This is an extension.
    #[arg(long)]
    allow_cross_family_widening: bool,

    /// Allow implicit conversion between a bit string and the unsigned
    /// integer of its width (WORD and UINT, DWORD and UDINT, ...), in both
    /// directions. The two share a slot, so this converts rather than widens.
    /// This is an extension.
    #[arg(long)]
    allow_cross_family_conversion: bool,

    /// Allow an integer whose width its context decides, such as `TRUNC(r)`,
    /// `ABS(5)` or `16#0F + 1`, where a bit-string type is expected (e.g.
    /// `w := TRUNC(r)` on a WORD). An untyped integer literal is accepted as
    /// a bit string without this flag. This is an extension.
    #[arg(long)]
    allow_untyped_int_to_bit_string: bool,

    /// Allow arithmetic on bit-string operands (e.g. BYTE + 1), treating a
    /// bit string as the unsigned integer of its width. This is an
    /// extension.
    #[arg(long)]
    allow_bit_string_arithmetic: bool,

    /// Allow IEC 61131-3:2013 partial-access syntax: the bit form `.%Xn` (an
    /// alias for the short form `.n`) and the byte/word/dword/lword forms
    /// `.%Bn`, `.%Wn`, `.%Dn`, `.%Ln`.
    #[arg(long)]
    allow_partial_access_syntax: bool,

    /// Allow curly-brace pragmas ({attribute 'name'}) as opaque, skipped trivia.
    /// This is an extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_pragmas: bool,

    /// Allow the AND_THEN and OR_ELSE short-circuit boolean operators
    /// (Beckhoff/CODESYS extension).
    /// This is an extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_short_circuit_operators: bool,

    /// Allow an AT-located variable inside an otherwise plain
    /// VAR/VAR_INPUT/VAR_OUTPUT block, instead of requiring its own dedicated
    /// block. This is an extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_mixed_located_var_declarations: bool,

    /// Allow a VAR initializer to be a constant expression (e.g. SCALE*4.0)
    /// rather than only a bare literal. This is an extension not part
    /// of the IEC 61131-3 standard.
    #[arg(long)]
    allow_constant_initializer_expressions: bool,

    /// Allow hex/binary/octal literals (e.g. 16#D012, 2#1010) as CASE labels
    /// and as the bounds of a CASE subrange label. This is an extension not
    /// part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_radix_case_labels: bool,

    /// Allow the STRING(n)/WSTRING(n) parenthesis length delimiter in addition
    /// to the standard STRING[n]/WSTRING[n] brackets. This is a dialect
    /// extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_paren_string_length: bool,

    /// Allow hex/binary/octal literals (e.g. 16#FF, 2#1010) as the bounds
    /// of a subrange type or an array dimension. This is an extension not
    /// part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_radix_subrange_bounds: bool,

    /// Allow RETURN(condition), a RETURN that happens only when the BOOL
    /// condition is TRUE. This is an extension not part of the IEC 61131-3
    /// standard.
    #[arg(long)]
    allow_conditional_return: bool,
    /// Allow a semicolon after a PROGRAM, FUNCTION, FUNCTION_BLOCK or
    /// METHOD header (e.g. `FUNCTION_BLOCK FB EXTENDS FB_Base;`). This is a
    /// dialect extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_pou_header_semicolon: bool,

    /// Allow a call argument with no value (`b :=,` or `Error=> ,`), which is
    /// the same as leaving the argument out. This is an extension not part of
    /// the IEC 61131-3 standard.
    #[arg(long)]
    allow_omitted_call_argument: bool,

    /// Allow a trailing comma before the closing parenthesis of a call's
    /// argument list. This is an extension not part of the IEC 61131-3
    /// standard.
    #[arg(long)]
    allow_trailing_call_comma: bool,

    /// Allow a call that passes its first inputs by position and the rest by
    /// name, as in `F(x, P := 2.0)`. This is an extension not part of the IEC
    /// 61131-3 standard.
    #[arg(long)]
    allow_positional_prefix_call: bool,

    /// Allow `Type.value` as the spelling of a qualified enumerated value,
    /// besides the standard `Type#value`. This is an extension not part of the
    /// IEC 61131-3 standard.
    #[arg(long)]
    allow_dotted_enum_value: bool,

    /// Allow CONCAT of more than two strings (e.g. `CONCAT(a, b, c)`), as
    /// IEC 61131-3 declares it extensible. Enabled by the IEC 61131-3
    /// dialects and by `--dialect=rusty`; CODESYS and TwinCAT declare
    /// CONCAT with two inputs.
    #[arg(long)]
    allow_extensible_concat: bool,

    /// Allow GT, GE, EQ, LE and LT of more than two inputs (e.g.
    /// `GT(a, b, c)`, which is `a > b AND b > c`), as IEC 61131-3 declares
    /// them extensible. Enabled by the IEC 61131-3 dialects and by
    /// `--dialect=rusty`.
    #[arg(long)]
    allow_extensible_compare: bool,

    /// Allow a library prefix on a type name (`TcUnit.FB_TestSuite`) or a
    /// function call (`Tc2_Math.LTRUNC(x)`). The prefix must name the library
    /// or project that declares the type or function. This is an extension
    /// not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_qualified_names: bool,

    /// Allow a function block instance declared in VAR_TEMP, which starts
    /// again on every execution of the POU that declares it. This is an
    /// extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_var_temp_fb_instances: bool,

    /// Allow `CTU_INT`, `CTD_INT` and `CTUD_INT`, the names IEC 61131-3:2013
    /// gives the `INT` counters `CTU`, `CTD` and `CTUD`. Not part of
    /// Edition 2. Enabled by `--dialect=iec61131-3-ed3`.
    #[arg(long)]
    allow_int_counter_names: bool,

    /// Allow `ATAN2`, the two-input arc tangent IEC 61131-3:2013 adds to the
    /// numerical functions. Not part of Edition 2, where `ATAN2` is an
    /// ordinary name. Enabled by `--dialect=iec61131-3-ed3`.
    #[arg(long)]
    allow_atan2: bool,

    /// Allow METHOD and PROPERTY declarations in a PROGRAM, between its
    /// variable blocks and its body. Not part of IEC 61131-3. Needs
    /// `--allow-fb-inheritance` as well, which recognizes METHOD and
    /// PROPERTY at all.
    #[arg(long)]
    allow_program_methods: bool,

    /// Allow the unary plus operator (`+x`), which yields its numeric
    /// operand unchanged. This is a dialect extension not part of the IEC
    /// 61131-3 standard.
    #[arg(long)]
    allow_unary_plus: bool,

    /// Allow calling a function as a statement, which discards its result
    /// (`F(x);`). This is a dialect extension not part of IEC 61131-3
    /// Edition 2.
    #[arg(long)]
    allow_function_call_statement: bool,

    /// Allow `UNION ... END_UNION` type declarations, whose members share
    /// storage. This is a dialect extension not part of the IEC 61131-3
    /// standard.
    #[arg(long)]
    allow_union: bool,

    /// Allow a function declared without a return type, which returns no
    /// value and is called only as a statement (`FUNCTION F` followed
    /// directly by its variables). This is a dialect extension not part of
    /// IEC 61131-3 Edition 2.
    #[arg(long)]
    allow_function_without_return_type: bool,

    /// Allow a subrange spelled in place as the element type of an array
    /// (e.g. `ARRAY[1..3] OF UINT(1..10)`). This is a dialect extension not
    /// part of IEC 61131-3, which names the element type.
    #[arg(long)]
    allow_array_subrange_element: bool,
    /// Allow the BIT data type, a one-bit Boolean for structure and function
    /// block members. This is a dialect extension not part of IEC 61131-3.
    #[arg(long)]
    allow_bit_type: bool,
    /// Allow calling an element of an array of function block instances
    /// (e.g. `timers[i](IN := TRUE)`). This is a dialect extension not part
    /// of IEC 61131-3, which calls an instance by its name alone.
    #[arg(long)]
    allow_array_element_fb_call: bool,
    /// Allow a function block instance declared in a function's `VAR` or
    /// `VAR_TEMP`, which starts again on every call of the function, and
    /// calls of it. A `VAR_TEMP` instance also needs
    /// `--allow-var-temp-fb-instances`. This is a dialect extension not part
    /// of IEC 61131-3, where a function declares no instance.
    #[arg(long)]
    allow_function_fb_instances: bool,

    /// Allow a subrange spelled in place as the return type of a function,
    /// method or property (`METHOD M : UINT(0..100)`). This is a dialect
    /// extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_subrange_return_type: bool,

    /// Allow a `VAR_IN_OUT CONSTANT` block, whose parameters are passed like
    /// `VAR_IN_OUT` parameters but may only be read. This is a dialect
    /// extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_in_out_constant: bool,

    /// Allow a general (non-constant) expression as the value in a
    /// structured/call-style initializer's `name := value` pairs (e.g.
    /// `tonDelta : TON := (PT := pDevice^.Delta);`). This is a dialect
    /// extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_struct_initializer_expressions: bool,

    /// Allow IEC 61131-3:2013 object-oriented syntax: EXTENDS/IMPLEMENTS/
    /// ABSTRACT on FUNCTION_BLOCK declarations, INTERFACE declarations,
    /// METHOD and PROPERTY declarations, and THIS/SUPER. Enabled by
    /// `--dialect=iec61131-3-ed3` and by the vendor dialects.
    #[arg(long)]
    allow_fb_inheritance: bool,

    /// Allow explicit per-member values in an enumeration declaration (e.g.
    /// `(Deutsch := 1, English := 2)`). Standardized in IEC 61131-3:2013, so
    /// not part of Edition 2.
    #[arg(long)]
    allow_enum_explicit_values: bool,

    /// Allow the base-type suffix on an enumeration declaration (e.g.
    /// `(A, B) WORD`), naming the elementary type the members are stored in.
    /// This is a dialect extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_enum_base_type: bool,

    /// Allow the CONTINUE statement, which goes on with the next iteration
    /// of the innermost loop. Standardized in IEC 61131-3:2013, so not part
    /// of Edition 2.
    #[arg(long)]
    allow_continue: bool,

    /// Allow the keywords ON, STEP, R_EDGE, F_EDGE, EN and ENO as names of
    /// variables and enumeration members (e.g. `(Off, On)`). IEC 61131-3
    /// reserves its keywords, so this is a dialect extension. Without it, EN
    /// and ENO are names only as the enable input and output of a function
    /// or function block.
    #[arg(long)]
    allow_keywords_as_names: bool,

    /// What STRING_TO_<numeric> treats as convertible when the string has
    /// non-numeric characters. A behavior policy: the dialect selects an
    /// alternative and this flag replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_string_to_num_non_numeric: Option<ClapStringToNumNonNumeric>,

    /// What STRING_TO_<numeric> does when the string is not convertible. A
    /// behavior policy: the dialect selects an alternative and this flag
    /// replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_string_to_num_failure: Option<ClapStringToNumFailure>,

    /// Whether F_TRIG reports a falling edge on its first call when CLK is
    /// FALSE. A behavior policy: the dialect selects an alternative and this
    /// flag replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_f_trig_first_call: Option<ClapFTrigFirstCall>,

    /// What BCD_TO_INT does when a nibble of the bit string is above 9. A
    /// behavior policy: the dialect selects an alternative and this flag
    /// replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_bcd_invalid_digit: Option<ClapBcdInvalidDigit>,

    /// What INT_TO_BCD does when the value has more digits than the bit
    /// string holds. A behavior policy: the dialect selects an alternative
    /// and this flag replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_bcd_overflow: Option<ClapBcdOverflow>,
}

impl FileArgs {
    fn compiler_options(&self) -> CompilerOptions {
        let mut options = CompilerOptions::from_dialect(self.dialect.into());
        // A policy flag replaces the dialect's selection (unlike an
        // `--allow-*` flag, which can only enable).
        if let Some(policy) = self.policy_string_to_num_non_numeric {
            options.policy_string_to_num_non_numeric = policy.0;
        }
        if let Some(policy) = self.policy_string_to_num_failure {
            options.policy_string_to_num_failure = policy.0;
        }
        if let Some(policy) = self.policy_f_trig_first_call {
            options.policy_f_trig_first_call = policy.0;
        }
        if let Some(policy) = self.policy_bcd_invalid_digit {
            options.policy_bcd_invalid_digit = policy.0;
        }
        if let Some(policy) = self.policy_bcd_overflow {
            options.policy_bcd_overflow = policy.0;
        }
        // Individual flags override (can only enable, never disable).
        options.allow_missing_semicolon |= self.allow_missing_semicolon;
        options.allow_top_level_var_global |= self.allow_top_level_var_global;
        options.allow_constant_type_params |= self.allow_constant_type_params;
        options.allow_empty_var_blocks |= self.allow_empty_var_blocks;
        options.allow_time_as_function_name |= self.allow_time_as_function_name;
        options.allow_c_style_comments |= self.allow_c_style_comments;
        options.allow_long_time_types |= self.allow_long_time_types;
        options.allow_ref_to |= self.allow_ref_to;
        options.allow_reference_to |= self.allow_reference_to;
        options.allow_pointer_to |= self.allow_pointer_to;
        options.allow_adr |= self.allow_adr;
        options.allow_persistent_var |= self.allow_persistent_var;
        options.allow_ref_arithmetic |= self.allow_ref_arithmetic;
        options.allow_ref_stack_variables |= self.allow_ref_stack_variables;
        options.allow_ref_type_punning |= self.allow_ref_type_punning;
        options.allow_int_to_bool_initializer |= self.allow_int_to_bool_initializer;
        options.allow_sizeof |= self.allow_sizeof;
        options.allow_system_uptime_global |= self.allow_system_uptime_global;
        options.allow_cross_family_widening |= self.allow_cross_family_widening;
        options.allow_cross_family_conversion |= self.allow_cross_family_conversion;
        options.allow_untyped_int_to_bit_string |= self.allow_untyped_int_to_bit_string;
        options.allow_bit_string_arithmetic |= self.allow_bit_string_arithmetic;
        options.allow_partial_access_syntax |= self.allow_partial_access_syntax;
        options.allow_pragmas |= self.allow_pragmas;
        options.allow_short_circuit_operators |= self.allow_short_circuit_operators;
        options.allow_mixed_located_var_declarations |= self.allow_mixed_located_var_declarations;
        options.allow_constant_initializer_expressions |=
            self.allow_constant_initializer_expressions;
        options.allow_radix_case_labels |= self.allow_radix_case_labels;
        options.allow_paren_string_length |= self.allow_paren_string_length;
        options.allow_radix_subrange_bounds |= self.allow_radix_subrange_bounds;
        options.allow_conditional_return |= self.allow_conditional_return;
        options.allow_pou_header_semicolon |= self.allow_pou_header_semicolon;
        options.allow_omitted_call_argument |= self.allow_omitted_call_argument;
        options.allow_trailing_call_comma |= self.allow_trailing_call_comma;
        options.allow_positional_prefix_call |= self.allow_positional_prefix_call;
        options.allow_dotted_enum_value |= self.allow_dotted_enum_value;
        options.allow_extensible_concat |= self.allow_extensible_concat;
        options.allow_extensible_compare |= self.allow_extensible_compare;
        options.allow_qualified_names |= self.allow_qualified_names;
        options.allow_var_temp_fb_instances |= self.allow_var_temp_fb_instances;
        options.allow_int_counter_names |= self.allow_int_counter_names;
        options.allow_atan2 |= self.allow_atan2;
        options.allow_program_methods |= self.allow_program_methods;
        options.allow_unary_plus |= self.allow_unary_plus;
        options.allow_function_call_statement |= self.allow_function_call_statement;
        options.allow_union |= self.allow_union;
        options.allow_function_without_return_type |= self.allow_function_without_return_type;
        options.allow_array_subrange_element |= self.allow_array_subrange_element;
        options.allow_subrange_return_type |= self.allow_subrange_return_type;
        options.allow_in_out_constant |= self.allow_in_out_constant;
        options.allow_bit_type |= self.allow_bit_type;
        options.allow_array_element_fb_call |= self.allow_array_element_fb_call;
        options.allow_function_fb_instances |= self.allow_function_fb_instances;
        options.allow_struct_initializer_expressions |= self.allow_struct_initializer_expressions;
        options.allow_fb_inheritance |= self.allow_fb_inheritance;
        options.allow_enum_explicit_values |= self.allow_enum_explicit_values;
        options.allow_enum_base_type |= self.allow_enum_base_type;
        options.allow_continue |= self.allow_continue;
        options.allow_var_inst |= self.allow_var_inst;
        options.allow_var_stat |= self.allow_var_stat;
        options.allow_keywords_as_names |= self.allow_keywords_as_names;
        options
    }
}

#[derive(clap::Subcommand, Debug)]
enum Action {
    /// The check action checks a file (or set of files) for syntax and semantic correctness.
    ///
    /// When multiple files specified, then the files are checked as a single
    /// compilation unit (essentially by combining the files) for analysis.
    Check {
        #[command(flatten)]
        file_args: FileArgs,

        /// Activate a compatibility library by name (repeatable), e.g.
        /// `--library Tc2_System`. Activation injects the library's declarations
        /// (such as the TwinCAT `PI` constant) so they resolve under their
        /// exact vendor names. Use for source that has no project context; a
        /// discovered project file activates its referenced libraries
        /// automatically.
        #[arg(long = "library")]
        libraries: Vec<LibraryName>,

        /// Ignore a library the project file references, by its exact name
        /// (repeatable), e.g. `--ignore-library Tc3_Module`. The reference
        /// activates nothing and reports no P6011. Use only for a library the
        /// project uses nothing from. Does not affect `--library`.
        #[arg(long = "ignore-library")]
        ignored_libraries: Vec<LibraryName>,
    },
    /// Compiles source files into a bytecode container (.iplc) file.
    ///
    /// When multiple files are specified, then the files are compiled as a single
    /// compilation unit (essentially by combining the files).
    Compile {
        #[command(flatten)]
        file_args: FileArgs,

        /// Output file path for the compiled bytecode container (.iplc).
        #[arg(short, long)]
        output: PathBuf,

        /// Activate a compatibility library by name (repeatable), e.g.
        /// `--library Tc2_System`. See `check --library`.
        #[arg(long = "library")]
        libraries: Vec<LibraryName>,

        /// Ignore a library the project file references, by its exact name
        /// (repeatable). See `check --ignore-library`.
        #[arg(long = "ignore-library")]
        ignored_libraries: Vec<LibraryName>,
    },
    /// The echo action reads (parses) the libraries and writes the context to the
    /// standard output.
    ///
    /// The echo acton is primarily for diagnostics to understand the internal
    /// structure of the parsed files.
    Echo {
        #[command(flatten)]
        file_args: FileArgs,

        /// Analyze the files and write the analyzed program, with a comment
        /// after each expression giving the type the analyzer recorded for
        /// it, such as `count (* INT *)` or `total (* DINT -> LINT *)` for
        /// an implicit conversion.
        #[arg(long)]
        types: bool,

        /// Activate a compatibility library by name (repeatable) for the
        /// analysis `--types` runs. See `check --library`.
        #[arg(long = "library", requires = "types")]
        libraries: Vec<LibraryName>,
    },
    /// The tokenize action checks a file if it can be tokenized with all content
    /// matching a token.
    ///
    /// The tokenize acton is primarily for diagnostics to understand the internal
    /// structure of the parsed files.
    Tokenize {
        #[command(flatten)]
        file_args: FileArgs,
    },
    /// Run in Language Server Protocol mode to integrate with development tools.
    Lsp {
        #[arg(long)]
        stdio: bool,
    },
    /// Show available dialects and which features each enables.
    Dialects,
    /// Prints the version number of the compiler.
    Version,
}

pub fn main() -> Result<(), String> {
    // The Err variant is a String so that the command line shows a nice message.
    let args = Args::parse();

    logger::configure(args.verbose, args.log_file)?;

    match args.action {
        Action::Lsp { stdio: _ } => lsp::start(),
        Action::Check {
            file_args,
            libraries,
            ignored_libraries,
        } => cli::check(
            &file_args.files,
            file_args.compiler_options(),
            &libraries,
            &ignored_libraries,
            false,
        ),
        Action::Compile {
            file_args,
            output,
            libraries,
            ignored_libraries,
        } => cli::compile(
            &file_args.files,
            &output,
            file_args.compiler_options(),
            &libraries,
            &ignored_libraries,
            false,
        ),
        Action::Echo {
            file_args,
            types: true,
            libraries,
        } => cli::echo_types(
            &file_args.files,
            file_args.compiler_options(),
            &libraries,
            false,
        ),
        Action::Echo { file_args, .. } => {
            cli::echo(&file_args.files, file_args.compiler_options(), false)
        }
        Action::Tokenize { file_args } => {
            cli::tokenize(&file_args.files, file_args.compiler_options(), false)
        }
        Action::Dialects => {
            print!("{}", describe_dialects());
            Ok(())
        }
        Action::Version => {
            println!("ironplcc version {VERSION}");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::ValueEnum;

    #[test]
    fn clap_dialect_value_variants_when_compared_then_matches_dialect_all() {
        let clap_variants: Vec<Dialect> =
            ClapDialect::value_variants().iter().map(|c| c.0).collect();
        assert_eq!(clap_variants.as_slice(), Dialect::ALL);
    }

    /// Guards the hand-maintained `FileArgs` flag list against drifting out of
    /// sync with the compiler's `FEATURE_DESCRIPTORS`: every dialect flag must be
    /// reachable via its `--allow-*` CLI form and wired through to
    /// `CompilerOptions`. clap needs a static field per arg, so the list cannot
    /// be derived — but this test makes an omission fail CI instead of shipping.
    #[test]
    fn file_args_when_each_dialect_flag_cli_form_passed_then_option_enabled() {
        #[derive(Parser)]
        struct TestCli {
            #[command(flatten)]
            file_args: FileArgs,
        }

        for fd in CompilerOptions::FEATURE_DESCRIPTORS {
            let cli = TestCli::try_parse_from(["ironplcc", fd.cli_flag]).unwrap_or_else(|e| {
                panic!(
                    "CLI does not accept `{}` (for CompilerOptions.{}): {e}",
                    fd.cli_flag, fd.option_key
                )
            });
            let options = cli.file_args.compiler_options();
            assert_eq!(
                options.get_flag_by_key(fd.option_key),
                Some(true),
                "`{}` parsed but did not enable CompilerOptions.{}",
                fd.cli_flag,
                fd.option_key
            );
        }
    }

    /// Guards the hand-maintained `FileArgs` policy list the same way: every
    /// behavior policy must be settable to each of its alternatives via its
    /// `--policy-*` CLI form, and a policy flag replaces the dialect's own
    /// selection rather than merely enabling.
    #[test]
    fn file_args_when_each_policy_alternative_passed_then_option_selected() {
        #[derive(Parser)]
        struct TestCli {
            #[command(flatten)]
            file_args: FileArgs,
        }

        for pd in CompilerOptions::POLICY_DESCRIPTORS {
            for alt in pd.alternatives {
                // `--dialect codesys` selects a non-default alternative for
                // every policy, so the flag is proven to replace it.
                let cli =
                    TestCli::try_parse_from(["ironplcc", "--dialect", "codesys", pd.cli_flag, alt])
                        .unwrap_or_else(|e| {
                            panic!(
                                "CLI does not accept `{} {alt}` (for CompilerOptions.{}): {e}",
                                pd.cli_flag, pd.option_key
                            )
                        });
                let options = cli.file_args.compiler_options();
                assert_eq!(
                    options.get_policy_by_key(pd.option_key),
                    Some(*alt),
                    "`{} {alt}` parsed but did not select it for CompilerOptions.{}",
                    pd.cli_flag,
                    pd.option_key
                );
            }
        }
    }

    #[test]
    fn file_args_when_no_policy_flag_then_dialect_selection_kept() {
        #[derive(Parser)]
        struct TestCli {
            #[command(flatten)]
            file_args: FileArgs,
        }
        let cli = TestCli::try_parse_from(["ironplcc", "--dialect", "twincat"]).unwrap();
        let options = cli.file_args.compiler_options();
        assert_eq!(
            options.policy_string_to_num_non_numeric,
            StringToNumNonNumeric::IgnoreTrailing
        );
        assert_eq!(
            options.policy_string_to_num_failure,
            StringToNumFailure::Zero
        );
    }

    #[test]
    fn file_args_when_unknown_policy_alternative_then_rejected() {
        #[derive(Parser)]
        struct TestCli {
            #[command(flatten)]
            file_args: FileArgs,
        }
        let result =
            TestCli::try_parse_from(["ironplcc", "--policy-string-to-num-failure", "wrap"]);
        assert!(result.is_err());
    }

    /// Guards the hand-maintained VS Code `ironplc.dialect` settings schema
    /// against drifting out of sync with `Dialect::ALL`. JSON cannot read the
    /// Rust enum, so this test parses `integrations/vscode/package.json` and
    /// compares its dialect picker back to the source of truth: the `enum`
    /// array must match the `cli_name()` list in order, the three parallel
    /// label/description arrays must stay index-aligned (same length), and
    /// every dialect must be mentioned in the `markdownDescription`. Adding a
    /// `Dialect` variant without updating the extension fails here.
    #[test]
    fn vscode_dialect_setting_when_compared_then_matches_dialect_all() {
        let package_json_path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../integrations/vscode/package.json"
        );
        let text = std::fs::read_to_string(package_json_path).unwrap_or_else(|e| {
            panic!("failed to read {package_json_path}: {e}");
        });
        let package: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| {
            panic!("failed to parse {package_json_path} as JSON: {e}");
        });

        let dialect = &package["contributes"]["configuration"]["properties"]["ironplc.dialect"];
        assert!(
            dialect.is_object(),
            "ironplc.dialect setting not found in {package_json_path}"
        );

        let expected_names: Vec<&str> = Dialect::ALL.iter().map(|d| d.cli_name()).collect();

        // The `enum` array must list exactly the dialect cli_names, in order.
        let enum_values: Vec<&str> = dialect["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(
            enum_values, expected_names,
            "ironplc.dialect.enum in package.json does not match Dialect::ALL cli_names"
        );

        // The parallel label/description arrays must stay index-aligned with
        // `enum`, so a new dialect cannot leave one array short.
        for key in ["enumItemLabels", "enumDescriptions"] {
            let len = dialect[key]
                .as_array()
                .unwrap_or_else(|| panic!("ironplc.dialect.{key} must be an array"))
                .len();
            assert_eq!(
                len,
                expected_names.len(),
                "ironplc.dialect.{key} has {len} entries but there are {} dialects",
                expected_names.len()
            );
        }

        // The prose description must mention every dialect by cli_name.
        let markdown = dialect["markdownDescription"].as_str().unwrap();
        for name in &expected_names {
            assert!(
                markdown.contains(name),
                "ironplc.dialect.markdownDescription does not mention `{name}`"
            );
        }
    }
}
