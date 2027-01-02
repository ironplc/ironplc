//! IronPLC MCP server library.
//!
//! Exposes IEC 61131-3 compiler capabilities as MCP tools over stdio transport.

pub mod cache;
pub mod logging;
pub mod runner;
pub mod server;
pub mod tools;

// Spec conformance testing infrastructure (test-only)
#[cfg(test)]
mod spec_requirements {
    include!(concat!(env!("OUT_DIR"), "/spec_requirements.rs"));
}
#[cfg(test)]
mod spec_conformance;

// Behavioral conformance for compiler feature flags: proves each `--allow-*`
// flag gates real accept/reject behavior on identical source, and (via a
// completeness meta-test) that every flag has such a fixture. Replaces
// count-based coupling in the `list_options` tests.
#[cfg(test)]
mod feature_flag_conformance;

use rmcp::ServiceExt;
use server::IronPlcMcp;

use ironplc_sources::FileAccess;

/// Runs the MCP server over stdin/stdout until the client disconnects. Its
/// tools may read the files on disk that `access` allows.
pub async fn run_server(access: FileAccess) -> Result<(), String> {
    let service = IronPlcMcp::with_access(access);
    let transport = rmcp::transport::io::stdio();
    let server = service
        .serve(transport)
        .await
        .map_err(|e| format!("Failed to start MCP server: {e}"))?;
    server
        .waiting()
        .await
        .map_err(|e| format!("MCP server error: {e}"))?;
    Ok(())
}
