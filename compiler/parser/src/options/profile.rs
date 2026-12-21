//! The profile: one selection of a real target's dialect, behavior policies
//! and base set (ADR-0075).
//!
//! Each profile selects what the dialect of the same name selects: its
//! `--allow-*` flags, its behavior policies and its base set. The other
//! options then change what the profile selected, one axis at a time
//! ([`CompilerOptions::from_selection`]).

use std::fmt;
use std::str::FromStr;

use super::{CompilerOptions, Dialect};

/// A real target: the dialect, the behavior policies and the base set a
/// compilation for it uses. The profiles have the dialects' names.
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
}

impl Profile {
    /// Every profile.
    pub const ALL: &[Profile] = &[
        Profile::Iec61131_3Ed2,
        Profile::Iec61131_3Ed3,
        Profile::Rusty,
        Profile::Codesys,
        Profile::TwinCat,
    ];

    /// The dialect the profile selects, which has the profile's name.
    pub fn dialect(&self) -> Dialect {
        match self {
            Profile::Iec61131_3Ed2 => Dialect::Iec61131_3Ed2,
            Profile::Iec61131_3Ed3 => Dialect::Iec61131_3Ed3,
            Profile::Rusty => Dialect::Rusty,
            Profile::Codesys => Dialect::Codesys,
            Profile::TwinCat => Dialect::TwinCat,
        }
    }

    /// The name `--profile` takes (also produced by `Display`).
    pub fn cli_name(&self) -> &'static str {
        self.dialect().cli_name()
    }

    /// A short human-readable name suitable for display in UIs.
    pub fn display_name(&self) -> &'static str {
        self.dialect().display_name()
    }

    /// A one-line description of the target the profile selects.
    pub fn description(&self) -> &'static str {
        match self {
            Profile::Iec61131_3Ed2 => "Strict IEC 61131-3:2003 (Edition 2). [default]",
            Profile::Iec61131_3Ed3 => "Strict IEC 61131-3:2013 (Edition 3).",
            Profile::Rusty => "RuSTy: its language, behavior and standard library.",
            Profile::Codesys => "CODESYS: its language, behavior and standard library.",
            Profile::TwinCat => "Beckhoff TwinCAT 3: its language, behavior and standard library.",
        }
    }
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
    /// The options a [`Profile`] selects: its dialect's flags, behavior
    /// policies and base set.
    pub fn from_profile(profile: Profile) -> Self {
        Self::from_dialect(profile.dialect())
    }

    /// The options a surface selects with a profile and, optionally, a
    /// dialect: the profile first, then the dialect.
    ///
    /// A dialect preset still selects behavior policies and a base set as
    /// well as its flags, so a dialect given here replaces everything the
    /// profile selected. The caller then applies `--allow-*`, `--policy-*`
    /// and `--base-set`, which each change one selection.
    pub fn from_selection(profile: Profile, dialect: Option<Dialect>) -> Self {
        match dialect {
            Some(dialect) => Self::from_dialect(dialect),
            None => Self::from_profile(profile),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::BaseSetName;

    // REQ-BSD-parser-001
    #[test]
    fn compiler_options_default_when_built_then_iec61131_3_ed2_base_set() {
        assert_eq!(
            CompilerOptions::default().base_set,
            BaseSetName::Iec61131_3Ed2
        );
    }

    // REQ-BSD-parser-001
    #[test]
    fn from_profile_when_each_profile_then_selects_its_base_set() {
        let expected = [
            (Profile::Iec61131_3Ed2, BaseSetName::Iec61131_3Ed2),
            (Profile::Iec61131_3Ed3, BaseSetName::Iec61131_3Ed3),
            (Profile::Rusty, BaseSetName::Iec61131_3Ed2),
            (Profile::Codesys, BaseSetName::Codesys),
            (Profile::TwinCat, BaseSetName::TwinCat),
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
    fn from_profile_when_each_profile_then_selects_what_its_dialect_selects() {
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
            for pd in CompilerOptions::POLICY_DESCRIPTORS {
                assert_eq!(
                    from_profile.get_policy_by_key(pd.option_key),
                    from_dialect.get_policy_by_key(pd.option_key),
                    "{profile}: {}",
                    pd.option_key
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
    fn from_selection_when_dialect_then_dialect_replaces_profile() {
        let options =
            CompilerOptions::from_selection(Profile::TwinCat, Some(Dialect::Iec61131_3Ed2));

        assert_eq!(options.base_set, BaseSetName::Iec61131_3Ed2);
        assert!(!options.allow_pointer_to);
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
             iec61131-3-ed3, rusty, codesys, twincat"
        );
    }
}
