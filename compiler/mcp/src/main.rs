//! Entry point for the IronPLC MCP server.

use std::path::PathBuf;

use clap::Parser;
use ironplc_sources::FileAccess;

/// IronPLC Model Context Protocol server.
#[derive(Parser, Debug)]
#[command(name = "ironplcmcp", version, about)]
struct Args {
    /// Let tools read the projects in this folder, and below it, from disk.
    /// Repeat the option to allow several folders. Without it, tools read no
    /// project from disk.
    #[arg(long = "allow-dir", value_name = "DIR")]
    allow_dirs: Vec<PathBuf>,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), String> {
    let args = Args::parse();
    ironplc_mcp::logging::init();
    let access =
        FileAccess::within(&args.allow_dirs).map_err(|e| format!("Invalid --allow-dir {e}"))?;
    ironplc_mcp::run_server(access).await
}
