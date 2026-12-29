//! The `list_options` MCP tool.
//!
//! Returns the set of compiler options (profiles, dialects, base sets and
//! feature flags) that
//! callers may pass in an `options` object to analysis, context, and
//! execution tools.

use ironplc_parser::options::{BaseSetName, CompilerOptions, Dialect, Profile};
use serde::Serialize;

/// Top-level response for the `list_options` tool.
#[derive(Debug, Serialize)]
pub struct ListOptionsResponse {
    pub profiles: Vec<DialectInfo>,
    pub dialects: Vec<DialectInfo>,
    pub base_sets: Vec<BaseSetInfo>,
    pub flags: Vec<FlagInfo>,
}

/// Metadata for a single dialect preset.
#[derive(Debug, Serialize)]
pub struct DialectInfo {
    pub id: String,
    pub display_name: String,
    pub description: String,
}

/// A base set `base_set` takes, and whether it is the default profile's.
#[derive(Debug, Serialize)]
pub struct BaseSetInfo {
    pub id: String,
    pub default: bool,
}

/// Metadata for a single feature flag.
#[derive(Debug, Serialize)]
pub struct FlagInfo {
    pub id: String,
    #[serde(rename = "type")]
    pub flag_type: String,
    pub default: serde_json::Value,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_values: Option<Vec<String>>,
}

/// Builds the full `list_options` response from the compiler's dialect
/// and feature-flag metadata.
pub fn build_response() -> ListOptionsResponse {
    let profiles = Profile::ALL
        .iter()
        .map(|p| DialectInfo {
            id: p.to_string(),
            display_name: p.display_name().to_string(),
            description: p.description().to_string(),
        })
        .collect();
    let default_base_set = CompilerOptions::default().base_set;
    let base_sets = BaseSetName::ALL
        .iter()
        .map(|b| BaseSetInfo {
            id: b.to_string(),
            default: *b == default_base_set,
        })
        .collect();
    let dialects = Dialect::ALL
        .iter()
        .map(|d| DialectInfo {
            id: d.to_string(),
            display_name: d.display_name().to_string(),
            description: d.description().to_string(),
        })
        .collect();

    let mut flags = Vec::with_capacity(
        CompilerOptions::FEATURE_DESCRIPTORS.len() + CompilerOptions::POLICY_DESCRIPTORS.len() + 1,
    );

    // All dialect-extension flags from the macro-generated descriptors, each
    // with its value in the default dialect.
    let defaults = CompilerOptions::default();
    for fd in CompilerOptions::FEATURE_DESCRIPTORS {
        let default = defaults.get_flag_by_key(fd.option_key).unwrap_or(false);
        flags.push(FlagInfo {
            id: fd.option_key.to_string(),
            flag_type: "bool".into(),
            default: serde_json::Value::Bool(default),
            description: fd.description.to_string(),
            allowed_values: None,
        });
    }

    // Behavior policies (ADR-0049): an enum option whose value is one of the
    // policy's alternatives.
    for pd in CompilerOptions::POLICY_DESCRIPTORS {
        flags.push(FlagInfo {
            id: pd.option_key.to_string(),
            flag_type: "enum".into(),
            default: serde_json::Value::String(pd.default.to_string()),
            description: pd.description.to_string(),
            allowed_values: Some(pd.alternatives.iter().map(|a| a.to_string()).collect()),
        });
    }

    // The default string length (also a behavior policy) takes a length.
    let length_policy = &CompilerOptions::DEFAULT_STRING_LENGTH_POLICY;
    flags.push(FlagInfo {
        id: length_policy.option_key.to_string(),
        flag_type: "integer".into(),
        default: serde_json::Value::from(defaults.policy_default_string_length),
        description: length_policy.description.to_string(),
        allowed_values: None,
    });

    ListOptionsResponse {
        profiles,
        dialects,
        base_sets,
        flags,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_response_when_called_then_returns_all_profiles() {
        let resp = build_response();
        let ids: Vec<&str> = resp.profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "iec61131-3-ed2",
                "iec61131-3-ed3",
                "rusty",
                "codesys",
                "twincat",
                "oip"
            ]
        );
    }

    #[spec_test_macro::spec_test(REQ_BSD_mcp_001)]
    fn build_response_when_called_then_lists_base_sets_and_marks_default() {
        let resp = build_response();
        let ids: Vec<&str> = resp.base_sets.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "iec61131-3-ed2",
                "iec61131-3-ed3",
                "rusty",
                "codesys",
                "twincat",
                "oip"
            ]
        );
        let defaults: Vec<&str> = resp
            .base_sets
            .iter()
            .filter(|b| b.default)
            .map(|b| b.id.as_str())
            .collect();
        assert_eq!(defaults, ["iec61131-3-ed2"]);
    }

    #[test]
    fn build_response_when_called_then_returns_all_dialects() {
        let resp = build_response();
        assert_eq!(resp.dialects.len(), Dialect::ALL.len());
    }

    #[test]
    fn build_response_when_called_then_dialect_ids_match_display_format() {
        let resp = build_response();
        let ids: Vec<&str> = resp.dialects.iter().map(|d| d.id.as_str()).collect();
        assert!(ids.contains(&"iec61131-3-ed2"));
        assert!(ids.contains(&"iec61131-3-ed3"));
        assert!(ids.contains(&"rusty"));
        assert!(ids.contains(&"codesys"));
    }

    #[test]
    fn build_response_when_called_then_contains_every_feature_and_policy_descriptor() {
        // Derived from the sources of truth (`FEATURE_DESCRIPTORS` and
        // `POLICY_DESCRIPTORS`) rather than a hard-coded count, so adding a
        // flag or a policy does not force an edit here. That each flag gates
        // real compiler behavior — not just sets a struct field — is proven
        // behaviorally in the `feature_flag_conformance` suite. The default
        // string length is the one more.
        let resp = build_response();
        assert_eq!(
            resp.flags.len(),
            CompilerOptions::FEATURE_DESCRIPTORS.len()
                + CompilerOptions::POLICY_DESCRIPTORS.len()
                + 1
        );
    }

    #[test]
    fn build_response_when_called_then_default_string_length_is_integer_with_ed2_default() {
        let resp = build_response();
        let flag = resp
            .flags
            .iter()
            .find(|f| f.id == "policy_default_string_length")
            .unwrap();
        assert_eq!(flag.flag_type, "integer");
        assert_eq!(flag.default, serde_json::json!(254));
    }

    #[test]
    fn build_response_when_called_then_feature_flags_are_bool_with_ed2_default() {
        let resp = build_response();
        let ed2 = CompilerOptions::from_dialect(Dialect::Iec61131_3Ed2);
        for fd in CompilerOptions::FEATURE_DESCRIPTORS {
            let flag = resp.flags.iter().find(|f| f.id == fd.option_key).unwrap();
            assert_eq!(flag.flag_type, "bool");
            let expected = ed2.get_flag_by_key(fd.option_key).unwrap();
            assert_eq!(
                flag.default,
                serde_json::Value::Bool(expected),
                "{}",
                fd.option_key
            );
            assert!(flag.allowed_values.is_none());
        }
    }

    #[test]
    fn build_response_when_called_then_every_flag_default_off() {
        let resp = build_response();
        for flag in resp.flags.iter().filter(|f| f.flag_type == "bool") {
            assert_eq!(flag.default, serde_json::Value::Bool(false), "{}", flag.id);
        }
    }

    #[test]
    fn build_response_when_called_then_policies_are_enum_with_alternatives() {
        let resp = build_response();
        for pd in CompilerOptions::POLICY_DESCRIPTORS {
            let flag = resp.flags.iter().find(|f| f.id == pd.option_key).unwrap();
            assert_eq!(flag.flag_type, "enum");
            assert_eq!(
                flag.default,
                serde_json::Value::String(pd.default.to_string())
            );
            let allowed = flag.allowed_values.as_ref().unwrap();
            assert_eq!(allowed, &pd.alternatives.to_vec());
        }
    }

    #[test]
    fn build_response_when_called_then_contains_c_style_comments_flag() {
        let resp = build_response();
        assert!(resp.flags.iter().any(|f| f.id == "allow_c_style_comments"));
    }

    #[test]
    fn build_response_when_serialized_then_valid_json() {
        let resp = build_response();
        let json = serde_json::to_string(&resp).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(parsed["dialects"].is_array());
        assert!(parsed["flags"].is_array());
    }

    #[test]
    fn build_response_when_called_then_each_dialect_has_display_name_and_description() {
        let resp = build_response();
        for d in &resp.dialects {
            assert!(!d.display_name.is_empty());
            assert!(!d.description.is_empty());
        }
    }

    #[test]
    fn build_response_when_called_then_each_flag_has_nonempty_description() {
        let resp = build_response();
        for f in &resp.flags {
            assert!(
                !f.description.is_empty(),
                "flag {} has empty description",
                f.id
            );
        }
    }
}
