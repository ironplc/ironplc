use std::path::PathBuf;

use clap::Parser;

use ironplc_cli::cli;
use ironplc_cli::logger;
use ironplc_cli::lsp;
use ironplc_parser::options::{
    describe_dialects, describe_profiles, BaseSetName, BcdInvalidDigit, BcdOverflow,
    BehaviorPolicy, CompilerOptions, Dialect, EnEno, FTrigFirstCall, LibraryGlobalConflict,
    LtimeStorage, Profile, ShrNegative, StringToNumFailure, StringToNumNonNumeric, TimeStorage,
};
use ironplc_sources::configuration::Configuration;
use ironplc_sources::discovery::select_profile;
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
            ClapDialect(Dialect::Oip),
        ]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        Some(clap::builder::PossibleValue::new(self.0.cli_name()).help(self.0.description()))
    }
}

/// Newtype around [`Profile`] used only as a `clap::ValueEnum` adapter, for
/// the same orphan-rule reason as [`ClapDialect`].
#[derive(Clone, Copy, Debug)]
struct ClapProfile(Profile);

impl clap::ValueEnum for ClapProfile {
    fn value_variants<'a>() -> &'a [Self] {
        static VARIANTS: std::sync::OnceLock<Vec<ClapProfile>> = std::sync::OnceLock::new();
        VARIANTS.get_or_init(|| Profile::ALL.iter().map(|p| ClapProfile(*p)).collect())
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
clap_policy!(ClapEnEno, EnEno);
clap_policy!(ClapShrNegative, ShrNegative);
clap_policy!(ClapLibraryGlobalConflict, LibraryGlobalConflict);
clap_policy!(ClapLtimeStorage, LtimeStorage);
clap_policy!(ClapTimeStorage, TimeStorage);

/// Shared arguments for commands that operate on source files.
#[derive(clap::Args, Debug)]
struct FileArgs {
    /// Files to include. Directory names can be given to
    /// add all files in the given directory.
    files: Vec<PathBuf>,

    /// Select the target: its language dialect, behavior policies and base
    /// set. Defaults to what the project's ironplc.toml names, then to twincat
    /// for a TwinCAT project (.sln or .plcproj), and otherwise to
    /// iec61131-3-ed2. --dialect, --allow-*, --policy-* and --base-set then
    /// change what it selected.
    #[arg(long)]
    profile: Option<ClapProfile>,

    /// Replace the profile's language dialect: its edition and extensions.
    /// The profile's behavior policies and base set stay. Individual
    /// --allow-* flags can override the dialect's defaults.
    #[arg(long)]
    dialect: Option<ClapDialect>,

    /// Select the base set: the standard functions and function blocks the
    /// compilation has with no library reference. Replaces the base set
    /// --profile selected.
    #[arg(long, value_parser = |s: &str| s.parse::<BaseSetName>())]
    base_set: Option<BaseSetName>,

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

    /// Allow a reference to a variable of another type that is stored the same way
    /// (type punning). Required for OSCAT patterns like interpreting REAL bits as
    /// DWORD via REF(real_var) into a REF_TO DWORD.
    #[arg(long)]
    allow_ref_type_punning: bool,

    /// Allow SIZEOF() operator that returns the size in bytes of a variable or type.
    /// This is an extension supported by CODESYS, TwinCAT, and RuSTy.
    #[arg(long)]
    allow_sizeof: bool,

    /// Expose __SYSTEM_UP_TIME (TIME) and __SYSTEM_UP_LTIME (LTIME) as implicit
    /// VAR_GLOBALs containing the VM's monotonic uptime in milliseconds.
    #[arg(long)]
    allow_system_uptime_global: bool,

    /// Expose __SYSTEM_TIME_OF_DAY (TIME_OF_DAY) as an implicit VAR_GLOBAL
    /// containing the time since midnight, UTC.
    #[arg(long)]
    allow_system_time_of_day_global: bool,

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

    /// Allow a value of any integer or bit-string type to be assigned or
    /// passed where another one is expected (e.g. DINT to INT, or DINT to
    /// UDINT). A value the target cannot hold keeps its low bits and is not
    /// reported. No profile enables this. This is an extension.
    #[arg(long)]
    allow_implicit_integer_conversion: bool,

    /// Allow an LREAL value to be assigned or passed where a REAL is
    /// expected. The value is rounded to the nearest REAL, and one beyond the
    /// range of REAL becomes infinity. Neither is reported. No profile enables
    /// this. This is an extension.
    #[arg(long)]
    allow_implicit_real_narrowing: bool,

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

    /// Allow an integer as the value `SHL`, `SHR`, `ROL` and `ROR` shift
    /// (e.g. `SHR(i, 1)` on an INT). `--policy-shr-negative` says what `SHR`
    /// of a negative integer does. This is an extension.
    #[arg(long)]
    allow_integer_bit_shift: bool,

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

    /// Allow an incomplete address on an element of a structure, such as
    /// `STRUCT start AT %I* : BOOL; END_STRUCT`.
    /// This is an extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_structure_member_address: bool,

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

    /// Allow an integer written with its type as a `CASE` label or a bound of
    /// one, such as `INT#5:` or `INT#5..INT#7:`.
    /// This is an extension not part of IEC 61131-3:2003, which takes a plain
    /// integer.
    #[arg(long)]
    allow_typed_case_labels: bool,

    /// Allow a BYTE, WORD, DWORD or LWORD as the selector of a CASE
    /// statement. This is an extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_bit_string_case_selector: bool,

    /// Allow the STRING(n)/WSTRING(n) parenthesis length delimiter in addition
    /// to the standard STRING[n]/WSTRING[n] brackets. This is a dialect
    /// extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_paren_string_length: bool,

    /// Allow a constant expression as the length of a string, such as
    /// `STRING[MAX_LEN * 2]`.
    /// This is an extension not part of the IEC 61131-3 standard, which takes
    /// an integer literal.
    #[arg(long)]
    allow_string_length_expression: bool,

    /// Allow hex/binary/octal literals (e.g. 16#FF, 2#1010) as the bounds
    /// of a subrange type or an array dimension. This is an extension not
    /// part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_radix_subrange_bounds: bool,

    /// Allow an integer written with its type as the default of a subrange,
    /// such as `INT(1..5) := INT#3`.
    /// This is an extension not part of the IEC 61131-3 standard, which takes
    /// a plain integer.
    #[arg(long)]
    allow_typed_subrange_default: bool,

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

    /// Allow a call that passes its first inputs by name, in declaration
    /// order, and the rest by position, as in `FIND(STR1 := s, '.')`. This is
    /// an extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_positional_after_named_call: bool,

    /// Allow `Type.value` as the spelling of a qualified enumerated value,
    /// besides the standard `Type#value`. This is an extension not part of the
    /// IEC 61131-3 standard.
    #[arg(long)]
    allow_dotted_enum_value: bool,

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
    /// Allow an element of an array, with integer literal subscripts, as the
    /// control variable of a `FOR` loop (e.g. `FOR offset[1] := 0 TO 9 DO`).
    /// This is a dialect extension not part of IEC 61131-3, which counts
    /// with a plain identifier.
    #[arg(long)]
    allow_array_element_for_control: bool,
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

    /// Allow a `VAR_INPUT CONSTANT` block, whose inputs take a value from the
    /// caller like other inputs but may only be read in the POU. This is a
    /// dialect extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_input_constant: bool,
    /// Allow a `VAR_IN_OUT` parameter to be a variable-length array
    /// (`ARRAY[*] OF INT`), which takes an array of any bounds, and declare
    /// `LOWER_BOUND` and `UPPER_BOUND`, which give those bounds. Standardized
    /// in IEC 61131-3:2013, so enabled by `--dialect=iec61131-3-ed3` as well
    /// as by the vendor dialects.
    #[arg(long)]
    allow_variable_length_arrays: bool,
    /// Allow a time-of-day or date-and-time literal that leaves out the
    /// seconds, such as `TOD#12:30` or `DT#2000-01-01-00:00`.
    /// This is an extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_time_of_day_without_seconds: bool,
    /// Allow the microsecond (`us`) and nanosecond (`ns`) units in a duration
    /// literal, such as `LTIME#1s5ms6us7ns`. Standardized in IEC 61131-3:2013,
    /// so enabled by `--dialect=iec61131-3-ed3` as well as by the vendor
    /// dialects.
    #[arg(long)]
    allow_sub_millisecond_units: bool,

    /// Allow a general (non-constant) expression as the value in a
    /// structured/call-style initializer's `name := value` pairs (e.g.
    /// `tonDelta : TON := (PT := pDevice^.Delta);`). This is a dialect
    /// extension not part of the IEC 61131-3 standard.
    #[arg(long)]
    allow_struct_initializer_expressions: bool,

    /// Allow IEC 61131-3:2013 object-oriented syntax: EXTENDS/IMPLEMENTS/
    /// ABSTRACT on FUNCTION_BLOCK declarations, INTERFACE declarations,
    /// METHOD declarations, and SUPER. Enabled by
    /// `--dialect=iec61131-3-ed3` and by the vendor dialects.
    #[arg(long)]
    allow_fb_inheritance: bool,

    /// Allow PROPERTY declarations, a value on a function block that runs a
    /// GET or SET accessor when it is read or written. Also needs
    /// `--allow-fb-inheritance`. Enabled by `--dialect=iec61131-3-ed3` and
    /// by the vendor dialects.
    #[arg(long)]
    allow_property: bool,

    /// Allow THIS as a pointer to the function block instance: `THIS^` to
    /// reach the instance, and `THIS` as a value. Also needs
    /// `--allow-fb-inheritance`. Enabled by `--dialect=iec61131-3-ed3` and
    /// by the vendor dialects.
    #[arg(long)]
    allow_this_pointer: bool,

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

    /// Allow the keyword AT as the name of a variable or enumeration member.
    /// No dialect enables this. IEC 61131-3 reserves its keywords, so this is
    /// an extension.
    #[arg(long)]
    allow_at_as_name: bool,

    /// What STRING_TO_<numeric> treats as convertible when the string has
    /// non-numeric characters. A behavior policy: the profile selects an
    /// alternative and this flag replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_string_to_num_non_numeric: Option<ClapStringToNumNonNumeric>,

    /// What STRING_TO_<numeric> does when the string is not convertible. A
    /// behavior policy: the profile selects an alternative and this flag
    /// replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_string_to_num_failure: Option<ClapStringToNumFailure>,

    /// Whether F_TRIG reports a falling edge on its first call when CLK is
    /// FALSE. A behavior policy: the profile selects an alternative and this
    /// flag replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_f_trig_first_call: Option<ClapFTrigFirstCall>,

    /// What BCD_TO_INT does when a nibble of the bit string is above 9. A
    /// behavior policy: the profile selects an alternative and this flag
    /// replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_bcd_invalid_digit: Option<ClapBcdInvalidDigit>,

    /// What INT_TO_BCD does when the value has more digits than the bit
    /// string holds. A behavior policy: the profile selects an alternative
    /// and this flag replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_bcd_overflow: Option<ClapBcdOverflow>,

    /// What SHR of a negative integer does. A behavior policy: the profile
    /// selects an alternative and this flag replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_shr_negative: Option<ClapShrNegative>,

    /// What a bare name means when the project and a library it references
    /// both declare a global variable of that name, one of them in a global
    /// variable list. A behavior policy: the profile selects an alternative
    /// and this flag replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_library_global_conflict: Option<ClapLibraryGlobalConflict>,

    /// Whether an LTIME, a 64-bit count of nanoseconds, is signed. A
    /// behavior policy: the profile selects an alternative and this flag
    /// replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_ltime_storage: Option<ClapLtimeStorage>,

    /// Whether a TIME, a 32-bit count of milliseconds, is signed. A behavior
    /// policy: the profile selects an alternative and this flag replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_time_storage: Option<ClapTimeStorage>,

    /// The most characters a STRING or WSTRING declared without a length
    /// holds, from 0 to 65535. A behavior policy: the profile selects a
    /// length (80 for rusty, codesys, twincat and oip, 254 for the IEC profiles)
    /// and this flag replaces it.
    #[arg(long, value_name = "LENGTH")]
    policy_default_string_length: Option<u16>,

    /// What an EN input and an ENO output that a function block declares
    /// do. A behavior policy: the profile selects an alternative and this
    /// flag replaces it.
    #[arg(long, value_name = "ALTERNATIVE")]
    policy_en_eno: Option<ClapEnEno>,
}

impl FileArgs {
    /// The options these arguments and the project's configuration file
    /// select. An argument replaces what the file names.
    fn compiler_options(&self, configuration: &Configuration) -> CompilerOptions {
        let selected = select_profile(
            self.profile.map(|profile| profile.0),
            configuration.selection.profile,
            &self.files,
        );
        let mut options =
            configuration.compiler_options(selected.profile, self.dialect.map(Dialect::from));
        if let Some(base_set) = self.base_set {
            options.base_set = base_set;
        }
        // A policy flag replaces the profile's selection (unlike an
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
        if let Some(policy) = self.policy_shr_negative {
            options.policy_shr_negative = policy.0;
        }
        if let Some(policy) = self.policy_library_global_conflict {
            options.policy_library_global_conflict = policy.0;
        }
        if let Some(policy) = self.policy_ltime_storage {
            options.policy_ltime_storage = policy.0;
        }
        if let Some(policy) = self.policy_time_storage {
            options.policy_time_storage = policy.0;
        }
        if let Some(length) = self.policy_default_string_length {
            options.policy_default_string_length = length;
        }
        if let Some(policy) = self.policy_en_eno {
            options.policy_en_eno = policy.0;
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
        options.allow_sizeof |= self.allow_sizeof;
        options.allow_system_uptime_global |= self.allow_system_uptime_global;
        options.allow_system_time_of_day_global |= self.allow_system_time_of_day_global;
        options.allow_cross_family_widening |= self.allow_cross_family_widening;
        options.allow_cross_family_conversion |= self.allow_cross_family_conversion;
        options.allow_implicit_integer_conversion |= self.allow_implicit_integer_conversion;
        options.allow_implicit_real_narrowing |= self.allow_implicit_real_narrowing;
        options.allow_untyped_int_to_bit_string |= self.allow_untyped_int_to_bit_string;
        options.allow_bit_string_arithmetic |= self.allow_bit_string_arithmetic;
        options.allow_integer_bit_shift |= self.allow_integer_bit_shift;
        options.allow_partial_access_syntax |= self.allow_partial_access_syntax;
        options.allow_pragmas |= self.allow_pragmas;
        options.allow_short_circuit_operators |= self.allow_short_circuit_operators;
        options.allow_mixed_located_var_declarations |= self.allow_mixed_located_var_declarations;
        options.allow_structure_member_address |= self.allow_structure_member_address;
        options.allow_constant_initializer_expressions |=
            self.allow_constant_initializer_expressions;
        options.allow_radix_case_labels |= self.allow_radix_case_labels;
        options.allow_typed_case_labels |= self.allow_typed_case_labels;
        options.allow_bit_string_case_selector |= self.allow_bit_string_case_selector;
        options.allow_paren_string_length |= self.allow_paren_string_length;
        options.allow_string_length_expression |= self.allow_string_length_expression;
        options.allow_radix_subrange_bounds |= self.allow_radix_subrange_bounds;
        options.allow_typed_subrange_default |= self.allow_typed_subrange_default;
        options.allow_conditional_return |= self.allow_conditional_return;
        options.allow_pou_header_semicolon |= self.allow_pou_header_semicolon;
        options.allow_omitted_call_argument |= self.allow_omitted_call_argument;
        options.allow_trailing_call_comma |= self.allow_trailing_call_comma;
        options.allow_positional_prefix_call |= self.allow_positional_prefix_call;
        options.allow_positional_after_named_call |= self.allow_positional_after_named_call;
        options.allow_dotted_enum_value |= self.allow_dotted_enum_value;
        options.allow_qualified_names |= self.allow_qualified_names;
        options.allow_var_temp_fb_instances |= self.allow_var_temp_fb_instances;
        options.allow_program_methods |= self.allow_program_methods;
        options.allow_unary_plus |= self.allow_unary_plus;
        options.allow_function_call_statement |= self.allow_function_call_statement;
        options.allow_union |= self.allow_union;
        options.allow_function_without_return_type |= self.allow_function_without_return_type;
        options.allow_array_subrange_element |= self.allow_array_subrange_element;
        options.allow_subrange_return_type |= self.allow_subrange_return_type;
        options.allow_in_out_constant |= self.allow_in_out_constant;
        options.allow_input_constant |= self.allow_input_constant;
        options.allow_variable_length_arrays |= self.allow_variable_length_arrays;
        options.allow_time_of_day_without_seconds |= self.allow_time_of_day_without_seconds;
        options.allow_sub_millisecond_units |= self.allow_sub_millisecond_units;
        options.allow_bit_type |= self.allow_bit_type;
        options.allow_array_element_fb_call |= self.allow_array_element_fb_call;
        options.allow_array_element_for_control |= self.allow_array_element_for_control;
        options.allow_function_fb_instances |= self.allow_function_fb_instances;
        options.allow_struct_initializer_expressions |= self.allow_struct_initializer_expressions;
        options.allow_fb_inheritance |= self.allow_fb_inheritance;
        options.allow_property |= self.allow_property;
        options.allow_this_pointer |= self.allow_this_pointer;
        options.allow_enum_explicit_values |= self.allow_enum_explicit_values;
        options.allow_enum_base_type |= self.allow_enum_base_type;
        options.allow_continue |= self.allow_continue;
        options.allow_var_inst |= self.allow_var_inst;
        options.allow_var_stat |= self.allow_var_stat;
        options.allow_keywords_as_names |= self.allow_keywords_as_names;
        options.allow_at_as_name |= self.allow_at_as_name;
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
        /// With `--output-format oip`, the module and its manifest are
        /// written beside it with the extensions .wasm and .json.
        #[arg(short, long)]
        output: PathBuf,

        /// What to write: a bytecode container (`iplc`), or a WebAssembly
        /// controller module and its manifest for the Open Industry Project
        /// simulator (`oip`, experimental).
        #[arg(long = "output-format", value_enum, default_value_t = cli::OutputFormat::Iplc)]
        output_format: cli::OutputFormat,

        /// With `--output-format oip`, the fuel the module gives each scan: a
        /// scan that spends it ends with V4010. Defaults to 250000.
        #[arg(long = "oip-fuel-per-scan", value_parser = clap::value_parser!(u64).range(1..))]
        oip_fuel_per_scan: Option<u64>,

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
    /// Show the profiles, the dialect and base set each selects, and the base sets.
    Profiles,
    /// Show the dialects and which features and behavior policies each selects.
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
        } => {
            let configuration = cli::configuration(&file_args.files)?;
            cli::check(
                &file_args.files,
                file_args.compiler_options(&configuration),
                &libraries,
                &configuration.ignored_libraries(ignored_libraries),
                false,
            )
        }
        Action::Compile {
            file_args,
            output,
            output_format,
            oip_fuel_per_scan,
            libraries,
            ignored_libraries,
        } => {
            let configuration = cli::configuration(&file_args.files)?;
            cli::compile(
                &file_args.files,
                &output,
                cli::OutputOptions {
                    format: output_format,
                    oip_fuel_per_scan,
                },
                file_args.compiler_options(&configuration),
                &libraries,
                &configuration.ignored_libraries(ignored_libraries),
                false,
            )
        }
        Action::Echo {
            file_args,
            types: true,
            libraries,
        } => {
            let configuration = cli::configuration(&file_args.files)?;
            cli::echo_types(
                &file_args.files,
                file_args.compiler_options(&configuration),
                &libraries,
                false,
            )
        }
        Action::Echo { file_args, .. } => {
            let configuration = cli::configuration(&file_args.files)?;
            cli::echo(
                &file_args.files,
                file_args.compiler_options(&configuration),
                false,
            )
        }
        Action::Tokenize { file_args } => {
            let configuration = cli::configuration(&file_args.files)?;
            cli::tokenize(
                &file_args.files,
                file_args.compiler_options(&configuration),
                false,
            )
        }
        Action::Profiles => {
            print!("{}", describe_profiles());
            Ok(())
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
#[path = "main_tests.rs"]
mod tests;
