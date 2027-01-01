//! Renders diagnostics as a SARIF 2.1.0 log, the OASIS standard JSON format
//! for the results of static analysis.
//!
//! ADR-0099 says why it is SARIF. How a diagnostic maps to it:
//!
//! | Diagnostic | SARIF |
//! |---|---|
//! | problem code | `ruleId`, and one entry in the tool's `rules` |
//! | description, primary label message, help | `message` |
//! | primary label position | `locations` |
//! | secondary labels | `relatedLocations` |
//! | documentation URL | the rule's `helpUri` |
//!
//! A label on a whole file has no `region`, and a diagnostic about no file at
//! all, such as one that says there are no source files, has no `locations`.
//! Both are what SARIF specifies; the text output shows line 1 column 1, which
//! a program would take for a real position.

use std::borrow::Cow;
use std::path::{absolute, Path};

use ironplc_dsl::{
    core::FileId,
    diagnostic::{problem_help_url, Diagnostic, Label, LineColumn},
};
use serde_json::{json, Value};

use crate::lsp_uri::UriKey;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Builds the SARIF log that reports `diagnostics`, in their order.
///
/// `source` gives the text of a loaded file, from which positions are
/// computed.
pub(super) fn log<'a>(
    diagnostics: &[Diagnostic],
    source: impl Fn(&FileId) -> Option<&'a str>,
) -> Value {
    let mut rules: Vec<&Diagnostic> = vec![];
    let mut results = vec![];
    for diagnostic in diagnostics {
        let rule_index = rules
            .iter()
            .position(|rule| rule.code == diagnostic.code)
            .unwrap_or_else(|| {
                rules.push(diagnostic);
                rules.len() - 1
            });
        results.push(result(diagnostic, rule_index, &source));
    }

    json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {"driver": {
                "name": "ironplcc",
                "version": VERSION,
                "rules": rules.into_iter().map(rule).collect::<Vec<_>>(),
            }},
            // `LineColumn` counts code points.
            "columnKind": "unicodeCodePoints",
            "results": results,
        }],
    })
}

/// Describes the problem code of `diagnostic`. GitHub code scanning reads
/// the descriptions and `help` as well as `helpUri`.
fn rule(diagnostic: &Diagnostic) -> Value {
    let summary = message(diagnostic.summary());
    let url = problem_help_url(&diagnostic.code, VERSION, "cli", None, None);
    json!({
        "id": diagnostic.code,
        "shortDescription": summary,
        "fullDescription": summary,
        "help": message(&format!("Learn more: {url}")),
        "helpUri": url,
    })
}

fn result<'a>(
    diagnostic: &Diagnostic,
    rule_index: usize,
    source: &impl Fn(&FileId) -> Option<&'a str>,
) -> Value {
    let mut text = diagnostic.description();
    let label = &diagnostic.primary.message;
    if !label.is_empty() && *label != text {
        text.push_str(": ");
        text.push_str(label);
    }
    for help in diagnostic.help() {
        text.push('\n');
        text.push_str(help);
    }

    let mut result = json!({
        "ruleId": diagnostic.code,
        "ruleIndex": rule_index,
        "level": "error",
        "message": message(&text),
    });
    if let Some(location) = physical_location(&diagnostic.primary, source) {
        result["locations"] = json!([{ "physicalLocation": location }]);
    }
    let related: Vec<Value> = diagnostic
        .secondary
        .iter()
        .filter_map(|label| {
            let location = physical_location(label, source)?;
            Some(json!({"physicalLocation": location, "message": message(&label.message)}))
        })
        .collect();
    if !related.is_empty() {
        result["relatedLocations"] = json!(related);
    }
    result
}

/// Builds a SARIF message. SARIF reads `{0}` in a message as a placeholder,
/// so a literal brace is written twice (section 3.11.5).
fn message(text: &str) -> Value {
    json!({ "text": text.replace('{', "{{").replace('}', "}}") })
}

/// Returns where `label` is, or `None` if it is not in a file.
fn physical_location<'a>(
    label: &Label,
    source: &impl Fn(&FileId) -> Option<&'a str>,
) -> Option<Value> {
    let mut location = json!({"artifactLocation": {"uri": file_uri(&label.file_id)?}});
    let whole_file = label.location.start == 0 && label.location.end == 0;
    if let Some(text) = source(&label.file_id).filter(|_| !whole_file) {
        let start = LineColumn::from_offset(text, label.location.start);
        let end = LineColumn::from_offset(text, label.location.end);
        location["region"] = json!({
            "startLine": start.line + 1,
            "startColumn": start.column + 1,
            "endLine": end.line + 1,
            "endColumn": end.column + 1,
        });
    }
    Some(location)
}

/// Returns the absolute `file://` URI of a file, or `None` if `file_id` names
/// no file. An absolute URI means the same to every reader, whichever folder
/// the compiler ran in.
fn file_uri(file_id: &FileId) -> Option<String> {
    // Checked first because an empty path has no absolute form.
    UriKey::from_file_id(file_id)?;
    let path = file_id.to_string();
    let path = without_verbatim_prefix(&path);
    let path = absolute(Path::new(path.as_ref())).ok()?;
    UriKey::from_file_id(&FileId::from_path(&path)).map(|key| key.to_uri().as_str().to_string())
}

/// Removes the `\\?\` that canonicalizing a path puts before it on Windows,
/// where a URI would take it for the name of a server.
fn without_verbatim_prefix(path: &str) -> Cow<'_, str> {
    if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        Cow::Owned(format!(r"\\{share}"))
    } else {
        Cow::Borrowed(path.strip_prefix(r"\\?\").unwrap_or(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironplc_dsl::core::SourceSpan;
    use ironplc_problems::Problem;
    use rstest::rstest;

    fn span(file: &str, start: usize, end: usize) -> SourceSpan {
        SourceSpan {
            start,
            end,
            file_id: FileId::from_string(file),
        }
    }

    /// The one result of a log about `diagnostic`, where every file holds
    /// `source`.
    fn result_of(diagnostic: Diagnostic, source: &str) -> Value {
        log(&[diagnostic], |_| Some(source))["runs"][0]["results"][0].clone()
    }

    #[test]
    fn log_when_span_then_region_is_one_based_code_points() {
        let source = "a\né := 1;";
        let start = source.find(":=").unwrap();
        let label = Label::span(span("main.st", start, start + 2), "here");
        let result = result_of(Diagnostic::problem(Problem::SyntaxError, label), source);

        assert_eq!(
            result["locations"][0]["physicalLocation"]["region"],
            json!({"startLine": 2, "startColumn": 3, "endLine": 2, "endColumn": 5})
        );
    }

    #[test]
    fn log_when_secondary_then_related_location_has_message() {
        let diagnostic =
            Diagnostic::problem(Problem::SyntaxError, Label::span(span("a.st", 0, 1), "x"))
                .with_secondary(Label::span(span("b.st", 1, 2), "declared here"));
        let related = &result_of(diagnostic, "abc")["relatedLocations"][0];

        assert_eq!(related["message"]["text"], "declared here");
        let uri = related["physicalLocation"]["artifactLocation"]["uri"]
            .as_str()
            .unwrap();
        assert!(uri.starts_with("file:///") && uri.ends_with("/b.st"));
    }

    #[test]
    fn log_when_whole_file_then_location_has_no_region() {
        let label = Label::file(FileId::from_string("a.st"), "unreadable");
        let result = result_of(Diagnostic::problem(Problem::SyntaxError, label), "abc");

        let location = &result["locations"][0]["physicalLocation"];
        assert!(location["artifactLocation"]["uri"].is_string());
        assert!(location.get("region").is_none());
    }

    #[rstest]
    #[case::no_file(FileId::default())]
    #[case::builtin(FileId::builtin())]
    #[case::synthesized(FileId::synthesized())]
    fn log_when_no_file_then_no_locations(#[case] file_id: FileId) {
        let label = Label::file(file_id, "nowhere");
        let result = result_of(Diagnostic::problem(Problem::SyntaxError, label), "");

        assert!(result.get("locations").is_none());
    }

    #[test]
    fn log_when_help_and_braces_then_message_has_all_text_escaped() {
        let label = Label::file(FileId::from_string("a.st"), "found {0}");
        let diagnostic = Diagnostic::problem(Problem::SyntaxError, label).with_help("remove it");
        let expected = format!(
            "{}: found {{{{0}}}}\nremove it",
            Problem::SyntaxError.message()
        );

        assert_eq!(result_of(diagnostic, "")["message"]["text"], expected);
    }

    #[test]
    fn log_when_code_repeats_then_one_rule() {
        let problem =
            |problem| Diagnostic::problem(problem, Label::file(FileId::from_string("a.st"), "x"));
        let log = log(
            &[
                problem(Problem::SyntaxError),
                problem(Problem::NoContent),
                problem(Problem::SyntaxError),
            ],
            |_| None,
        );

        let run = &log["runs"][0];
        let rules = run["tool"]["driver"]["rules"].as_array().unwrap();
        assert_eq!(rules.len(), 2);
        for result in run["results"].as_array().unwrap() {
            let index = result["ruleIndex"].as_u64().unwrap() as usize;
            assert_eq!(rules[index]["id"], result["ruleId"]);
        }
    }

    #[rstest]
    #[case(r"\\?\C:\a\b.st", r"C:\a\b.st")]
    #[case(r"\\?\UNC\server\share\b.st", r"\\server\share\b.st")]
    #[case("/a/b.st", "/a/b.st")]
    fn without_verbatim_prefix_when_path_then_plain_path(
        #[case] path: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(without_verbatim_prefix(path), expected);
    }
}
