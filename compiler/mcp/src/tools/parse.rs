//! The `parse` MCP tool.
//!
//! Syntax-checks source files and returns diagnostics plus a best-effort
//! `structure` array describing the top-level declarations found.

use ironplc_parser::declarations::extract_declarations;
use ironplc_sources::{parse_source, FileType};
use serde::Serialize;

use super::common::{serialize_diagnostics, StructureEntry};
use super::project::{open_project, ProjectFiles};

/// Response returned by the `parse` tool.
#[derive(Debug, Serialize)]
pub struct ParseResponse {
    pub ok: bool,
    pub structure: Vec<StructureEntry>,
    pub diagnostics: Vec<serde_json::Value>,
}

/// Builds the parse response from raw inputs.
pub fn build_response<'a>(
    files: impl Into<ProjectFiles<'a>>,
    options_value: &serde_json::Value,
) -> ParseResponse {
    let project = match open_project(files, options_value) {
        Ok(project) => project,
        Err(errs) => {
            return ParseResponse {
                ok: false,
                structure: vec![],
                diagnostics: serialize_diagnostics(&errs),
            };
        }
    };

    let mut structure = Vec::new();
    let mut diagnostics = project.load_diagnostics().to_vec();

    for source in project.sources() {
        let file_id = source.file_id();
        // A name whose extension is not known is read as Structured Text, so
        // that a draft needs no particular name.
        let file_type = match source.file_type() {
            FileType::Unknown => FileType::StructuredText,
            known => known,
        };
        match parse_source(
            file_type,
            source.as_string(),
            file_id,
            project.compiler_options(),
        ) {
            Ok(library) => {
                for decl in extract_declarations(&library) {
                    structure.push(StructureEntry {
                        kind: decl.kind.to_string(),
                        name: decl.name,
                        file: file_id.to_string(),
                        start: decl.start,
                        end: decl.end,
                    });
                }
            }
            Err(diag) => {
                diagnostics.push(diag);
            }
        }
    }

    let ok = diagnostics.is_empty();

    ParseResponse {
        ok,
        structure,
        diagnostics: serialize_diagnostics(&diagnostics),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::common::SourceInput;
    use crate::tools::test_support::{
        ed2_options, source, unnamed_source, with_program, SYNTAX_ERROR_PROGRAM, VALID_PROGRAM,
    };

    #[test]
    fn build_response_when_valid_program_then_ok_true() {
        let resp = build_response(&source(VALID_PROGRAM), &ed2_options());
        assert!(resp.ok);
        assert!(resp.diagnostics.is_empty());
    }

    #[test]
    fn build_response_when_syntax_error_then_ok_false_with_diagnostics() {
        let resp = build_response(&source(SYNTAX_ERROR_PROGRAM), &ed2_options());
        assert!(!resp.ok);
        assert!(!resp.diagnostics.is_empty());
    }

    #[test]
    fn build_response_when_valid_program_then_structure_has_program() {
        let resp = build_response(&source(VALID_PROGRAM), &ed2_options());
        assert_eq!(resp.structure.len(), 1);
        assert_eq!(resp.structure[0].kind, "program");
        assert_eq!(resp.structure[0].name.as_deref(), Some("p"));
    }

    #[test]
    fn build_response_when_function_and_program_then_structure_has_both() {
        let sources = source(&with_program(
            "FUNCTION f : INT\nVAR_INPUT x : INT; END_VAR\nf := x;\nEND_FUNCTION",
        ));
        let resp = build_response(&sources, &ed2_options());
        assert_eq!(resp.structure.len(), 2);
        let kinds: Vec<&str> = resp.structure.iter().map(|s| s.kind.as_str()).collect();
        assert!(kinds.contains(&"function"));
        assert!(kinds.contains(&"program"));
    }

    #[test]
    fn build_response_when_function_block_then_structure_has_fb() {
        let sources = vec![SourceInput {
            name: "main.st".into(),
            content: "FUNCTION_BLOCK fb\nEND_FUNCTION_BLOCK".into(),
            project: None,
        }];
        let resp = build_response(&sources, &ed2_options());
        assert_eq!(resp.structure.len(), 1);
        assert_eq!(resp.structure[0].kind, "function_block");
        assert_eq!(resp.structure[0].name.as_deref(), Some("fb"));
    }

    #[test]
    fn build_response_when_type_declaration_then_structure_has_type() {
        let sources = vec![SourceInput {
            name: "main.st".into(),
            content: "TYPE\nMyEnum : (A, B, C);\nEND_TYPE".into(),
            project: None,
        }];
        let resp = build_response(&sources, &ed2_options());
        assert!(resp.ok, "expected ok, diagnostics: {:?}", resp.diagnostics);
        assert_eq!(resp.structure.len(), 1);
        assert_eq!(resp.structure[0].kind, "type");
    }

    #[test]
    fn build_response_when_invalid_sources_then_error_diagnostic() {
        let resp = build_response(&unnamed_source(), &ed2_options());
        assert!(!resp.ok);
        assert!(!resp.diagnostics.is_empty());
    }

    #[test]
    fn build_response_when_invalid_options_then_error_diagnostic() {
        let resp = build_response(&source(VALID_PROGRAM), &serde_json::json!({}));
        assert!(!resp.ok);
        assert!(!resp.diagnostics.is_empty());
    }

    #[test]
    fn build_response_when_multiple_sources_then_all_parsed() {
        let sources = vec![
            SourceInput {
                name: "a.st".into(),
                content: "PROGRAM a\nEND_PROGRAM".into(),
                project: None,
            },
            SourceInput {
                name: "b.st".into(),
                content: "PROGRAM b\nEND_PROGRAM".into(),
                project: None,
            },
        ];
        let resp = build_response(&sources, &ed2_options());
        assert!(resp.ok);
        assert_eq!(resp.structure.len(), 2);
    }

    #[test]
    fn build_response_when_valid_then_structure_has_byte_offsets() {
        let resp = build_response(&source(VALID_PROGRAM), &ed2_options());
        let entry = &resp.structure[0];
        // "PROGRAM p" — 'p' starts at byte 8
        assert_eq!(entry.start, 8);
    }

    #[test]
    fn build_response_when_twincat_file_then_declaration_in_it_listed() {
        let sources = [SourceInput {
            name: "FB_Motor.TcPOU".into(),
            content: r#"<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1"><POU Name="FB_Motor" Id="{0}">
<Declaration><![CDATA[FUNCTION_BLOCK FB_Motor VAR END_VAR]]></Declaration>
<Implementation><ST><![CDATA[]]></ST></Implementation></POU></TcPlcObject>"#
                .into(),
            project: None,
        }];

        let resp = build_response(&sources, &serde_json::json!({ "profile": "twincat" }));

        assert!(resp.ok, "{:?}", resp.diagnostics);
        assert_eq!(resp.structure[0].name.as_deref(), Some("FB_Motor"));
    }

    #[test]
    fn build_response_when_name_has_no_extension_then_read_as_structured_text() {
        let sources = [SourceInput {
            name: "draft".into(),
            content: VALID_PROGRAM.into(),
            project: None,
        }];

        assert!(build_response(&sources, &ed2_options()).ok);
    }
}
