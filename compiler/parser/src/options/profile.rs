//! The profile: one selection of a real target's dialect, behavior policies
//! and base set (ADR-0075).
//!
//! A profile selects a dialect (whose preset is a bundle of `--allow-*`
//! flags), the behavior policies and a base set. A dialect selects flags
//! only. The other options then change what the profile selected, one axis
//! at a time ([`CompilerOptions::from_selection`]).
//!
//! A profile's name is its own: nothing promises that it matches the name of
//! the dialect it selects.

use std::fmt;
use std::str::FromStr;

use super::{BaseSetName, CompilerOptions, Dialect};

/// A real target: the dialect, the behavior policies and the base set a
/// compilation for it uses.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// Strict IEC 61131-3:2003 (Edition 2).
    #[default]
    Iec61131_3Ed2,
    /// Strict IEC 61131-3:2013 (Edition 3).
    Iec61131_3Ed3,
    /// RuSTy.
    Rusty,
    /// CODESYS.
    Codesys,
    /// Beckhoff TwinCAT 3.
    TwinCat,
    /// The Open Industry Project (OIP), a plant simulator with its own
    /// Structured Text engine, as documented at the commit the root
    /// `justfile` pins as `oip_commit`. Experimental.
    Oip,
}

impl Profile {
    /// Every profile.
    pub const ALL: &[Profile] = &[
        Profile::Iec61131_3Ed2,
        Profile::Iec61131_3Ed3,
        Profile::Rusty,
        Profile::Codesys,
        Profile::TwinCat,
        Profile::Oip,
    ];

    /// The dialect the profile selects.
    pub fn dialect(&self) -> Dialect {
        match self {
            Profile::Iec61131_3Ed2 => Dialect::Iec61131_3Ed2,
            Profile::Iec61131_3Ed3 => Dialect::Iec61131_3Ed3,
            Profile::Rusty => Dialect::Rusty,
            Profile::Codesys => Dialect::Codesys,
            Profile::TwinCat => Dialect::TwinCat,
            Profile::Oip => Dialect::Oip,
        }
    }

    /// The base set the profile selects.
    pub fn base_set(&self) -> BaseSetName {
        match self {
            Profile::Iec61131_3Ed2 => BaseSetName::Iec61131_3Ed2,
            Profile::Iec61131_3Ed3 => BaseSetName::Iec61131_3Ed3,
            Profile::Rusty => BaseSetName::Rusty,
            Profile::Codesys => BaseSetName::Codesys,
            Profile::TwinCat => BaseSetName::TwinCat,
            Profile::Oip => BaseSetName::Oip,
        }
    }

    /// The most characters a `STRING` or `WSTRING` declared without a length
    /// holds. IEC 61131-3 leaves the length to the implementer; the IEC
    /// profiles keep 254, and CODESYS, TwinCAT, RuSTy and OIP use 80.
    pub fn default_string_length(&self) -> u16 {
        match self {
            Profile::Iec61131_3Ed2 | Profile::Iec61131_3Ed3 => 254,
            Profile::Rusty | Profile::Codesys | Profile::TwinCat | Profile::Oip => 80,
        }
    }

    /// The name `--profile` takes (also produced by `Display`).
    pub fn cli_name(&self) -> &'static str {
        match self {
            Profile::Iec61131_3Ed2 => "iec61131-3-ed2",
            Profile::Iec61131_3Ed3 => "iec61131-3-ed3",
            Profile::Rusty => "rusty",
            Profile::Codesys => "codesys",
            Profile::TwinCat => "twincat",
            Profile::Oip => "oip",
        }
    }

    /// A short human-readable name suitable for display in UIs.
    pub fn display_name(&self) -> &'static str {
        match self {
            Profile::Iec61131_3Ed2 => "IEC 61131-3:2003 (Edition 2)",
            Profile::Iec61131_3Ed3 => "IEC 61131-3:2013 (Edition 3)",
            Profile::Rusty => "RuSTy",
            Profile::Codesys => "CODESYS",
            Profile::TwinCat => "Beckhoff TwinCAT 3",
            Profile::Oip => "Open Industry Project",
        }
    }

    /// A one-line description of the target the profile selects.
    pub fn description(&self) -> &'static str {
        match self {
            Profile::Iec61131_3Ed2 => "Strict IEC 61131-3:2003 (Edition 2). [default]",
            Profile::Iec61131_3Ed3 => "Strict IEC 61131-3:2013 (Edition 3).",
            Profile::Rusty => "RuSTy: its language, behavior and standard library.",
            Profile::Codesys => "CODESYS: its language, behavior and standard library.",
            Profile::TwinCat => "Beckhoff TwinCAT 3: its language, behavior and standard library.",
            Profile::Oip => {
                "Open Industry Project: its language, behavior and standard library. Experimental."
            }
        }
    }
}

/// Describes the profiles, with the dialect, base set and behavior policies
/// each selects, and the base sets, for `ironplcc profiles`.
pub fn describe_profiles() -> String {
    let mut out = String::from("Profiles (--profile):\n");
    for profile in Profile::ALL {
        let options = CompilerOptions::from_profile(*profile);
        out.push_str(&format!("  {:<20} {}\n", profile, profile.description()));
        out.push_str(&format!("  {:<20}   dialect  {}\n", "", profile.dialect()));
        out.push_str(&format!("  {:<20}   base set {}\n", "", options.base_set));
        for policy in CompilerOptions::POLICY_DESCRIPTORS {
            let selected = options.get_policy_by_key(policy.option_key).unwrap_or("?");
            out.push_str(&format!(
                "  {:<20}   {:<34} {}\n",
                "", policy.cli_flag, selected
            ));
        }
        out.push_str(&format!(
            "  {:<20}   {:<34} {}\n",
            "",
            CompilerOptions::DEFAULT_STRING_LENGTH_POLICY.cli_flag,
            options.policy_default_string_length
        ));
    }

    out.push_str("\nBase sets (--base-set):\n");
    for base_set in BaseSetName::ALL {
        out.push_str(&format!("  {:<20} {}\n", base_set, base_set.description()));
    }
    out.push_str(
        "\nA profile selects a dialect, behavior policies and a base set. --dialect,\n\
         --allow-*, --policy-* and --base-set change what it selects. Run\n\
         `ironplcc dialects` for what each dialect enables.\n",
    );
    out
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.cli_name())
    }
}

/// Parse a [`Profile`] from the name `--profile` takes. The comparison is
/// case-sensitive.
impl FromStr for Profile {
    type Err = ParseProfileError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Profile::ALL
            .iter()
            .find(|profile| profile.cli_name() == s)
            .copied()
            .ok_or_else(|| ParseProfileError {
                input: s.to_string(),
            })
    }
}

/// The error for a string that names no profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseProfileError {
    /// The string that named no profile.
    pub input: String,
}

impl fmt::Display for ParseProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = Profile::ALL.iter().map(|p| p.cli_name()).collect();
        write!(
            f,
            "unknown profile '{}'; the profiles are {}",
            self.input,
            names.join(", ")
        )
    }
}

impl std::error::Error for ParseProfileError {}

impl CompilerOptions {
    /// The options a [`Profile`] selects: its dialect's flags, its behavior
    /// policies and its base set.
    pub fn from_profile(profile: Profile) -> Self {
        let mut options = Self::from_dialect(profile.dialect());
        options.select_profile_policies(profile);
        options.policy_default_string_length = profile.default_string_length();
        options.base_set = profile.base_set();
        options
    }

    /// The options a surface selects with a profile and, optionally, a
    /// dialect: the profile first, then the dialect, which replaces only the
    /// flags. The caller then applies `--allow-*`, `--policy-*` and
    /// `--base-set`, which each change one selection.
    pub fn from_selection(profile: Profile, dialect: Option<Dialect>) -> Self {
        let mut options = Self::from_profile(profile);
        if let Some(dialect) = dialect {
            options.set_dialect(dialect);
        }
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::{BaseSetName, StringToNumNonNumeric};

    #[spec_test_macro::spec_test(REQ_BSD_parser_001)]
    fn compiler_options_default_when_built_then_iec61131_3_ed2_base_set() {
        assert_eq!(
            CompilerOptions::default().base_set,
            BaseSetName::Iec61131_3Ed2
        );
    }

    #[spec_test_macro::spec_test(REQ_BSD_parser_001)]
    fn from_profile_when_each_profile_then_selects_its_base_set() {
        let expected = [
            (Profile::Iec61131_3Ed2, BaseSetName::Iec61131_3Ed2),
            (Profile::Iec61131_3Ed3, BaseSetName::Iec61131_3Ed3),
            (Profile::Rusty, BaseSetName::Rusty),
            (Profile::Codesys, BaseSetName::Codesys),
            (Profile::TwinCat, BaseSetName::TwinCat),
            (Profile::Oip, BaseSetName::Oip),
        ];
        for (profile, base_set) in expected {
            assert_eq!(
                CompilerOptions::from_profile(profile).base_set,
                base_set,
                "{profile}"
            );
        }
    }

    #[test]
    fn from_profile_when_each_profile_then_has_its_dialects_flags() {
        for profile in Profile::ALL {
            let from_profile = CompilerOptions::from_profile(*profile);
            let from_dialect = CompilerOptions::from_dialect(profile.dialect());
            for fd in CompilerOptions::FEATURE_DESCRIPTORS {
                assert_eq!(
                    from_profile.get_flag_by_key(fd.option_key),
                    from_dialect.get_flag_by_key(fd.option_key),
                    "{profile}: {}",
                    fd.option_key
                );
            }
        }
    }

    #[test]
    fn from_selection_when_no_dialect_then_profile() {
        let options = CompilerOptions::from_selection(Profile::TwinCat, None);

        assert_eq!(options.base_set, BaseSetName::TwinCat);
        assert!(options.allow_pointer_to);
    }

    #[test]
    fn from_selection_when_dialect_then_dialect_replaces_only_flags() {
        let options =
            CompilerOptions::from_selection(Profile::TwinCat, Some(Dialect::Iec61131_3Ed2));

        assert!(!options.allow_pointer_to);
        assert_eq!(options.base_set, BaseSetName::TwinCat);
        assert_eq!(
            options.policy_string_to_num_non_numeric,
            StringToNumNonNumeric::IgnoreTrailing
        );
    }

    #[test]
    fn from_selection_when_dialect_without_profile_then_default_policies_and_base_set() {
        let options = CompilerOptions::from_selection(Profile::default(), Some(Dialect::TwinCat));

        assert!(options.allow_pointer_to);
        assert_eq!(options.base_set, BaseSetName::Iec61131_3Ed2);
        assert_eq!(
            options.policy_string_to_num_non_numeric,
            StringToNumNonNumeric::Reject
        );
    }

    #[test]
    fn profile_from_str_when_each_cli_name_then_round_trips() {
        for profile in Profile::ALL {
            assert_eq!(profile.to_string().parse::<Profile>(), Ok(*profile));
        }
    }

    #[test]
    fn profile_from_str_when_unknown_then_error_lists_profiles() {
        let error = "TwinCAT".parse::<Profile>().unwrap_err();

        assert_eq!(
            error.to_string(),
            "unknown profile 'TwinCAT'; the profiles are iec61131-3-ed2, \
             iec61131-3-ed3, rusty, codesys, twincat, oip"
        );
    }
}
