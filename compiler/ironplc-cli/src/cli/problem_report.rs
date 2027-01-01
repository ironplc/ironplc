//! Converts diagnostics to the problems that every IronPLC command line
//! program reports to other programs in the same way.

use std::borrow::Cow;
use std::path::{absolute, Path};

use ironplc_cli_support::problem_report::{Location, Problem, Region};
use ironplc_dsl::{
    core::FileId,
    diagnostic::{Diagnostic, Label, LineColumn},
};

use crate::lsp_uri::UriKey;

/// Converts `diagnostic`. `source` gives the text of a loaded file, from
/// which positions are computed.
pub(super) fn problem<'a>(
    diagnostic: &Diagnostic,
    source: impl Fn(&FileId) -> Option<&'a str>,
) -> Problem {
    let mut message = diagnostic.description();
    let label = &diagnostic.primary.message;
    if !label.is_empty() && *label != message {
        message.push_str(": ");
        message.push_str(label);
    }
    for help in diagnostic.help() {
        message.push('\n');
        message.push_str(help);
    }

    Problem {
        code: diagnostic.code.clone(),
        summary: Some(diagnostic.summary().to_string()),
        message,
        location: location(&diagnostic.primary, &source),
        related: diagnostic
            .secondary
            .iter()
            .filter_map(|label| Some((location(label, &source)?, label.message.clone())))
            .collect(),
    }
}

/// Returns where `label` is, or `None` if it is not in a file.
fn location<'a>(label: &Label, source: &impl Fn(&FileId) -> Option<&'a str>) -> Option<Location> {
    let uri = file_uri(&label.file_id)?;
    let whole_file = label.location.start == 0 && label.location.end == 0;
    let region = source(&label.file_id).filter(|_| !whole_file).map(|text| {
        let start = LineColumn::from_offset(text, label.location.start);
        let end = LineColumn::from_offset(text, label.location.end);
        Region {
            start_line: start.line + 1,
            start_column: start.column + 1,
            end_line: end.line + 1,
            end_column: end.column + 1,
        }
    });
    Some(Location { uri, region })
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
    use ironplc_problems::Problem as Code;
    use rstest::rstest;

    fn span(file: &str, start: usize, end: usize) -> SourceSpan {
        SourceSpan {
            start,
            end,
            file_id: FileId::from_string(file),
        }
    }

    #[test]
    fn problem_when_span_then_region_is_one_based_code_points() {
        let source = "a\né := 1;";
        let start = source.find(":=").unwrap();
        let label = Label::span(span("main.st", start, start + 2), "here");
        let problem = problem(&Diagnostic::problem(Code::SyntaxError, label), |_| {
            Some(source)
        });

        let region = problem.location.unwrap().region.unwrap();
        assert_eq!((region.start_line, region.start_column), (2, 3));
        assert_eq!((region.end_line, region.end_column), (2, 5));
    }

    #[test]
    fn problem_when_secondary_then_related_has_message_and_absolute_uri() {
        let diagnostic = Diagnostic::problem(Code::SyntaxError, Label::span(span("a", 0, 1), "x"))
            .with_secondary(Label::span(span("b.st", 1, 2), "declared here"));
        let problem = problem(&diagnostic, |_| Some("abc"));

        let (location, message) = &problem.related[0];
        assert_eq!(message, "declared here");
        assert!(location.uri.starts_with("file:///") && location.uri.ends_with("/b.st"));
    }

    #[test]
    fn problem_when_whole_file_then_location_has_no_region() {
        let label = Label::file(FileId::from_string("a.st"), "unreadable");
        let problem = problem(&Diagnostic::problem(Code::SyntaxError, label), |_| {
            Some("abc")
        });

        assert!(problem.location.unwrap().region.is_none());
    }

    #[rstest]
    #[case::no_file(FileId::default())]
    #[case::builtin(FileId::builtin())]
    #[case::synthesized(FileId::synthesized())]
    fn problem_when_no_file_then_no_location(#[case] file_id: FileId) {
        let label = Label::file(file_id, "nowhere");
        let problem = problem(&Diagnostic::problem(Code::SyntaxError, label), |_| None);

        assert!(problem.location.is_none());
    }

    #[test]
    fn problem_when_help_then_message_has_all_text() {
        let label = Label::file(FileId::from_string("a.st"), "found it");
        let diagnostic = Diagnostic::problem(Code::SyntaxError, label).with_help("remove it");
        let expected = format!("{}: found it\nremove it", Code::SyntaxError.message());

        assert_eq!(problem(&diagnostic, |_| None).message, expected);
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
