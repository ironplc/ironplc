//! The `project_manifest` MCP tool.
//!
//! Returns a flat summary of what is declared across the supplied sources:
//! file names, Program / Function / Function Block names, and user-defined
//! types grouped by kind. Implements REQ-TOL-mcp-200 and REQ-TOL-mcp-201.

use ironplc_analyzer::{SemanticContext, SemanticType};
use ironplc_dsl::core::SourceSpan;
use serde::Serialize;

use super::common::serialize_diagnostics;
use super::project::{open_project, OpenProject, ProjectFiles};

/// Response returned by the `project_manifest` tool.
#[derive(Debug, Serialize)]
pub struct ProjectManifestResponse {
    pub ok: bool,
    pub files: Vec<String>,
    pub programs: Vec<String>,
    pub functions: Vec<String>,
    pub function_blocks: Vec<String>,
    pub enumerations: Vec<String>,
    pub structures: Vec<String>,
    pub arrays: Vec<String>,
    pub subranges: Vec<String>,
    pub aliases: Vec<String>,
    pub strings: Vec<String>,
    pub references: Vec<String>,
    pub diagnostics: Vec<serde_json::Value>,
}

impl ProjectManifestResponse {
    fn empty(ok: bool, files: Vec<String>, diagnostics: Vec<serde_json::Value>) -> Self {
        Self {
            ok,
            files,
            programs: vec![],
            functions: vec![],
            function_blocks: vec![],
            enumerations: vec![],
            structures: vec![],
            arrays: vec![],
            subranges: vec![],
            aliases: vec![],
            strings: vec![],
            references: vec![],
            diagnostics,
        }
    }
}

/// Builds the `project_manifest` response from raw inputs.
pub fn build_response<'a>(
    files: impl Into<ProjectFiles<'a>>,
    options_value: &serde_json::Value,
) -> ProjectManifestResponse {
    let mut project = match open_project(files, options_value) {
        Ok(project) => project,
        Err(errs) => {
            return ProjectManifestResponse::empty(false, vec![], serialize_diagnostics(&errs));
        }
    };

    let files = project.file_names();

    let diagnostics_json = serialize_diagnostics(&project.semantic());

    let has_errors = diagnostics_json
        .iter()
        .any(|d| d["severity"].as_str() == Some("error"));

    // REQ-TOL-mcp-201: always attempt to populate a partial manifest. `semantic_context()`
    // is set by `MemoryBackedProject::semantic()` even when analysis fails, as long
    // as a context could be built from what the parser recognized.
    let context = match project.semantic_context() {
        Some(ctx) => ctx,
        None => {
            let mut sorted_files = files;
            sorted_files.sort();
            return ProjectManifestResponse::empty(!has_errors, sorted_files, diagnostics_json);
        }
    };

    let mut response = populate(&project, context, files, diagnostics_json);
    response.ok = !has_errors;
    response
}

fn populate(
    project: &OpenProject,
    context: &SemanticContext,
    files: Vec<String>,
    diagnostics: Vec<serde_json::Value>,
) -> ProjectManifestResponse {
    let mut files = files;
    files.sort();

    // What an activated library declares is not the project's
    // (REQ-ARC-mcp-016).
    let is_own = |span: &SourceSpan| !project.is_library_file(&span.file_id);

    let mut programs: Vec<String> = context
        .symbols()
        .get_programs()
        .into_iter()
        .filter(|(_, info)| is_own(&info.span))
        .map(|(name, _)| name.to_string())
        .collect();
    programs.sort();

    let mut function_blocks: Vec<String> = context
        .symbols()
        .get_function_blocks()
        .into_iter()
        .filter(|(_, info)| is_own(&info.span))
        .map(|(name, _)| name.to_string())
        .collect();
    function_blocks.sort();

    let mut functions: Vec<String> = context
        .functions()
        .iter_user_defined()
        .filter(|(_, signature)| is_own(&signature.span))
        .map(|(name, _)| name.clone())
        .collect();
    functions.sort();

    let mut enumerations = Vec::new();
    let mut structures = Vec::new();
    let mut arrays = Vec::new();
    let mut subranges = Vec::new();
    let mut aliases = Vec::new();
    let mut strings = Vec::new();
    let mut references = Vec::new();

    for (name, attrs) in context.types().iter_user_defined() {
        if !is_own(&name.id.span) {
            continue;
        }
        let bucket = match &attrs.representation {
            SemanticType::Enumeration { .. } => &mut enumerations,
            SemanticType::Structure { .. } => &mut structures,
            SemanticType::Array { .. } => &mut arrays,
            SemanticType::Subrange { .. } => &mut subranges,
            SemanticType::String { .. } => &mut strings,
            SemanticType::Reference { .. } => &mut references,
            _ => &mut aliases,
        };
        bucket.push(name.to_string());
    }

    enumerations.sort();
    structures.sort();
    arrays.sort();
    subranges.sort();
    aliases.sort();
    strings.sort();
    references.sort();

    ProjectManifestResponse {
        ok: true,
        files,
        programs,
        functions,
        function_blocks,
        enumerations,
        structures,
        arrays,
        subranges,
        aliases,
        strings,
        references,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::common::SourceInput;
    use crate::tools::test_support::{
        ed2_options, source, unnamed_source, with_program, ENUM_TYPE_PROGRAM,
        SEMANTIC_ERROR_PROGRAM, VALID_PROGRAM,
    };

    #[test]
    fn build_response_when_valid_program_then_ok_true() {
        let resp = build_response(&source(VALID_PROGRAM), &ed2_options());
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert_eq!(resp.programs, vec!["p".to_string()]);
        assert_eq!(resp.files, vec!["main.st".to_string()]);
    }

    #[test]
    fn build_response_when_function_block_then_in_function_blocks() {
        let sources = vec![SourceInput {
            name: "main.st".into(),
            content:
                "FUNCTION_BLOCK fb\nEND_FUNCTION_BLOCK\nPROGRAM p\nVAR i : fb; END_VAR\nEND_PROGRAM"
                    .into(),
            project: None,
        }];
        let resp = build_response(&sources, &ed2_options());
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert!(resp.function_blocks.contains(&"fb".to_string()));
    }

    #[test]
    fn build_response_when_function_then_in_functions() {
        let sources = vec![SourceInput {
            name: "main.st".into(),
            content: "FUNCTION f : INT\nVAR_INPUT a : INT; END_VAR\nf := a;\nEND_FUNCTION\nPROGRAM p\nVAR r : INT; END_VAR\nr := f(a := 1);\nEND_PROGRAM".into(),
            project: None,
        }];
        let resp = build_response(&sources, &ed2_options());
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert!(resp.functions.contains(&"f".to_string()));
    }

    #[test]
    fn build_response_when_enum_type_then_in_enumerations() {
        let resp = build_response(&source(ENUM_TYPE_PROGRAM), &ed2_options());
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert!(resp.enumerations.contains(&"MyEnum".to_string()));
    }

    #[test]
    fn build_response_when_struct_type_then_in_structures() {
        let sources = source(&with_program(
            "TYPE MyStruct : STRUCT a : INT; b : REAL; END_STRUCT; END_TYPE",
        ));
        let resp = build_response(&sources, &ed2_options());
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert!(resp.structures.contains(&"MyStruct".to_string()));
    }

    #[test]
    fn build_response_when_alias_and_string_types_then_in_aliases_and_strings() {
        let sources = source(&with_program(
            "TYPE Flag : BOOL; Label : STRING[10]; END_TYPE",
        ));
        let resp = build_response(&sources, &ed2_options());
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert_eq!(resp.aliases, vec!["Flag".to_string()]);
        assert_eq!(resp.strings, vec!["Label".to_string()]);
    }

    #[test]
    fn build_response_when_multiple_files_then_all_listed() {
        let sources = vec![
            SourceInput {
                name: "b.st".into(),
                content: "PROGRAM b\nEND_PROGRAM".into(),
                project: None,
            },
            SourceInput {
                name: "a.st".into(),
                content: "PROGRAM a\nEND_PROGRAM".into(),
                project: None,
            },
        ];
        let resp = build_response(&sources, &ed2_options());
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert_eq!(resp.files, vec!["a.st".to_string(), "b.st".to_string()]);
        assert_eq!(resp.programs, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn build_response_when_semantic_error_then_ok_false() {
        let resp = build_response(&source(SEMANTIC_ERROR_PROGRAM), &ed2_options());
        assert!(!resp.ok);
        assert!(!resp.diagnostics.is_empty());
    }

    #[test]
    fn build_response_when_semantic_error_then_partial_manifest_preserved() {
        // REQ-TOL-mcp-201: semantic failure must still return whatever the
        // analyzer recognized.
        let resp = build_response(&source(SEMANTIC_ERROR_PROGRAM), &ed2_options());
        assert!(!resp.ok);
        assert_eq!(resp.files, vec!["main.st".to_string()]);
        // The program `p` was recognized even though semantic analysis failed.
        assert!(resp.programs.contains(&"p".to_string()));
    }

    #[test]
    fn build_response_when_invalid_sources_then_error_diagnostic() {
        let resp = build_response(&unnamed_source(), &ed2_options());
        assert!(!resp.ok);
        assert!(resp.diagnostics.iter().any(|d| d["code"] == "P8001"));
    }

    #[test]
    fn build_response_when_invalid_options_then_error_diagnostic() {
        let resp = build_response(&source(VALID_PROGRAM), &serde_json::json!({}));
        assert!(!resp.ok);
        assert!(resp.diagnostics.iter().any(|d| d["code"] == "P8001"));
    }

    #[test]
    fn build_response_when_valid_program_then_lists_sorted() {
        let sources = vec![SourceInput {
            name: "main.st".into(),
            content: "PROGRAM charlie\nEND_PROGRAM\nPROGRAM alpha\nEND_PROGRAM\nPROGRAM bravo\nEND_PROGRAM".into(),
            project: None,
        }];
        let resp = build_response(&sources, &ed2_options());
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert_eq!(
            resp.programs,
            vec![
                "alpha".to_string(),
                "bravo".to_string(),
                "charlie".to_string(),
            ]
        );
    }
}
