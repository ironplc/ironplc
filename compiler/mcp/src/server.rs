//! MCP server handler for IronPLC.

use std::sync::{Arc, Mutex};

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{ContentBlock, ServerCapabilities, ServerConfig};
use rmcp::{tool, tool_handler, tool_router, ServerHandler};

use ironplc_sources::FileAccess;

use crate::cache::ContainerCache;
use crate::tools;
use crate::tools::common::ParseCheckInput;
use crate::tools::compile::CompileInput;
use crate::tools::container_drop::ContainerDropInput;
use crate::tools::explain_diagnostic::ExplainDiagnosticInput;
use crate::tools::pou_lineage::PouLineageInput;
use crate::tools::pou_scope::PouScopeInput;
use crate::tools::run::RunInput;
use crate::tools::symbols::SymbolsInput;

#[derive(Clone)]
pub struct IronPlcMcp {
    tool_router: ToolRouter<Self>,
    cache: Arc<Mutex<ContainerCache>>,
    /// The files on disk a tool may read; `None` when the user allowed no
    /// folder (REQ-STL-mcp-006).
    access: Option<Arc<FileAccess>>,
}

impl Default for IronPlcMcp {
    fn default() -> Self {
        Self {
            tool_router: Self::tool_router(),
            cache: Arc::new(Mutex::new(ContainerCache::new(
                crate::cache::DEFAULT_MAX_ENTRIES,
                crate::cache::DEFAULT_MAX_BYTES,
            ))),
            access: None,
        }
    }
}

impl IronPlcMcp {
    pub fn new() -> Self {
        Self::default()
    }

    /// A server whose tools may read the files on disk that `access` allows.
    pub fn with_access(access: FileAccess) -> Self {
        Self {
            access: (!access.folders().is_empty()).then(|| Arc::new(access)),
            ..Self::default()
        }
    }

    fn access(&self) -> Option<&FileAccess> {
        self.access.as_deref()
    }

    /// What an agent is told when it connects: the folders it may name in
    /// `paths`, because nothing else tells it.
    fn instructions(&self) -> String {
        let mut text = String::from("IronPLC MCP server \u{2014} IEC 61131-3 compiler tools.");
        match self.access() {
            Some(access) => {
                let folders: Vec<String> = access
                    .folders()
                    .iter()
                    .map(|folder| folder.display().to_string())
                    .collect();
                text.push_str(&format!(
                    " `paths` may name projects in: {}.",
                    folders.join(", ")
                ));
            }
            None => text.push_str(" This server may not read files, so send `sources`."),
        }
        text
    }
}

#[tool_router]
impl IronPlcMcp {
    /// Enumerates profiles, dialects, base sets and feature flags accepted in the `options` object.
    #[tool(
        name = "list_options",
        description = "Enumerates profiles, dialects, base sets and feature flags accepted in the options object of analysis and execution tools."
    )]
    fn list_options(&self) -> Result<ContentBlock, rmcp::ErrorData> {
        let response = tools::list_options::build_response();
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Look up the explanation for a problem code.
    #[tool(
        name = "explain_diagnostic",
        description = "Look up the human-readable explanation for a problem code (e.g. `P0042`). Call this before editing code in response to a diagnostic you do not fully understand."
    )]
    fn explain_diagnostic(
        &self,
        Parameters(input): Parameters<ExplainDiagnosticInput>,
    ) -> Result<ContentBlock, rmcp::ErrorData> {
        let response = tools::explain_diagnostic::build_response(&input.code);
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Syntax check only.
    #[tool(
        name = "parse",
        description = "Syntax check only. Use while drafting to confirm the source tokenizes and parses. Do NOT use this to validate a change -- it does not catch type errors, undeclared symbols, or any other semantic rule. Call `check` for that."
    )]
    fn parse(&self, params: Parameters<ParseCheckInput>) -> Result<ContentBlock, rmcp::ErrorData> {
        let input = params.0;
        let response =
            tools::parse::build_response(input.files.with_access(self.access()), &input.options);
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Primary validator.
    #[tool(
        name = "check",
        description = "Primary validator. Runs parse and full semantic analysis and returns structured diagnostics. ALWAYS run this before reporting success to the user and before calling `compile` or `run`. Self-heal by reading the returned diagnostics, fixing the code, and calling `check` again. Call `explain_diagnostic` to understand any unfamiliar problem code BEFORE editing the source."
    )]
    fn check(&self, params: Parameters<ParseCheckInput>) -> Result<ContentBlock, rmcp::ErrorData> {
        let input = params.0;
        let response =
            tools::check::build_response(input.files.with_access(self.access()), &input.options);
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Full symbol table extraction.
    #[tool(
        name = "symbols",
        description = "Full symbol table for a set of sources. Large responses are capped \u{2014} prefer the `pou` filter or one of the context tools (`pou_scope`, `project_io`, `types_all`) when you only need part of the answer."
    )]
    fn symbols(
        &self,
        Parameters(input): Parameters<SymbolsInput>,
    ) -> Result<ContentBlock, rmcp::ErrorData> {
        let response = tools::symbols::build_response(
            input.files.with_access(self.access()),
            &input.options,
            input.pou.as_deref(),
        );
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Project manifest: files, POU names, and UDTs grouped by kind.
    #[tool(
        name = "project_manifest",
        description = "Flat summary of what is declared across the supplied sources: file names, Program/Function/Function-Block names, and user-defined types grouped by kind (enumerations, structures, arrays, subranges, aliases, strings, references). Use this to orient yourself in an unfamiliar project before calling `symbols` or `pou_scope`."
    )]
    fn project_manifest(
        &self,
        Parameters(input): Parameters<ParseCheckInput>,
    ) -> Result<ContentBlock, rmcp::ErrorData> {
        let response = tools::project_manifest::build_response(
            input.files.with_access(self.access()),
            &input.options,
        );
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Project I/O: inputs the caller can drive, outputs it can observe.
    #[tool(
        name = "project_io",
        description = "Inputs the caller can drive and outputs the caller can observe, for planning a `run` call. This is the right tool to call before constructing `stimuli` or deciding which variables to `trace`."
    )]
    fn project_io(
        &self,
        Parameters(input): Parameters<ParseCheckInput>,
    ) -> Result<ContentBlock, rmcp::ErrorData> {
        let response = tools::project_io::build_response(
            input.files.with_access(self.access()),
            &input.options,
        );
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Variables visible to a single POU.
    #[tool(
        name = "pou_scope",
        description = "Every variable visible to a single POU. Prefer this over `symbols` when editing one POU."
    )]
    fn pou_scope(
        &self,
        Parameters(input): Parameters<PouScopeInput>,
    ) -> Result<ContentBlock, rmcp::ErrorData> {
        let response = tools::pou_scope::build_response(
            input.files.with_access(self.access()),
            &input.options,
            &input.pou,
        );
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Upstream and downstream POU dependencies.
    #[tool(
        name = "pou_lineage",
        description = "Upstream and downstream POU dependencies, including standard library POUs, each tagged with whether it comes from the supplied sources or the standard library. Use this to decide which other POUs to pull into context before editing one."
    )]
    fn pou_lineage(
        &self,
        Parameters(input): Parameters<PouLineageInput>,
    ) -> Result<ContentBlock, rmcp::ErrorData> {
        let response = tools::pou_lineage::build_response(
            input.files.with_access(self.access()),
            &input.options,
            &input.pou,
        );
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Every user-defined type with kind-specific detail fields.
    #[tool(
        name = "types_all",
        description = "Every user-defined type with enough detail to reference a field or enum value without re-reading the source."
    )]
    fn types_all(
        &self,
        Parameters(input): Parameters<ParseCheckInput>,
    ) -> Result<ContentBlock, rmcp::ErrorData> {
        let response = tools::types_all::build_response(
            input.files.with_access(self.access()),
            &input.options,
        );
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Full pipeline: parse, semantic analysis, and codegen.
    #[tool(
        name = "compile",
        description = "Only call this when you need a compiled artifact to `run`. For validation, call `check` instead \u{2014} `check` is faster, produces the same diagnostics, and does not incur codegen cost. A failing `compile` does not give you any information that a failing `check` would not."
    )]
    async fn compile(
        &self,
        Parameters(input): Parameters<CompileInput>,
    ) -> Result<ContentBlock, rmcp::ErrorData> {
        let response = tools::compile::build_response(
            input.files.with_access(self.access()),
            &input.options,
            input.include_bytes,
            &self.cache,
        );
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Explicitly releases a compiled container from the cache.
    #[tool(
        name = "container_drop",
        description = "Explicitly releases a compiled container from the cache. Not usually necessary \u{2014} the cache evicts on LRU pressure \u{2014} but available for long-running connections."
    )]
    async fn container_drop(
        &self,
        Parameters(input): Parameters<ContainerDropInput>,
    ) -> Result<ContentBlock, rmcp::ErrorData> {
        let response = tools::container_drop::build_response(&input.container_id, &self.cache);
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }

    /// Executes a compiled container in the IronPLC VM.
    #[tool(
        name = "run",
        description = "Executes a compiled container in the IronPLC VM for a bounded simulated duration and returns a trace of observed variables. Call `check` until it returns `ok:true`, then `compile` to obtain a `container_id`, then `run`. In this milestone the tool supports `every_cycle` trace mode without stimuli; supply `variables` (fully-qualified names) or `trace_outputs:true` to capture outputs."
    )]
    async fn run(
        &self,
        Parameters(input): Parameters<RunInput>,
    ) -> Result<ContentBlock, rmcp::ErrorData> {
        let response = tools::run::build_response(&input, &self.cache);
        let json = serde_json::to_string(&response)
            .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))?;
        Ok(ContentBlock::text(json))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for IronPlcMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(self.instructions())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_when_get_info_then_returns_server_name() {
        let server = IronPlcMcp::new();
        let info = server.get_info();
        assert!(info.instructions.is_some());
    }

    /// Some MCP clients (e.g. OpenCode) reject a boolean JSON schema used as a
    /// `properties` or `items` value and fail to load the entire tool list. This
    /// guards against schemars regressing a `serde_json::Value` field to its
    /// default rendering — the boolean schema `true` — which previously broke
    /// OpenCode connectivity (see integrations/opencode).
    #[test]
    fn server_when_listing_tools_then_no_schema_is_boolean() {
        let router = IronPlcMcp::tool_router();
        for tool in router.list_all() {
            let schema = serde_json::Value::Object((*tool.input_schema).clone());
            let offenders = find_boolean_schemas(&schema, &tool.name);
            assert!(
                offenders.is_empty(),
                "tool `{}` advertises boolean schema(s) that MCP clients reject: {:?}",
                tool.name,
                offenders
            );
        }
    }

    /// Returns the paths of any boolean schemas found in `properties`, `items`,
    /// or `$defs` positions, recursively.
    fn find_boolean_schemas(node: &serde_json::Value, path: &str) -> Vec<String> {
        let mut out = Vec::new();
        let Some(obj) = node.as_object() else {
            return out;
        };
        if let Some(props) = obj.get("properties").and_then(|v| v.as_object()) {
            for (key, value) in props {
                let child = format!("{path}.properties.{key}");
                if value.is_boolean() {
                    out.push(child);
                } else {
                    out.extend(find_boolean_schemas(value, &child));
                }
            }
        }
        if let Some(items) = obj.get("items") {
            let child = format!("{path}.items");
            if items.is_boolean() {
                out.push(child);
            } else {
                out.extend(find_boolean_schemas(items, &child));
            }
        }
        if let Some(defs) = obj.get("$defs").and_then(|v| v.as_object()) {
            for (key, value) in defs {
                out.extend(find_boolean_schemas(value, &format!("{path}.$defs.{key}")));
            }
        }
        out
    }
}
