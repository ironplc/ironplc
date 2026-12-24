//! What the playground's caller selects: a profile, a dialect, a base set and
//! the libraries it activates (REQ-BSD-playground-001).
//!
//! The selection reaches the compile entry points as one string. A JSON
//! object holds the profile, the dialect, the base set and the activated
//! libraries' names:
//!
//! ```json
//! {"profile": "twincat", "base_set": "codesys", "libraries": ["Tc2_Standard"]}
//! ```
//!
//! Any other string names a profile: the playground's entry points once took
//! a bare dialect name, which selected everything for that platform, as a
//! profile now does. An empty or unknown value selects nothing. A selection
//! that names no profile gets the lenient RuSTy profile, which the many
//! documentation embeds that name none rely on.

use ironplc_parser::options::{BaseSetName, CompilerOptions, Dialect, Profile};
use ironplc_sources::libraries::is_definition;
use ironplc_sources::LibraryName;
use serde::Deserialize;

/// The selection, as the caller's JSON object gives it. Every field may be
/// missing or empty.
#[derive(Debug, Default, Deserialize)]
struct SelectionFields {
    #[serde(default)]
    profile: String,
    #[serde(default)]
    dialect: String,
    #[serde(default)]
    base_set: String,
    #[serde(default)]
    libraries: Vec<String>,
}

/// The options and the library definitions a selection names.
#[derive(Debug)]
pub(crate) struct Selection {
    /// The compiler options before any `--allow-*` flag.
    pub options: CompilerOptions,
    /// The activated libraries that are library definitions, such as
    /// `Tc2_Standard`. The others are served files the caller passes apart.
    pub definitions: Vec<LibraryName>,
}

impl Selection {
    /// Reads a selection string; see the module documentation.
    pub(crate) fn parse(selection: &str) -> Selection {
        let fields = if selection.trim_start().starts_with('{') {
            serde_json::from_str(selection).unwrap_or_default()
        } else {
            SelectionFields {
                profile: selection.to_string(),
                ..SelectionFields::default()
            }
        };

        let profile = fields.profile.parse::<Profile>().unwrap_or(Profile::Rusty);
        let dialect = fields.dialect.parse::<Dialect>().ok();
        let mut options = CompilerOptions::from_selection(profile, dialect);
        if let Ok(base_set) = fields.base_set.parse::<BaseSetName>() {
            options.base_set = base_set;
        }

        let definitions = fields
            .libraries
            .iter()
            .map(|name| LibraryName::from(name.as_str()))
            .filter(is_definition)
            .collect();

        Selection {
            options,
            definitions,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_parser::options::{FTrigFirstCall, StringToNumNonNumeric};

    #[test]
    fn parse_when_empty_then_rusty_profile() {
        let selection = Selection::parse("");

        assert!(selection.options.allow_ref_to);
        assert_eq!(selection.options.base_set, BaseSetName::Iec61131_3Ed2);
        assert!(selection.definitions.is_empty());
    }

    #[test]
    fn parse_when_bare_name_then_that_profile() {
        let selection = Selection::parse("codesys");

        assert_eq!(selection.options.base_set, BaseSetName::Codesys);
        assert_eq!(
            selection.options.policy_string_to_num_non_numeric,
            StringToNumNonNumeric::IgnoreTrailing
        );
    }

    #[test]
    fn parse_when_unknown_bare_name_then_rusty_profile() {
        let selection = Selection::parse("not-a-profile");

        assert!(selection.options.allow_ref_to);
    }

    #[test]
    fn parse_when_profile_then_its_options() {
        let selection = Selection::parse(r#"{"profile": "twincat"}"#);

        assert_eq!(selection.options.base_set, BaseSetName::TwinCat);
        assert!(selection.options.allow_pointer_to);
    }

    #[test]
    fn parse_when_profile_and_dialect_then_dialect_replaces_only_flags() {
        let selection = Selection::parse(r#"{"profile": "twincat", "dialect": "iec61131-3-ed2"}"#);

        assert!(!selection.options.allow_pointer_to);
        assert_eq!(selection.options.base_set, BaseSetName::TwinCat);
    }

    #[test]
    fn parse_when_dialect_without_profile_then_rusty_profile_with_that_dialect() {
        let selection = Selection::parse(r#"{"dialect": "twincat"}"#);

        assert!(selection.options.allow_pointer_to);
        assert_eq!(selection.options.base_set, BaseSetName::Iec61131_3Ed2);
        assert_eq!(
            selection.options.policy_f_trig_first_call,
            FTrigFirstCall::NoEdge
        );
    }

    #[test]
    fn parse_when_base_set_then_replaces_profile_selection() {
        let selection = Selection::parse(r#"{"profile": "twincat", "base_set": "codesys"}"#);

        assert_eq!(selection.options.base_set, BaseSetName::Codesys);
        assert!(selection.options.allow_pointer_to);
    }

    #[test]
    fn parse_when_libraries_then_keeps_only_definitions() {
        let selection = Selection::parse(
            r#"{"profile": "twincat", "libraries": ["Tc2_System", "Tc2_Standard"]}"#,
        );

        assert_eq!(selection.definitions, [LibraryName::from("Tc2_Standard")]);
    }

    #[test]
    fn parse_when_malformed_json_then_rusty_profile() {
        let selection = Selection::parse("{not json");

        assert!(selection.options.allow_ref_to);
    }
}
