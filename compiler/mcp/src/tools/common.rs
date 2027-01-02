//! Shared types and helpers for MCP tools that accept `sources` and `options`.
//!
//! Every source-accepting tool (parse, check, compile, run, …) reuses
//! the types and validation functions defined here.
//!
//! Validation errors produce standard `Diagnostic` values with problem code
//! `P8001` — the same diagnostic type the compiler uses everywhere.

use std::collections::HashSet;
use std::path::PathBuf;

use ironplc_dsl::core::SourceSpan;
use ironplc_dsl::diagnostic::{Diagnostic, Label};
use ironplc_parser::options::{BaseSetName, CompilerOptions, Dialect, Profile};
use ironplc_problems::Problem;
use ironplc_sources::configuration::Configuration;
use ironplc_sources::discovery::select_profile_within;
use ironplc_sources::FileAccess;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::project::FilesInput;

// ───────────────────────────────────────────────────────────────────
// Input types
// ───────────────────────────────────────────────────────────────────

/// A single source file supplied by the caller.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct SourceInput {
    /// Logical file name (e.g. `"main.st"`). Must be non-empty, ≤ 256 bytes,
    /// contain only printable ASCII (0x20–0x7E), and be unique within the
    /// sources array.
    pub name: String,
    /// The full source text of the file.
    pub content: String,
    /// The project the file belongs to, by its project name (e.g.
    /// `"BROTLib"`). A library prefix on a type name (`BROTLib.E_Blink`) may
    /// name the project whose files declare the type. Omit for a file that
    /// belongs to no project. Validated like `name`.
    #[serde(default)]
    pub project: Option<String>,
}

/// Combined input accepted by `parse` and `check`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ParseCheckInput {
    #[serde(flatten)]
    pub files: FilesInput,
    /// Compiler options (dialect + optional feature-flag overrides).
    #[schemars(schema_with = "options_schema")]
    pub options: serde_json::Value,
}

/// schemars schema function for the free-form `options` object.
///
/// The runtime type is `serde_json::Value`, which schemars would otherwise
/// render as the boolean schema `true`. Some MCP clients (e.g. OpenCode) reject
/// a boolean schema used as a `properties` value and fail to load the entire
/// tool list. Emit an explicit object schema so the field stays free-form but is
/// always a valid, non-boolean schema — independent of doc comments, which is
/// what previously (fragilely) kept the rendered schema from collapsing to
/// `true`. The `options` payload is validated at runtime by `parse_options`.
pub fn options_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "object",
        "description": "Compiler options (profile or dialect, optional base_set, and optional feature-flag overrides). With `paths`, each option given replaces the one in the project's ironplc.toml, and `{}` uses the project's own."
    })
}

// ───────────────────────────────────────────────────────────────────
// Output types (thin JSON serialisation layer)
// ───────────────────────────────────────────────────────────────────

/// A single entry in the `structure` array returned by the `parse` tool.
#[derive(Debug, Clone, Serialize)]
pub struct StructureEntry {
    pub kind: String,
    pub name: Option<String>,
    pub file: String,
    pub start: usize,
    pub end: usize,
}

// ───────────────────────────────────────────────────────────────────
// Source-name validation (REQ-STL-mcp-004)
// ───────────────────────────────────────────────────────────────────

/// Returns `true` when every byte in `name` is printable ASCII (0x20–0x7E).
fn is_printable_ascii(name: &str) -> bool {
    name.bytes().all(|b| (0x20..=0x7E).contains(&b))
}

/// Validates the `sources` array. Returns validation-error diagnostics
/// (empty on success).
pub fn validate_sources(sources: &[SourceInput]) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    let mut seen = HashSet::new();

    for src in sources {
        if src.name.is_empty() {
            errors.push(validation_diagnostic("Source name must not be empty."));
            continue;
        }
        if src.name.len() > 256 {
            errors.push(validation_diagnostic(&format!(
                "Source name '{}' exceeds 256-byte limit.",
                truncate(&src.name, 40)
            )));
        }
        if !is_printable_ascii(&src.name) {
            errors.push(validation_diagnostic(&format!(
                "Source name '{}' contains characters outside printable ASCII (0x20-0x7E).",
                src.name
                    .replace(|c: char| !c.is_ascii_graphic() && c != ' ', "?")
            )));
        }
        if !seen.insert(&src.name) {
            errors.push(validation_diagnostic(&format!(
                "Duplicate source name '{}'.",
                src.name
            )));
        }
        if let Some(project) = &src.project {
            if project.is_empty() || project.len() > 256 || !is_printable_ascii(project) {
                errors.push(validation_diagnostic(&format!(
                    "Project of source '{}' must be non-empty printable ASCII of at most 256 bytes.",
                    src.name
                )));
            }
        }
    }
    errors
}

// ───────────────────────────────────────────────────────────────────
// Options parsing (REQ-TOL-mcp-025, REQ-TOL-mcp-026)
// ───────────────────────────────────────────────────────────────────

/// Parses and validates the `options` of a call that gives `sources`.
///
/// A profile, a dialect or both select the options; with no implicit default,
/// at least one is required. A dialect replaces only the profile's dialect
/// flags; with no profile, the default profile's policies and base set apply.
pub fn parse_options(value: &serde_json::Value) -> Result<CompilerOptions, Vec<Diagnostic>> {
    let obj = options_object(value)?;
    let (profile, dialect) = profile_and_dialect(obj)?;
    if profile.is_none() && dialect.is_none() {
        return Err(vec![validation_diagnostic(
            "options must contain profile or dialect, as a string.",
        )]);
    }
    let options = CompilerOptions::from_selection(profile.unwrap_or_default(), dialect);
    replace_options(obj, options)
}

/// Parses and validates the `options` of a call that gives `paths`, whose
/// project names options too (REQ-ARC-mcp-017).
///
/// Each option is the call's, else the one `configuration` names, else what
/// the project selects, as an option of the command line is.
pub fn parse_options_for_paths(
    value: &serde_json::Value,
    configuration: &Configuration,
    paths: &[PathBuf],
    access: &FileAccess,
) -> Result<CompilerOptions, Vec<Diagnostic>> {
    let obj = options_object(value)?;
    let (profile, dialect) = profile_and_dialect(obj)?;
    let selected =
        select_profile_within(profile, configuration.selection.profile, paths, access).profile;
    replace_options(obj, configuration.compiler_options(selected, dialect))
}

type Options = serde_json::Map<String, serde_json::Value>;

fn options_object(value: &serde_json::Value) -> Result<&Options, Vec<Diagnostic>> {
    value
        .as_object()
        .ok_or_else(|| vec![validation_diagnostic("options must be a JSON object.")])
}

/// The profile and the dialect `obj` names.
fn profile_and_dialect(
    obj: &Options,
) -> Result<(Option<Profile>, Option<Dialect>), Vec<Diagnostic>> {
    let profile = match obj.get("profile") {
        None => None,
        Some(value) => {
            let name = value
                .as_str()
                .ok_or_else(|| vec![validation_diagnostic("options.profile must be a string.")])?;
            Some(
                name.parse::<Profile>()
                    .map_err(|e| vec![validation_diagnostic(&format!("{e}."))])?,
            )
        }
    };
    let dialect = match obj.get("dialect") {
        None => None,
        Some(value) => {
            let dialect_str = value
                .as_str()
                .ok_or_else(|| vec![validation_diagnostic("options.dialect must be a string.")])?;
            Some(resolve_dialect(dialect_str).ok_or_else(|| {
                let known: Vec<String> = Dialect::ALL.iter().map(|d| d.to_string()).collect();
                vec![validation_diagnostic(&format!(
                    "Unknown dialect '{}'. Known dialects: {}",
                    dialect_str,
                    known.join(", ")
                ))]
            })?)
        }
    };
    Ok((profile, dialect))
}

/// `options` with the base set, feature flags and policies `obj` names in
/// place of its own.
fn replace_options(
    obj: &Options,
    mut options: CompilerOptions,
) -> Result<CompilerOptions, Vec<Diagnostic>> {
    if let Some(value) = obj.get("base_set") {
        let name = value
            .as_str()
            .ok_or_else(|| vec![validation_diagnostic("options.base_set must be a string.")])?;
        options.base_set = name
            .parse::<BaseSetName>()
            .map_err(|e| vec![validation_diagnostic(&format!("{e}."))])?;
    }
    let mut errors = Vec::new();

    for (key, val) in obj {
        if matches!(key.as_str(), "profile" | "dialect" | "base_set") {
            continue;
        }
        if key == CompilerOptions::DEFAULT_STRING_LENGTH_POLICY.option_key {
            // The default string length takes a length rather than an
            // alternative's name.
            match val.as_u64().and_then(|n| u16::try_from(n).ok()) {
                Some(length) => options.policy_default_string_length = length,
                None => errors.push(validation_diagnostic(&format!(
                    "Option '{}' must be an integer from 0 to 65535.",
                    key
                ))),
            }
            continue;
        }
        let is_policy = CompilerOptions::POLICY_DESCRIPTORS
            .iter()
            .any(|pd| pd.option_key == key);
        if is_policy {
            // A behavior policy (ADR-0049) takes the CLI name of one of its
            // alternatives.
            match val.as_str() {
                Some(alt) => {
                    if options.set_policy_by_key(key, alt).is_err() {
                        let allowed = CompilerOptions::POLICY_DESCRIPTORS
                            .iter()
                            .find(|pd| pd.option_key == key)
                            .map(|pd| pd.alternatives.join(", "))
                            .unwrap_or_default();
                        errors.push(validation_diagnostic(&format!(
                            "Option '{}' must be one of: {}.",
                            key, allowed
                        )));
                    }
                }
                None => {
                    errors.push(validation_diagnostic(&format!(
                        "Option '{}' must be a string.",
                        key
                    )));
                }
            }
            continue;
        }
        match val.as_bool() {
            Some(b) => {
                if !options.set_flag_by_key(key, b) {
                    errors.push(validation_diagnostic(&format!(
                        "Unknown option key '{}'.",
                        key
                    )));
                }
            }
            None => {
                errors.push(validation_diagnostic(&format!(
                    "Option '{}' must be a boolean.",
                    key
                )));
            }
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(options)
}

/// Resolves a dialect string (e.g. `"iec61131-3-ed2"`) to a `Dialect`.
fn resolve_dialect(s: &str) -> Option<Dialect> {
    Dialect::ALL.iter().find(|d| d.to_string() == s).copied()
}

// ───────────────────────────────────────────────────────────────────
// Diagnostic serialisation (REQ-TOL-mcp-023)
// ───────────────────────────────────────────────────────────────────

/// Serialises a compiler `Diagnostic` to a JSON value with the fields
/// required by REQ-TOL-mcp-023: `code`, `message`, `file`, `start`, `end`,
/// `severity`.
///
/// `start` and `end` are the 0-indexed byte offsets already stored in
/// the diagnostic — no line/column conversion is performed.
pub fn serialize_diagnostic(diag: &Diagnostic) -> serde_json::Value {
    let description = diag.description();
    let label_msg = diag.primary.message.as_str();
    let message = if label_msg.is_empty() || description.contains(label_msg) {
        description
    } else {
        format!("{description}: {label_msg}")
    };
    serde_json::json!({
        "code": diag.code,
        "message": message,
        "file": diag.primary.file_id.to_string(),
        "start": diag.primary.location.start,
        "end": diag.primary.location.end,
        "severity": "error",
    })
}

/// Batch-serialises compiler diagnostics to a JSON array.
pub fn serialize_diagnostics(diags: &[Diagnostic]) -> Vec<serde_json::Value> {
    diags.iter().map(serialize_diagnostic).collect()
}

// ───────────────────────────────────────────────────────────────────
// Helpers
// ───────────────────────────────────────────────────────────────────

/// Creates a validation `Diagnostic` using the `P8001` problem code.
pub fn validation_diagnostic(message: &str) -> Diagnostic {
    Diagnostic::problem(
        Problem::McpInputValidation,
        Label::span(SourceSpan::default(), message),
    )
}

/// Truncates a string to at most `max` characters, appending "…" if truncated.
fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let truncated: String = s.chars().take(max).collect();
        format!("{truncated}…")
    }
}

// ───────────────────────────────────────────────────────────────────
// Tests
// ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // -- validate_sources tests --

    #[test]
    fn validate_sources_when_empty_name_then_error() {
        let sources = vec![SourceInput {
            name: String::new(),
            content: "PROGRAM p END_PROGRAM".into(),
            project: None,
        }];
        let errs = validate_sources(&sources);
        assert_eq!(errs.len(), 1);
    }

    #[test]
    fn validate_sources_when_name_too_long_then_error() {
        let sources = vec![SourceInput {
            name: "a".repeat(257),
            content: String::new(),
            project: None,
        }];
        let errs = validate_sources(&sources);
        assert_eq!(errs.len(), 1);
    }

    #[test]
    fn validate_sources_when_name_contains_non_printable_then_error() {
        // NUL character
        let sources = vec![SourceInput {
            name: "file\0.st".into(),
            content: String::new(),
            project: None,
        }];
        let errs = validate_sources(&sources);
        assert_eq!(errs.len(), 1);
    }

    #[test]
    fn validate_sources_when_name_contains_slash_then_accepted() {
        let sources = vec![SourceInput {
            name: "path/file.st".into(),
            content: String::new(),
            project: None,
        }];
        // A name is an opaque key, not a filesystem path, so a separator in
        // it means nothing to the server. '/' is 0x2F, inside the printable
        // ASCII range REQ-STL-mcp-004 allows, so it is accepted.
        let errs = validate_sources(&sources);
        assert!(errs.is_empty());
    }

    #[test]
    fn validate_sources_when_name_contains_tab_then_error() {
        let sources = vec![SourceInput {
            name: "file\t.st".into(),
            content: String::new(),
            project: None,
        }];
        let errs = validate_sources(&sources);
        assert_eq!(errs.len(), 1);
    }

    #[test]
    fn validate_sources_when_name_contains_bell_then_error() {
        let sources = vec![SourceInput {
            name: "file\x07.st".into(),
            content: String::new(),
            project: None,
        }];
        let errs = validate_sources(&sources);
        assert_eq!(errs.len(), 1);
    }

    #[test]
    fn validate_sources_when_name_contains_del_then_error() {
        // DEL is 0x7F, outside printable ASCII range
        let sources = vec![SourceInput {
            name: "file\x7F.st".into(),
            content: String::new(),
            project: None,
        }];
        let errs = validate_sources(&sources);
        assert_eq!(errs.len(), 1);
    }

    #[test]
    fn validate_sources_when_duplicate_names_then_error() {
        let sources = vec![
            SourceInput {
                name: "main.st".into(),
                content: String::new(),
                project: None,
            },
            SourceInput {
                name: "main.st".into(),
                content: String::new(),
                project: None,
            },
        ];
        let errs = validate_sources(&sources);
        assert_eq!(errs.len(), 1);
    }

    #[test]
    fn validate_sources_when_valid_then_ok() {
        let sources = vec![
            SourceInput {
                name: "main.st".into(),
                content: "PROGRAM p END_PROGRAM".into(),
                project: None,
            },
            SourceInput {
                name: "lib.st".into(),
                content: "FUNCTION f : INT END_FUNCTION".into(),
                project: None,
            },
        ];
        let errs = validate_sources(&sources);
        assert!(errs.is_empty());
    }

    #[test]
    fn validate_sources_when_p8001_code_then_correct() {
        let sources = vec![SourceInput {
            name: String::new(),
            content: String::new(),
            project: None,
        }];
        let errs = validate_sources(&sources);
        assert_eq!(errs[0].code, "P8001");
    }

    // -- parse_options tests --

    #[test]
    fn parse_options_when_no_profile_or_dialect_then_error() {
        let val = serde_json::json!({});
        let result = parse_options(&val);
        assert!(result.is_err());
    }

    #[test]
    fn parse_options_when_profile_then_selects_its_options() {
        let val = serde_json::json!({"profile": "twincat"});
        let opts = parse_options(&val).unwrap();
        assert_eq!(opts.base_set, BaseSetName::TwinCat);
        assert!(opts.allow_pointer_to);
    }

    #[test]
    fn parse_options_when_profile_and_dialect_then_dialect_replaces_only_flags() {
        let val = serde_json::json!({"profile": "twincat", "dialect": "iec61131-3-ed2"});
        let opts = parse_options(&val).unwrap();
        assert!(!opts.allow_pointer_to);
        assert_eq!(opts.base_set, BaseSetName::TwinCat);
        assert_eq!(
            opts.get_policy_by_key("policy_string_to_num_non_numeric"),
            Some("ignore-trailing")
        );
    }

    #[test]
    fn parse_options_when_unknown_profile_then_error_lists_profiles() {
        let val = serde_json::json!({"profile": "beckhoff"});
        let errors = parse_options(&val).unwrap_err();
        let message = &errors[0].primary.message;
        assert!(message.contains("twincat"), "{message}");
    }

    #[test]
    fn parse_options_when_default_string_length_then_replaces_profile_selection() {
        let val = serde_json::json!({"profile": "twincat", "policy_default_string_length": 1000});
        let opts = parse_options(&val).unwrap();
        assert_eq!(opts.policy_default_string_length, 1000);
    }

    #[test]
    fn parse_options_when_default_string_length_not_a_length_then_error() {
        let val = serde_json::json!({"profile": "twincat", "policy_default_string_length": "80"});
        let errors = parse_options(&val).unwrap_err();
        assert!(errors[0].primary.message.contains("0 to 65535"));
    }

    #[spec_test_macro::spec_test(REQ_BSD_mcp_001)]
    fn parse_options_when_base_set_then_replaces_profile_selection() {
        let val = serde_json::json!({"profile": "twincat", "base_set": "codesys"});
        let opts = parse_options(&val).unwrap();
        assert_eq!(opts.base_set, BaseSetName::Codesys);
    }

    #[spec_test_macro::spec_test(REQ_BSD_mcp_001)]
    fn parse_options_when_unknown_base_set_then_error_lists_base_sets() {
        let val = serde_json::json!({"dialect": "twincat", "base_set": "Tc2_Standard"});
        let errors = parse_options(&val).unwrap_err();
        let message = &errors[0].primary.message;
        assert!(
            message.contains("iec61131-3-ed2, iec61131-3-ed3, rusty, codesys, twincat, oip"),
            "{message}"
        );
    }

    #[test]
    fn parse_options_when_unknown_dialect_then_error() {
        let val = serde_json::json!({"dialect": "cobol"});
        let result = parse_options(&val);
        assert!(result.is_err());
    }

    #[test]
    fn parse_options_when_unknown_key_then_error() {
        let val = serde_json::json!({"dialect": "iec61131-3-ed2", "bogus": true});
        let result = parse_options(&val);
        assert!(result.is_err());
    }

    #[test]
    fn parse_options_when_ed2_dialect_then_default_options() {
        let val = serde_json::json!({"dialect": "iec61131-3-ed2"});
        let opts = parse_options(&val).unwrap();
        assert!(!opts.allow_long_time_types);
        assert!(!opts.allow_c_style_comments);
    }

    #[test]
    fn parse_options_when_ed3_dialect_then_edition3_enabled() {
        let val = serde_json::json!({"dialect": "iec61131-3-ed3"});
        let opts = parse_options(&val).unwrap();
        assert!(opts.allow_long_time_types);
        assert!(opts.allow_ref_to);
        assert!(!opts.allow_c_style_comments);
    }

    #[test]
    fn parse_options_when_rusty_dialect_then_dialect_flags_enabled() {
        let val = serde_json::json!({"dialect": "rusty"});
        let opts = parse_options(&val).unwrap();
        assert!(opts.allow_c_style_comments);
        assert!(opts.allow_missing_semicolon);
        assert!(opts.allow_ref_to);
    }

    #[test]
    fn parse_options_when_flag_override_then_applied() {
        let val = serde_json::json!({"dialect": "iec61131-3-ed2", "allow_c_style_comments": true});
        let opts = parse_options(&val).unwrap();
        assert!(opts.allow_c_style_comments);
    }

    #[test]
    fn parse_options_when_policy_override_then_replaces_profile_selection() {
        let val = serde_json::json!({
            "profile": "codesys",
            "policy_string_to_num_failure": "trap",
        });
        let opts = parse_options(&val).unwrap();
        assert_eq!(
            opts.get_policy_by_key("policy_string_to_num_failure"),
            Some("trap")
        );
        // The other policy keeps the profile's selection.
        assert_eq!(
            opts.get_policy_by_key("policy_string_to_num_non_numeric"),
            Some("ignore-trailing")
        );
    }

    #[test]
    fn parse_options_when_policy_value_unknown_then_error_names_alternatives() {
        let val = serde_json::json!({
            "dialect": "iec61131-3-ed2",
            "policy_string_to_num_failure": "wrap",
        });
        let errors = parse_options(&val).unwrap_err();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].primary.message.contains("trap, zero"));
    }

    #[test]
    fn parse_options_when_policy_value_not_a_string_then_error() {
        let val = serde_json::json!({
            "dialect": "iec61131-3-ed2",
            "policy_string_to_num_failure": true,
        });
        assert!(parse_options(&val).is_err());
    }

    // -- serialize_diagnostic tests --

    #[test]
    fn serialize_diagnostic_when_called_then_has_byte_offsets() {
        let diag = Diagnostic::problem(
            Problem::SyntaxError,
            Label::span(SourceSpan::range(10, 15), "test"),
        );
        let json = serialize_diagnostic(&diag);
        assert_eq!(json["start"], 10);
        assert_eq!(json["end"], 15);
    }

    #[test]
    fn serialize_diagnostic_when_called_then_has_code_and_message() {
        let diag = Diagnostic::problem(
            Problem::SyntaxError,
            Label::span(SourceSpan::range(0, 1), "here"),
        );
        let json = serialize_diagnostic(&diag);
        assert_eq!(json["code"], "P0002");
        assert!(json["message"].as_str().unwrap().contains("Syntax error"));
    }
}
