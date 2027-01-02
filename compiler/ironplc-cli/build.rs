fn main() {
    // The CLI crate owns the command-line and language-server channels that
    // name library references to ignore (`REQ-CL-cli-*`), and the language
    // server's reading of TwinCAT files (`REQ-TPD-cli-*`) and task files
    // (`REQ-TTF-cli-*`), the compile option that writes OIP output
    // (`REQ-OIP-cli-*`), and the language server's answers about the history
    // of the variables (`REQ-VH-cli-*`).
    ironplc_spec_requirements_gen::generate(&[
        "ignored-library-references.md",
        "project-configuration.md",
        "twincat-project-discovery.md",
        "twincat-task-files.md",
        "oip-controller-module.md",
        "variable-history.md",
        // The MCP server reports what the command line does (`REQ-ARC-cli-*`).
        "mcp-server.md",
    ]);
}
