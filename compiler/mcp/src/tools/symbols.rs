use ironplc_analyzer::extractors::{
    FunctionBlockSymbol as FunctionBlockView, FunctionSymbolView, ProgramSymbol as ProgramView,
    TypeSymbolView, VariableDirection, VariableSymbol,
};
use ironplc_analyzer::semantic_type::{ParameterType, SemanticFunctionParameter};
use ironplc_analyzer::value_type::spelling;
use ironplc_analyzer::SemanticContext;
use ironplc_dsl::common::{GenericTypeName, LocationPrefix};
use ironplc_dsl::core::{Id, SourceSpan};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::serialize_diagnostics;
use super::project::{open_project, FilesInput, ProjectFiles};

const MAX_RESPONSE_BYTES: usize = 256 * 1024;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SymbolsInput {
    #[serde(flatten)]
    pub files: FilesInput,
    /// Compiler options (dialect + optional feature-flag overrides).
    #[schemars(schema_with = "super::common::options_schema")]
    pub options: serde_json::Value,
    #[serde(default)]
    pub pou: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SymbolsResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<bool>,
    pub programs: Vec<ProgramSymbol>,
    pub functions: Vec<FunctionSymbol>,
    pub function_blocks: Vec<FunctionBlockSymbol>,
    pub types: Vec<TypeSymbol>,
    pub truncated: bool,
    pub diagnostics: Vec<serde_json::Value>,
}

#[derive(Debug, Serialize)]
pub struct ProgramSymbol {
    pub name: String,
    pub variables: Vec<VariableInfo>,
}

#[derive(Debug, Serialize)]
pub struct FunctionSymbol {
    pub name: String,
    pub return_type: String,
    pub parameters: Vec<VariableInfo>,
}

#[derive(Debug, Serialize)]
pub struct FunctionBlockSymbol {
    pub name: String,
    pub variables: Vec<VariableInfo>,
}

#[derive(Debug, Serialize)]
pub struct VariableInfo {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: String,
    pub direction: String,
    pub address: Option<String>,
    pub external: bool,
}

#[derive(Debug, Serialize)]
pub struct TypeSymbol {
    pub name: String,
    pub kind: String,
}

pub fn build_response<'a>(
    files: impl Into<ProjectFiles<'a>>,
    options_value: &serde_json::Value,
    pou_filter: Option<&str>,
) -> SymbolsResponse {
    let mut project = match open_project(files, options_value) {
        Ok(project) => project,
        Err(errs) => {
            return empty_response(false, None, false, serialize_diagnostics(&errs));
        }
    };

    let diagnostics_json = serialize_diagnostics(&project.semantic());

    let has_errors = diagnostics_json
        .iter()
        .any(|d| d["severity"].as_str() == Some("error"));

    let context = match project.semantic_context() {
        Some(ctx) if !has_errors => ctx,
        _ => {
            return empty_response(false, None, false, diagnostics_json);
        }
    };

    // An activated library's declarations are listed only when asked for by
    // name: they are not the project's (REQ-ARC-mcp-016).
    let listed =
        |span: &SourceSpan| pou_filter.is_some() || !project.is_library_file(&span.file_id);

    let mut programs: Vec<ProgramSymbol> = context
        .programs()
        .iter()
        .filter(|p| listed(&p.info.span))
        .map(|p| map_program(context, p))
        .collect();
    let mut functions: Vec<FunctionSymbol> = context
        .user_defined_functions()
        .iter()
        .filter(|f| listed(&f.signature.span))
        .map(|function| map_function(context, function))
        .collect();
    let mut function_blocks: Vec<FunctionBlockSymbol> = context
        .function_blocks()
        .iter()
        .filter(|fb| listed(&fb.info.span))
        .map(|fb| map_function_block(context, fb))
        .collect();
    let mut types: Vec<TypeSymbol> = context
        .user_defined_types()
        .iter()
        .filter(|t| listed(&t.name.id.span))
        .map(map_type)
        .collect();

    if let Some(pou_name) = pou_filter {
        return apply_pou_filter(
            pou_name,
            &mut programs,
            &mut functions,
            &mut function_blocks,
            &mut types,
            diagnostics_json,
        );
    }

    let response = SymbolsResponse {
        ok: true,
        found: None,
        programs,
        functions,
        function_blocks,
        types,
        truncated: false,
        diagnostics: diagnostics_json,
    };

    if let Ok(json) = serde_json::to_string(&response) {
        if json.len() > MAX_RESPONSE_BYTES {
            return empty_response(
                false,
                None,
                true,
                vec![serde_json::json!({
                    "code": "P8001",
                    "message": "Response exceeds 256 KiB limit. Use the `pou` filter or a context tool (`pou_scope`, `project_io`, `types_all`) instead.",
                    "severity": "error",
                    "file": "",
                    "start": 0,
                    "end": 0
                })],
            );
        }
    }

    response
}

fn map_program(context: &SemanticContext, view: &ProgramView<'_>) -> ProgramSymbol {
    ProgramSymbol {
        name: view.name.to_string(),
        variables: view
            .variables
            .iter()
            .map(|v| map_variable(context, v))
            .collect(),
    }
}

fn map_function_block(
    context: &SemanticContext,
    view: &FunctionBlockView<'_>,
) -> FunctionBlockSymbol {
    FunctionBlockSymbol {
        name: view.name.to_string(),
        variables: view
            .variables
            .iter()
            .map(|v| map_variable(context, v))
            .collect(),
    }
}

fn map_function(context: &SemanticContext, view: &FunctionSymbolView<'_>) -> FunctionSymbol {
    let parameters: Vec<VariableInfo> = view
        .parameters()
        .map(|p| VariableInfo {
            name: p.param.name.to_string(),
            type_name: parameter_type_name(context, p.param),
            direction: p.direction.as_str().to_string(),
            address: None,
            external: false,
        })
        .collect();
    FunctionSymbol {
        name: view.signature.name.to_string(),
        return_type: view
            .return_type_name()
            .map(|t| t.to_string())
            .unwrap_or_default(),
        parameters,
    }
}

fn map_type(view: &TypeSymbolView<'_>) -> TypeSymbol {
    TypeSymbol {
        name: view.name.to_string(),
        kind: view.kind.as_str().to_string(),
    }
}

/// The type a function's parameter is declared with, as Structured Text
/// writes it; a `REF_TO` parameter by the type it references.
fn parameter_type_name(context: &SemanticContext, param: &SemanticFunctionParameter) -> String {
    match &param.param_type {
        ParameterType::Type(id) => {
            let types = context.types();
            let id = match param.is_reference {
                true => types.referenced_type(*id).unwrap_or(*id),
                false => *id,
            };
            spelling(types, id)
        }
        ParameterType::Generic(generic) => {
            <Id as From<GenericTypeName>>::from(generic.clone()).to_string()
        }
        ParameterType::Unresolved(name) => name.to_string(),
    }
}

fn map_variable(context: &SemanticContext, var: &VariableSymbol<'_>) -> VariableInfo {
    let direction = var.direction;
    let external = matches!(
        direction,
        VariableDirection::In
            | VariableDirection::InOut
            | VariableDirection::External
            | VariableDirection::Global
    ) || var
        .info
        .address
        .as_ref()
        .is_some_and(|addr| addr.location == LocationPrefix::I);
    VariableInfo {
        name: var.name.to_string(),
        type_name: context
            .variable_type_name(var.info)
            .map(|t| t.to_string())
            .unwrap_or_default(),
        direction: direction.as_str().to_string(),
        address: var.info.address_text(),
        external,
    }
}

fn apply_pou_filter(
    pou_name: &str,
    programs: &mut Vec<ProgramSymbol>,
    functions: &mut Vec<FunctionSymbol>,
    function_blocks: &mut Vec<FunctionBlockSymbol>,
    types: &mut Vec<TypeSymbol>,
    diagnostics: Vec<serde_json::Value>,
) -> SymbolsResponse {
    let pou_lower = pou_name.to_lowercase();

    let matched_program = programs
        .iter()
        .position(|p| p.name.to_lowercase() == pou_lower);
    let matched_function = functions
        .iter()
        .position(|f| f.name.to_lowercase() == pou_lower);
    let matched_fb = function_blocks
        .iter()
        .position(|fb| fb.name.to_lowercase() == pou_lower);

    if matched_program.is_none() && matched_function.is_none() && matched_fb.is_none() {
        let mut diags = diagnostics;
        diags.push(serde_json::json!({
            "code": "P8001",
            "message": format!("No POU named '{}' found.", pou_name),
            "severity": "error",
            "file": "",
            "start": 0,
            "end": 0
        }));
        return empty_response(false, Some(false), false, diags);
    }

    let mut referenced_types = std::collections::HashSet::new();

    let filtered_programs = if let Some(idx) = matched_program {
        let p = programs.swap_remove(idx);
        for v in &p.variables {
            if !v.type_name.is_empty() {
                referenced_types.insert(v.type_name.to_lowercase());
            }
        }
        vec![p]
    } else {
        vec![]
    };

    let filtered_functions = if let Some(idx) = matched_function {
        let f = functions.swap_remove(idx);
        if !f.return_type.is_empty() {
            referenced_types.insert(f.return_type.to_lowercase());
        }
        for v in &f.parameters {
            if !v.type_name.is_empty() {
                referenced_types.insert(v.type_name.to_lowercase());
            }
        }
        vec![f]
    } else {
        vec![]
    };

    let filtered_fbs = if let Some(idx) = matched_fb {
        let fb = function_blocks.swap_remove(idx);
        for v in &fb.variables {
            if !v.type_name.is_empty() {
                referenced_types.insert(v.type_name.to_lowercase());
            }
        }
        vec![fb]
    } else {
        vec![]
    };

    let filtered_types: Vec<TypeSymbol> = types
        .drain(..)
        .filter(|t| referenced_types.contains(&t.name.to_lowercase()))
        .collect();

    SymbolsResponse {
        ok: true,
        found: Some(true),
        programs: filtered_programs,
        functions: filtered_functions,
        function_blocks: filtered_fbs,
        types: filtered_types,
        truncated: false,
        diagnostics,
    }
}

fn empty_response(
    ok: bool,
    found: Option<bool>,
    truncated: bool,
    diagnostics: Vec<serde_json::Value>,
) -> SymbolsResponse {
    SymbolsResponse {
        ok,
        found,
        programs: vec![],
        functions: vec![],
        function_blocks: vec![],
        types: vec![],
        truncated,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::common::SourceInput;
    use crate::tools::test_support::{
        ed2_options, source, unnamed_source, ENUM_TYPE_PROGRAM, PROGRAM_WITH_VAR,
        SEMANTIC_ERROR_PROGRAM, VALID_PROGRAM,
    };

    #[test]
    fn build_response_when_valid_program_then_ok_true() {
        let resp = build_response(&source(VALID_PROGRAM), &ed2_options(), None);
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
    }

    #[test]
    fn build_response_when_variable_of_user_type_then_type_is_its_name() {
        let src = "TYPE Point : STRUCT x : INT; END_STRUCT; END_TYPE\nPROGRAM p\nVAR pt : Point; END_VAR\nEND_PROGRAM";
        let resp = build_response(&source(src), &ed2_options(), None);
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert_eq!(resp.programs[0].variables[0].type_name, "Point");
    }

    #[test]
    fn build_response_when_variable_of_inline_array_then_type_is_empty() {
        let src = "PROGRAM p\nVAR a : ARRAY[1..2] OF INT; END_VAR\nEND_PROGRAM";
        let resp = build_response(&source(src), &ed2_options(), None);
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert_eq!(resp.programs[0].variables[0].type_name, "");
    }

    #[test]
    fn build_response_when_program_with_vars_then_variables_populated() {
        let resp = build_response(&source(PROGRAM_WITH_VAR), &ed2_options(), None);
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert_eq!(resp.programs.len(), 1);
        assert_eq!(resp.programs[0].name, "p");
        assert!(!resp.programs[0].variables.is_empty());
    }

    #[test]
    fn build_response_when_var_input_then_direction_is_in() {
        let sources = vec![SourceInput {
            name: "main.st".into(),
            content:
                "FUNCTION_BLOCK fb\nVAR_INPUT x : INT; END_VAR\nEND_FUNCTION_BLOCK\nPROGRAM p\nVAR inst : fb; END_VAR\nEND_PROGRAM"
                    .into(),
            project: None,
        }];
        let resp = build_response(&sources, &ed2_options(), None);
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        let fb = resp
            .function_blocks
            .iter()
            .find(|fb| fb.name == "fb")
            .unwrap();
        let var = fb.variables.iter().find(|v| v.name == "x").unwrap();
        assert_eq!(var.direction, "In");
        assert!(var.external);
    }

    #[test]
    fn build_response_when_local_var_then_direction_is_local() {
        let resp = build_response(&source(PROGRAM_WITH_VAR), &ed2_options(), None);
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        let var = &resp.programs[0].variables[0];
        assert_eq!(var.direction, "Local");
        assert!(!var.external);
    }

    #[test]
    fn build_response_when_function_then_return_type_and_params() {
        let sources = vec![SourceInput {
            name: "main.st".into(),
            content:
                "FUNCTION f : INT\nVAR_INPUT a : INT; END_VAR\nf := a;\nEND_FUNCTION\nPROGRAM p\nVAR r : INT; END_VAR\nr := f(a := 1);\nEND_PROGRAM"
                    .into(),
            project: None,
        }];
        let resp = build_response(&sources, &ed2_options(), None);
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert!(!resp.functions.is_empty());
        let func = &resp.functions[0];
        assert_eq!(func.name, "f");
        assert_eq!(func.return_type, "INT");
        assert_eq!(func.parameters.len(), 1);
        assert_eq!(func.parameters[0].direction, "In");
    }

    #[test]
    fn build_response_when_enum_type_then_types_has_enumeration() {
        let resp = build_response(&source(ENUM_TYPE_PROGRAM), &ed2_options(), None);
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        let t = resp.types.iter().find(|t| t.name == "MyEnum").unwrap();
        assert_eq!(t.kind, "enumeration");
    }

    #[test]
    fn build_response_when_pou_filter_then_narrowed_response() {
        let sources = vec![SourceInput {
            name: "main.st".into(),
            content: "PROGRAM a\nEND_PROGRAM\nPROGRAM b\nVAR x : INT; END_VAR\nEND_PROGRAM".into(),
            project: None,
        }];
        let resp = build_response(&sources, &ed2_options(), Some("b"));
        assert!(resp.ok, "diagnostics: {:?}", resp.diagnostics);
        assert_eq!(resp.found, Some(true));
        assert_eq!(resp.programs.len(), 1);
        assert_eq!(resp.programs[0].name, "b");
    }

    #[test]
    fn build_response_when_pou_filter_unknown_then_found_false() {
        let resp = build_response(&source(VALID_PROGRAM), &ed2_options(), Some("nonexistent"));
        assert!(!resp.ok);
        assert_eq!(resp.found, Some(false));
    }

    #[test]
    fn build_response_when_semantic_error_then_ok_false() {
        let resp = build_response(&source(SEMANTIC_ERROR_PROGRAM), &ed2_options(), None);
        assert!(!resp.ok);
        assert!(!resp.diagnostics.is_empty());
    }

    #[test]
    fn build_response_when_invalid_sources_then_error_diagnostic() {
        let resp = build_response(&unnamed_source(), &ed2_options(), None);
        assert!(!resp.ok);
    }

    #[test]
    fn build_response_when_invalid_options_then_error_diagnostic() {
        let resp = build_response(&source(VALID_PROGRAM), &serde_json::json!({}), None);
        assert!(!resp.ok);
    }
}
