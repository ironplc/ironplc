//! Options affecting compilation (parsing, analysis, and code generation).
//!
//! Use [`Profile`] to select a platform's preset, then optionally override
//! its dialect, individual flags, behavior policies and base set. Use the
//! [`define_compiler_options`] macro to declare dialect-extension fields and
//! policy fields, so that its invocation is the single place that maps
//! dialects to flags and profiles to policies.
//!
//! A flag enables one syntax extension; a behavior policy (ADR-0049) selects
//! one of several documented alternatives for an operation's runtime
//! behavior. Flags only ever enable, and a preset is a bundle of them; a
//! policy always has exactly one alternative selected, and a preset names the
//! one a real target uses.

use std::fmt;
use std::str::FromStr;

pub use ironplc_base_sets::{BaseSetName, ParseBaseSetNameError};

mod profile;
pub use ironplc_container::policy::{
    BcdInvalidDigit, BcdOverflow, BehaviorPolicy, EnEno, FTrigFirstCall, LibraryGlobalConflict,
    LtimeStorage, ShrNegative, StringToNumFailure, StringToNumNonNumeric, TimeStorage,
    UnknownAlternative,
};
pub use profile::{describe_profiles, ParseProfileError, Profile};

/// A named configuration preset that sets the IEC edition and
/// dialect-extension flags in one shot.
///
/// Individual `--allow-*` CLI flags can still override on top of a dialect.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// Strict IEC 61131-3:2003 (Edition 2).  No extensions.
    #[default]
    Iec61131_3Ed2,
    /// Strict IEC 61131-3:2013 (Edition 3).  No extensions.
    Iec61131_3Ed3,
    /// RuSTy-compatible dialect: Edition 2 base (so long-time keywords
    /// like `LDT` stay as identifiers) plus `REF_TO` support and all
    /// extensions enabled.
    Rusty,
    /// CODESYS-compatible dialect: Edition 2 base plus `REF_TO` support
    /// and the extensions that CODESYS accepts.  Does not bind the
    /// implicit `__SYSTEM_UP_TIME` globals, which are an IronPLC runtime
    /// convention rather than a CODESYS feature.
    Codesys,
    /// Beckhoff TwinCAT-compatible dialect: Edition 2 base plus the dialect
    /// extensions that TwinCAT accepts.  TwinCAT 3 is built on the CODESYS V3
    /// runtime, so this is close to [`Dialect::Codesys`], but does not enable
    /// the `REF_TO` / `REF()` / `NULL` reference extensions: TwinCAT spells
    /// references and pointers `REFERENCE TO` / `POINTER TO`, so enabling the
    /// CODESYS `REF_TO` syntax here would accept code TwinCAT itself rejects.
    /// Like CODESYS, it does not bind the implicit `__SYSTEM_UP_TIME` globals
    /// (an IronPLC runtime convention).
    TwinCat,
    /// Dialect of the Open Industry Project (OIP), a plant simulator with
    /// its own Structured Text engine: Edition 3 plus the forms OIP's
    /// documentation says it reads. Edition 3's `PROPERTY` and `THIS^`, which
    /// OIP refuses by name, are left out. This is the language a program is
    /// written in; it is independent of `--output-format oip`, which writes a
    /// module that OIP loads from a program of any dialect.
    Oip,
}

impl Dialect {
    /// All known dialect variants.
    pub const ALL: &[Dialect] = &[
        Dialect::Iec61131_3Ed2,
        Dialect::Iec61131_3Ed3,
        Dialect::Rusty,
        Dialect::Codesys,
        Dialect::TwinCat,
        Dialect::Oip,
    ];

    /// A short human-readable name suitable for display in UIs and tool output.
    pub fn display_name(&self) -> &'static str {
        match self {
            Dialect::Iec61131_3Ed2 => "IEC 61131-3 Ed. 2",
            Dialect::Iec61131_3Ed3 => "IEC 61131-3 Ed. 3",
            Dialect::Rusty => "RuSTy-compatible",
            Dialect::Codesys => "CODESYS-compatible",
            Dialect::TwinCat => "TwinCAT-compatible",
            Dialect::Oip => "Open Industry Project-compatible",
        }
    }

    /// A one-line description of what this dialect enables.
    pub fn description(&self) -> &'static str {
        match self {
            Dialect::Iec61131_3Ed2 => {
                "Strict IEC 61131-3:2003 (Edition 2). No extensions. [default]"
            }
            Dialect::Iec61131_3Ed3 => "Strict IEC 61131-3:2013 (Edition 3). No extensions.",
            Dialect::Rusty => {
                "RuSTy-compatible: Edition 2 base with REF_TO and the extensions RuSTy accepts."
            }
            Dialect::Codesys => {
                "CODESYS-compatible: Edition 2 base with REF_TO and CODESYS extensions."
            }
            Dialect::TwinCat => {
                "TwinCAT-compatible: Edition 2 base with the extensions TwinCAT accepts."
            }
            Dialect::Oip => {
                "Open Industry Project-compatible: Edition 3 base with the extensions OIP accepts. Experimental."
            }
        }
    }

    /// The CLI / LSP string form of this dialect (also produced by `Display`).
    pub fn cli_name(&self) -> &'static str {
        match self {
            Dialect::Iec61131_3Ed2 => "iec61131-3-ed2",
            Dialect::Iec61131_3Ed3 => "iec61131-3-ed3",
            Dialect::Rusty => "rusty",
            Dialect::Codesys => "codesys",
            Dialect::TwinCat => "twincat",
            Dialect::Oip => "oip",
        }
    }
}

impl fmt::Display for Dialect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `pad` rather than `write_str`: the latter bypasses the formatter's
        // width, so a `{:<20}` in a caller would silently do nothing.
        f.pad(self.cli_name())
    }
}

/// Parse a [`Dialect`] from its CLI / LSP string form (see [`fmt::Display`]).
impl FromStr for Dialect {
    type Err = ParseDialectError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        for dialect in Self::ALL {
            if dialect.to_string() == s {
                return Ok(*dialect);
            }
        }
        Err(ParseDialectError {
            input: s.to_string(),
        })
    }
}

/// Error returned by [`Dialect::from_str`] when no dialect matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDialectError {
    pub input: String,
}

impl fmt::Display for ParseDialectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown dialect: {}", self.input)
    }
}

impl std::error::Error for ParseDialectError {}

/// Metadata for a single dialect-extension feature flag.
pub struct FeatureDescriptor {
    /// The CLI flag name (e.g. `"--allow-c-style-comments"`).
    pub cli_flag: &'static str,
    /// The option key used in the MCP `options` object (e.g. `"allow_c_style_comments"`).
    /// Matches the corresponding [`CompilerOptions`] field name.
    pub option_key: &'static str,
    /// A short human-readable description.
    pub description: &'static str,
    /// Dialects that enable this feature by default.
    pub dialects: &'static [Dialect],
}

/// Metadata for a single behavior policy (ADR-0049).
///
/// A policy is not a flag: it selects one of several enumerated alternatives
/// rather than enabling a feature, so it has its own descriptor and its own
/// accessors ([`CompilerOptions::set_policy_by_key`],
/// [`CompilerOptions::get_policy_by_key`]).
pub struct PolicyDescriptor {
    /// The CLI flag name (e.g. `"--policy-string-to-num-failure"`).
    pub cli_flag: &'static str,
    /// The option key used in the MCP `options` object and, in lowerCamelCase,
    /// in the LSP `initializationOptions`. Matches the corresponding
    /// [`CompilerOptions`] field name.
    pub option_key: &'static str,
    /// A short human-readable description of what the policy governs.
    pub description: &'static str,
    /// The CLI name of every alternative, in encoding order.
    pub alternatives: &'static [&'static str],
    /// The CLI name of the alternative every strict dialect selects.
    pub default: &'static str,
}

/// Metadata for a behavior policy whose value is a length, which any
/// length a string can have (0 to 65535) may select, rather than one of
/// named alternatives. The default string length is the one such policy.
pub struct LengthPolicyDescriptor {
    /// The CLI flag name (`"--policy-default-string-length"`).
    pub cli_flag: &'static str,
    /// The option key used in the MCP `options` object and, in lowerCamelCase,
    /// in the LSP `initializationOptions`. Matches the corresponding
    /// [`CompilerOptions`] field name.
    pub option_key: &'static str,
    /// A short human-readable description of what the policy governs.
    pub description: &'static str,
}

impl CompilerOptions {
    /// The default string length: the most characters a `STRING` or
    /// `WSTRING` declared without a length holds. Each profile selects the
    /// length its target uses ([`Profile::default_string_length`]).
    pub const DEFAULT_STRING_LENGTH_POLICY: LengthPolicyDescriptor = LengthPolicyDescriptor {
        cli_flag: "--policy-default-string-length",
        option_key: "policy_default_string_length",
        description: "The most characters a STRING or WSTRING declared without a length holds",
    };

    /// The behavior policies that decide the storage of a temporal type,
    /// as [`TemporalStorage::of`](ironplc_dsl::temporal_storage::TemporalStorage::of)
    /// takes them (ADR-0087, ADR-0088).
    pub fn temporal_policies(&self) -> ironplc_dsl::temporal_storage::TemporalPolicies {
        ironplc_dsl::temporal_storage::TemporalPolicies {
            time_unsigned: self.policy_time_storage == TimeStorage::UnsignedMilliseconds,
            ltime_unsigned: self.policy_ltime_storage == LtimeStorage::UnsignedNanoseconds,
        }
    }
}

/// The outcome of [`CompilerOptions::set_policy_by_key`] when nothing was set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetPolicyError {
    /// The key names no behavior policy.
    UnknownKey,
    /// The key names a policy, but the value is not one of its alternatives.
    UnknownAlternative,
}

/// Declares [`CompilerOptions`] with a set of dialect-extension boolean flags
/// and a set of behavior policies.
///
/// Each flag carries a description string and a list of [`Dialect`] variants
/// that enable it. Each policy carries a description, its enum type, and the
/// alternative each non-default [`Profile`] selects (a profile not listed
/// keeps the policy's default). A dialect selects flags only: the policies
/// and the base set are the profile's (ADR-0075). The macro auto-generates
/// the struct, its `Default` impl, [`CompilerOptions::from_dialect`],
/// [`CompilerOptions::set_dialect`], [`CompilerOptions::FEATURE_DESCRIPTORS`],
/// and [`CompilerOptions::POLICY_DESCRIPTORS`], so this invocation is the single
/// place that maps dialects to flags and profiles to policies.
macro_rules! define_compiler_options {
    (
        $(
            $desc:literal,
            $cli_flag:literal,
            [$($dialect:ident),* $(,)?],
            $flag_field:ident
        ),* $(,)?
        policies {
            $(
                $policy_desc:literal,
                $policy_cli_flag:literal,
                $policy_type:ident,
                [$($policy_profile:ident => $policy_alt:ident),* $(,)?],
                $policy_field:ident
            ),* $(,)?
        }
    ) => {
        #[derive(Debug, Clone, Copy)]
        pub struct CompilerOptions {
            $(pub $flag_field: bool,)*
            $(pub $policy_field: $policy_type,)*
            /// The base set: which standard functions and function blocks
            /// the compilation has with no library reference (ADR-0074).
            pub base_set: BaseSetName,
            /// The most characters a `STRING` or `WSTRING` declared without
            /// a length holds: a behavior policy whose value is a length
            /// rather than one of named alternatives
            /// ([`CompilerOptions::DEFAULT_STRING_LENGTH_POLICY`]).
            pub policy_default_string_length: u16,
        }

        /// The options of the default profile, strict Edition 2: no flag,
        /// the default behavior policies and the default base set.
        impl Default for CompilerOptions {
            fn default() -> Self {
                Self::from_profile(Profile::default())
            }
        }

        impl CompilerOptions {
            /// Build a [`CompilerOptions`] from a [`Dialect`] preset: its
            /// flags, with every behavior policy at its default and the
            /// default base set. A dialect selects the language only; to
            /// compile for a platform, use [`CompilerOptions::from_profile`].
            ///
            /// Individual flags can be set to `true` afterwards to layer
            /// additional extensions on top of the dialect, and individual
            /// policies can be reassigned.
            pub fn from_dialect(dialect: Dialect) -> Self {
                let mut opts = Self {
                    $($flag_field: false,)*
                    $($policy_field: $policy_type::default(),)*
                    base_set: BaseSetName::default(),
                    policy_default_string_length: Profile::default().default_string_length(),
                };
                opts.set_dialect(dialect);
                opts
            }

            /// Replace the flags with the dialect's, leaving the behavior
            /// policies and the base set as they are.
            pub fn set_dialect(&mut self, dialect: Dialect) {
                $(
                    self.$flag_field = [$(Dialect::$dialect),*].contains(&dialect);
                )*
            }

            /// Select the behavior policies the profile selects, replacing
            /// every policy's alternative.
            pub(crate) fn select_profile_policies(&mut self, profile: Profile) {
                $(
                    self.$policy_field = $policy_type::default();
                    $(
                        if profile == Profile::$policy_profile {
                            self.$policy_field = $policy_type::$policy_alt;
                        }
                    )*
                )*
            }

            /// Metadata for every dialect-extension feature flag.
            pub const FEATURE_DESCRIPTORS: &[FeatureDescriptor] = &[
                $(
                    FeatureDescriptor {
                        cli_flag: $cli_flag,
                        option_key: stringify!($flag_field),
                        description: $desc,
                        dialects: &[$(Dialect::$dialect),*],
                    },
                )*
            ];

            /// Metadata for every behavior policy.
            pub const POLICY_DESCRIPTORS: &[PolicyDescriptor] = &[
                $(
                    PolicyDescriptor {
                        cli_flag: $policy_cli_flag,
                        option_key: stringify!($policy_field),
                        description: $policy_desc,
                        alternatives: <$policy_type as BehaviorPolicy>::NAMES,
                        // The first alternative is the default by the
                        // `BehaviorPolicy` contract.
                        default: <$policy_type as BehaviorPolicy>::NAMES[0],
                    },
                )*
            ];

            /// Select a behavior policy alternative by the policy's
            /// `option_key` (the field name from [`PolicyDescriptor`]) and
            /// the alternative's CLI name.
            pub fn set_policy_by_key(&mut self, key: &str, value: &str) -> Result<(), SetPolicyError> {
                match key {
                    $(
                        stringify!($policy_field) => {
                            let alt = <$policy_type as BehaviorPolicy>::from_cli_name(value)
                                .ok_or(SetPolicyError::UnknownAlternative)?;
                            self.$policy_field = alt;
                            Ok(())
                        }
                    )*
                    _ => Err(SetPolicyError::UnknownKey),
                }
            }

            /// The CLI name of the alternative currently selected for the
            /// policy with the given `option_key`, or `None` if the key names
            /// no policy.
            pub fn get_policy_by_key(&self, key: &str) -> Option<&'static str> {
                match key {
                    $(
                        stringify!($policy_field) => Some(self.$policy_field.cli_name()),
                    )*
                    _ => None,
                }
            }

            /// Set a dialect-extension feature flag by its `option_key` (the
            /// field name from [`FeatureDescriptor`]).
            ///
            /// Returns `true` if the key matched a known flag.
            pub fn set_flag_by_key(&mut self, key: &str, value: bool) -> bool {
                match key {
                    $(
                        stringify!($flag_field) => {
                            self.$flag_field = value;
                            true
                        }
                    )*
                    _ => false,
                }
            }

            /// Get a dialect-extension feature flag by its `option_key` (the
            /// field name from [`FeatureDescriptor`]).
            ///
            /// Returns `None` if the key does not match a known flag.
            pub fn get_flag_by_key(&self, key: &str) -> Option<bool> {
                match key {
                    $(
                        stringify!($flag_field) => Some(self.$flag_field),
                    )*
                    _ => None,
                }
            }
        }
    };
}

define_compiler_options! {
    "Allow C-style comments (// and /* */)",
    "--allow-c-style-comments",
    [Rusty, Codesys, TwinCat],
    allow_c_style_comments,

    "Allow missing semicolons after keyword statements like END_IF and END_STRUCT",
    "--allow-missing-semicolon",
    [Rusty, Codesys, TwinCat, Oip],
    allow_missing_semicolon,

    "Allow VAR_GLOBAL declarations at the top level outside CONFIGURATION",
    "--allow-top-level-var-global",
    [Rusty, Codesys, TwinCat, Oip],
    allow_top_level_var_global,

    "Allow constant references in type parameters (e.g. STRING[MY_CONST]) and constant expressions as array bounds",
    "--allow-constant-type-params",
    [Rusty, Codesys, TwinCat, Oip],
    allow_constant_type_params,

    "Allow empty variable blocks (VAR END_VAR)",
    "--allow-empty-var-blocks",
    [Rusty, Codesys, TwinCat],
    allow_empty_var_blocks,

    "Allow TIME as a function name (OSCAT compatibility)",
    "--allow-time-as-function-name",
    [Rusty, Codesys, TwinCat],
    allow_time_as_function_name,

    "Allow IEC 61131-3:2013 long-time-type keywords (LTIME, LDATE, LTOD, LDT)",
    "--allow-long-time-types",
    [Iec61131_3Ed3, Codesys, TwinCat, Oip],
    allow_long_time_types,

    "Allow REF_TO, REF(), and NULL (standardized in IEC 61131-3:2013)",
    "--allow-ref-to",
    [Rusty, Codesys, Iec61131_3Ed3, Oip],
    allow_ref_to,

    "Allow Beckhoff TwinCAT/CODESYS REFERENCE TO reference types and the REF= binding operator",
    "--allow-reference-to",
    [Codesys, TwinCat],
    allow_reference_to,

    "Allow POINTER TO pointer types with explicit dereference (^)",
    "--allow-pointer-to",
    [Codesys, TwinCat],
    allow_pointer_to,

    "Allow the ADR() address-of operator (returns a typed pointer to a variable)",
    "--allow-adr",
    [Codesys, TwinCat],
    allow_adr,

    "Allow the PERSISTENT variable qualifier, alone or combined with RETAIN",
    "--allow-persistent-var",
    [Codesys, TwinCat, Oip],
    allow_persistent_var,

    "Allow a VAR_INST section in a method, whose variables keep their values between calls",
    "--allow-var-inst",
    [Codesys, TwinCat],
    allow_var_inst,

    "Allow a VAR_STAT section in a function, function block or method, whose variables exist once and keep their values between calls",
    "--allow-var-stat",
    [Codesys, TwinCat],
    allow_var_stat,

    "Allow arithmetic (+, -) and ordering comparisons (<, >, <=, >=) on REF_TO types",
    "--allow-ref-arithmetic",
    [Rusty, Codesys],
    allow_ref_arithmetic,

    "Allow REF() on stack-allocated variables (VAR_TEMP, FUNCTION VAR_INPUT/VAR_OUTPUT)",
    "--allow-ref-stack-variables",
    [Rusty, Codesys, Oip],
    allow_ref_stack_variables,

    "Allow a reference to a variable of another type that is stored the same way (type punning)",
    "--allow-ref-type-punning",
    [Rusty, Codesys],
    allow_ref_type_punning,

    "Allow SIZEOF() operator (returns size in bytes of a variable or type)",
    "--allow-sizeof",
    [Rusty, Codesys, TwinCat],
    allow_sizeof,

    "Expose __SYSTEM_UP_TIME and __SYSTEM_UP_LTIME as implicit VAR_GLOBALs (runtime monotonic uptime)",
    "--allow-system-uptime-global",
    [Rusty],
    allow_system_uptime_global,

    "Expose __SYSTEM_TIME_OF_DAY as an implicit VAR_GLOBAL (runtime time since midnight, UTC)",
    "--allow-system-time-of-day-global",
    [Rusty],
    allow_system_time_of_day_global,

    "Allow implicit widening from a bit-string type to a strictly wider integer type (BYTE->INT)",
    "--allow-cross-family-widening",
    [Rusty, Codesys, TwinCat],
    allow_cross_family_widening,

    "Allow implicit conversion between a bit string and the unsigned integer of its width (WORD<->UINT), in both directions",
    "--allow-cross-family-conversion",
    [Rusty, Codesys, TwinCat],
    allow_cross_family_conversion,

    "Allow any integer or bit string where another integer or bit-string type is stored, keeping its low bits (DINT->INT)",
    "--allow-implicit-integer-conversion",
    [],
    allow_implicit_integer_conversion,

    "Allow an LREAL where a REAL is stored, rounding it to the nearest REAL",
    "--allow-implicit-real-narrowing",
    [],
    allow_implicit_real_narrowing,

    "Allow an integer whose width its context decides, such as TRUNC(r) or 16#0F + 1, where a bit-string type is expected (TRUNC(r) -> WORD)",
    "--allow-untyped-int-to-bit-string",
    [Rusty, Codesys, TwinCat],
    allow_untyped_int_to_bit_string,

    "Allow arithmetic on bit-string operands (BYTE + 1), treating a bit string as the unsigned integer of its width",
    "--allow-bit-string-arithmetic",
    [Rusty, Codesys, TwinCat],
    allow_bit_string_arithmetic,

    "Allow an integer as the value SHL, SHR, ROL and ROR shift (SHR(i, 1))",
    "--allow-integer-bit-shift",
    [Rusty, Codesys, TwinCat],
    allow_integer_bit_shift,

    "Allow IEC 61131-3:2013 partial-access bit syntax (.%Xn) as an alias for .n",
    "--allow-partial-access-syntax",
    [Rusty, Iec61131_3Ed3, Codesys, TwinCat, Oip],
    allow_partial_access_syntax,

    "Allow curly-brace pragmas ({attribute 'name'}) as opaque, skipped trivia",
    "--allow-pragmas",
    [Rusty, Codesys, TwinCat, Oip],
    allow_pragmas,

    "Allow the AND_THEN and OR_ELSE short-circuit boolean operators (Beckhoff/CODESYS extension)",
    "--allow-short-circuit-operators",
    [Rusty, Codesys, TwinCat],
    allow_short_circuit_operators,

    "Allow AT-located variables (e.g. AT%I*) mixed with plain variables in the same VAR/VAR_INPUT/VAR_OUTPUT block",
    "--allow-mixed-located-var-declarations",
    [Rusty, Codesys, TwinCat, Oip],
    allow_mixed_located_var_declarations,

    "Allow an incomplete address on an element of a structure, e.g. STRUCT start AT %I* : BOOL; END_STRUCT",
    "--allow-structure-member-address",
    [Rusty, TwinCat, Oip],
    allow_structure_member_address,

    "Allow constant expressions (not just bare literals) in VAR initializers, e.g. SCALE*4.0",
    "--allow-constant-initializer-expressions",
    [Rusty, Codesys, TwinCat, Oip],
    allow_constant_initializer_expressions,

    "Allow hex/binary/octal literals (16#D012, 2#1010) as CASE labels and as the bounds of a CASE subrange label",
    "--allow-radix-case-labels",
    [Rusty, Codesys, TwinCat],
    allow_radix_case_labels,

    "Allow an integer written with its type as a CASE label or a bound of one, e.g. INT#5: or INT#5..INT#7:",
    "--allow-typed-case-labels",
    [Rusty, Codesys, TwinCat, Oip],
    allow_typed_case_labels,

    "Allow a BYTE, WORD, DWORD or LWORD as the selector of a CASE statement",
    "--allow-bit-string-case-selector",
    [Codesys, TwinCat],
    allow_bit_string_case_selector,

    "Allow STRING(n)/WSTRING(n) parenthesis length delimiter in addition to the standard STRING[n]/WSTRING[n] brackets",
    "--allow-paren-string-length",
    [Rusty, Codesys, TwinCat, Oip],
    allow_paren_string_length,

    "Allow a constant expression as the length of a string, e.g. STRING[MAX_LEN * 2]",
    "--allow-string-length-expression",
    [Rusty, Oip],
    allow_string_length_expression,

    "Allow general (non-constant) expressions as struct/FB-instance initializer values, e.g. (PT := pDevice^.Delta)",
    "--allow-struct-initializer-expressions",
    [Rusty, Codesys, TwinCat],
    allow_struct_initializer_expressions,

    "Allow IEC 61131-3:2013 object-oriented syntax: EXTENDS/IMPLEMENTS/ABSTRACT on FUNCTION_BLOCK declarations, INTERFACE declarations, METHOD declarations, and SUPER",
    "--allow-fb-inheritance",
    [Rusty, Iec61131_3Ed3, Codesys, TwinCat, Oip],
    allow_fb_inheritance,

    "Allow PROPERTY declarations, a value on a function block that runs a GET or SET accessor when it is read or written (also needs --allow-fb-inheritance)",
    "--allow-property",
    [Rusty, Iec61131_3Ed3, Codesys, TwinCat],
    allow_property,

    "Allow THIS as a pointer to the function block instance: THIS^ to reach the instance, and THIS as a value (also needs --allow-fb-inheritance)",
    "--allow-this-pointer",
    [Rusty, Iec61131_3Ed3, Codesys, TwinCat],
    allow_this_pointer,

    "Allow explicit per-member values in an enumeration declaration, e.g. (Deutsch := 1, English := 2) (standardized in IEC 61131-3:2013)",
    "--allow-enum-explicit-values",
    [Rusty, Iec61131_3Ed3, Codesys, TwinCat, Oip],
    allow_enum_explicit_values,

    "Allow the CONTINUE statement, which goes on with the next iteration of the innermost loop (standardized in IEC 61131-3:2013)",
    "--allow-continue",
    [Rusty, Iec61131_3Ed3, Codesys, TwinCat, Oip],
    allow_continue,

    "Allow the base-type suffix on an enumeration declaration, e.g. (A, B) WORD, naming the elementary type the members are stored in",
    "--allow-enum-base-type",
    [Rusty, Codesys, TwinCat, Oip],
    allow_enum_base_type,

    "Allow the keywords ON, STEP, R_EDGE, F_EDGE, EN and ENO as names of variables and enumeration members",
    "--allow-keywords-as-names",
    [Rusty, Codesys, TwinCat, Oip],
    allow_keywords_as_names,

    "Allow the keyword AT as the name of a variable or enumeration member",
    "--allow-at-as-name",
    [Oip],
    allow_at_as_name,

    "Allow hex/binary/octal literals (16#FF, 2#1010) as the bounds of a subrange type or an array dimension",
    "--allow-radix-subrange-bounds",
    [Rusty, Codesys, TwinCat],
    allow_radix_subrange_bounds,

    "Allow an integer written with its type as the default of a subrange, e.g. INT(1..5) := INT#3",
    "--allow-typed-subrange-default",
    [Rusty, Codesys, TwinCat, Oip],
    allow_typed_subrange_default,

    "Allow RETURN(condition), a RETURN that happens only when the BOOL condition is TRUE",
    "--allow-conditional-return",
    [Codesys, TwinCat],
    allow_conditional_return,
    "Allow a semicolon after a PROGRAM, FUNCTION, FUNCTION_BLOCK or METHOD header, e.g. FUNCTION_BLOCK FB EXTENDS FB_Base;",
    "--allow-pou-header-semicolon",
    [TwinCat],
    allow_pou_header_semicolon,

    "Allow a call argument with no value (b :=, or Error=> ,), which is the same as leaving it out",
    "--allow-omitted-call-argument",
    [Codesys, TwinCat, Oip],
    allow_omitted_call_argument,

    "Allow a trailing comma before the closing parenthesis of a call's argument list",
    "--allow-trailing-call-comma",
    [Codesys, TwinCat],
    allow_trailing_call_comma,

    "Allow a call that passes its first inputs by position and the rest by name, e.g. F(x, P := 2.0)",
    "--allow-positional-prefix-call",
    [Codesys, TwinCat],
    allow_positional_prefix_call,

    "Allow a call that passes its first inputs by name, in declaration order, and the rest by position, e.g. FIND(STR1 := s, '.')",
    "--allow-positional-after-named-call",
    [TwinCat],
    allow_positional_after_named_call,

    "Allow Type.value as the spelling of a qualified enumerated value, besides Type#value",
    "--allow-dotted-enum-value",
    [Codesys, TwinCat, Oip],
    allow_dotted_enum_value,

    "Allow a library prefix on a type name (TcUnit.FB_TestSuite), a function call (Tc2_Math.LTRUNC(x)) or a global variable (Tc2_System.PI)",
    "--allow-qualified-names",
    [Codesys, TwinCat, Oip],
    allow_qualified_names,

    "Allow a function block instance declared in VAR_TEMP, which starts again on every execution of the POU that declares it",
    "--allow-var-temp-fb-instances",
    [Rusty, Codesys, TwinCat],
    allow_var_temp_fb_instances,

    "Allow METHOD and PROPERTY declarations in a PROGRAM, between its variable blocks and its body",
    "--allow-program-methods",
    [Rusty, Codesys, TwinCat],
    allow_program_methods,

    "Allow the unary plus operator (+x), which yields its numeric operand unchanged",
    "--allow-unary-plus",
    [Codesys, TwinCat],
    allow_unary_plus,

    "Allow calling a function as a statement, which discards its result: F(x);",
    "--allow-function-call-statement",
    [Codesys, TwinCat],
    allow_function_call_statement,

    "Allow UNION ... END_UNION type declarations, whose members share storage",
    "--allow-union",
    [Codesys, TwinCat],
    allow_union,

    "Allow a function declared without a return type, which returns no value and is called only as a statement: FUNCTION F VAR_INPUT ... END_VAR",
    "--allow-function-without-return-type",
    [Codesys, TwinCat],
    allow_function_without_return_type,

    "Allow a subrange spelled in place as the element type of an array, e.g. ARRAY[1..3] OF UINT(1..10)",
    "--allow-array-subrange-element",
    [Codesys, TwinCat],
    allow_array_subrange_element,

    "Allow a subrange spelled in place as the return type of a FUNCTION, METHOD or PROPERTY, e.g. METHOD M : UINT(0..100)",
    "--allow-subrange-return-type",
    [Codesys, TwinCat],
    allow_subrange_return_type,

    "Allow a VAR_IN_OUT CONSTANT block, whose parameters the POU may read but not write",
    "--allow-in-out-constant",
    [Codesys, TwinCat, Oip],
    allow_in_out_constant,

    "Allow a VAR_INPUT CONSTANT block, whose inputs the POU may read but not write",
    "--allow-input-constant",
    [Codesys, TwinCat, Oip],
    allow_input_constant,

    "Allow the BIT data type for structure and function block members (one-bit Boolean)",
    "--allow-bit-type",
    [Codesys, TwinCat],
    allow_bit_type,

    "Allow calling an element of an array of function block instances, e.g. timers[i](IN := TRUE, PT := T#1S)",
    "--allow-array-element-fb-call",
    [TwinCat, Oip],
    allow_array_element_fb_call,

    "Allow an element of an array, with literal subscripts, as the control variable of a FOR loop, e.g. FOR offset[1] := 0 TO 9 DO",
    "--allow-array-element-for-control",
    [TwinCat],
    allow_array_element_for_control,

    "Allow a function block instance declared in a function's VAR or VAR_TEMP, which starts again on every call of the function",
    "--allow-function-fb-instances",
    [TwinCat],
    allow_function_fb_instances,

    "Allow variable-length array parameters in VAR_IN_OUT, e.g. ARRAY[*] OF INT, and LOWER_BOUND and UPPER_BOUND",
    "--allow-variable-length-arrays",
    [Iec61131_3Ed3, Codesys, TwinCat, Oip],
    allow_variable_length_arrays,

    "Allow a time-of-day or date-and-time literal that leaves out the seconds, e.g. TOD#12:30 or DT#2000-01-01-00:00",
    "--allow-time-of-day-without-seconds",
    [Codesys, TwinCat],
    allow_time_of_day_without_seconds,

    "Allow the microsecond (us) and nanosecond (ns) units in a duration literal, e.g. LTIME#1s5ms6us7ns",
    "--allow-sub-millisecond-units",
    [Iec61131_3Ed3, Codesys, TwinCat, Oip],
    allow_sub_millisecond_units,

    policies {
        "What STRING_TO_<numeric> treats as convertible when the string has non-numeric characters",
        "--policy-string-to-num-non-numeric",
        StringToNumNonNumeric,
        [Codesys => IgnoreTrailing, TwinCat => IgnoreTrailing, Oip => IgnoreTrailing],
        policy_string_to_num_non_numeric,

        "What STRING_TO_<numeric> does when the string is not convertible",
        "--policy-string-to-num-failure",
        StringToNumFailure,
        [Rusty => Zero, Codesys => Zero, TwinCat => Zero, Oip => Zero],
        policy_string_to_num_failure,

        "Whether F_TRIG reports a falling edge on its first call when CLK is FALSE",
        "--policy-f-trig-first-call",
        FTrigFirstCall,
        [Rusty => NoEdge, Codesys => NoEdge, TwinCat => NoEdge, Oip => NoEdge],
        policy_f_trig_first_call,

        "What BCD_TO_INT does when a nibble of the bit string is above 9",
        "--policy-bcd-invalid-digit",
        BcdInvalidDigit,
        [Oip => Zero],
        policy_bcd_invalid_digit,

        "What INT_TO_BCD does when the value has more digits than the bit string holds",
        "--policy-bcd-overflow",
        BcdOverflow,
        [Oip => LowDigits],
        policy_bcd_overflow,

        "What an EN input and an ENO output that a function block declares do",
        "--policy-en-eno",
        EnEno,
        [Rusty => Ordinary, TwinCat => Ordinary],
        policy_en_eno,

        "What SHR of a negative integer does",
        "--policy-shr-negative",
        ShrNegative,
        [Rusty => SignFill, Codesys => SignFill, TwinCat => SignFill],
        policy_shr_negative,

        "What a bare name means when the project and a library it references both declare a global variable of that name",
        "--policy-library-global-conflict",
        LibraryGlobalConflict,
        [Codesys => ProjectFirst, TwinCat => ProjectFirst],
        policy_library_global_conflict,

        "Whether an LTIME, a 64-bit count of nanoseconds, is signed",
        "--policy-ltime-storage",
        LtimeStorage,
        [Rusty => UnsignedNanoseconds, Codesys => UnsignedNanoseconds, TwinCat => UnsignedNanoseconds],
        policy_ltime_storage,

        "Whether a TIME, a 32-bit count of milliseconds, is signed",
        "--policy-time-storage",
        TimeStorage,
        [Rusty => UnsignedMilliseconds, Codesys => UnsignedMilliseconds, TwinCat => UnsignedMilliseconds],
        policy_time_storage,
    }
}

/// Format a human-readable summary of all dialects and which features each
/// enables. Used by the `dialects` CLI subcommand. A dialect selects no
/// behavior policy: `describe_profiles` lists the policies.
pub fn describe_dialects() -> String {
    let mut out = String::from("Dialects (--dialect):\n");
    for dialect in Dialect::ALL {
        out.push_str(&format!("  {:<20} {}\n", dialect, dialect.description()));
    }

    for dialect in Dialect::ALL {
        out.push_str(&format!("\nFeatures enabled by \"{}\":\n", dialect));
        let features: Vec<&FeatureDescriptor> = CompilerOptions::FEATURE_DESCRIPTORS
            .iter()
            .filter(|f| f.dialects.contains(dialect))
            .collect();
        if features.is_empty() {
            out.push_str("  (none)\n");
        } else {
            for f in &features {
                out.push_str(&format!("  {:<34} {}\n", f.cli_flag, f.description));
            }
        }
    }

    out
}

#[cfg(test)]
mod tests;
