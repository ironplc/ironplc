fn main() {
    // The sources crate owns the compatibility-library loader, the on-disk
    // package format, TwinCAT project discovery and TwinCAT task files, so it
    // enforces those design docs' `sources`-slugged requirements
    // (`REQ-CL-sources-*`, `REQ-LF-sources-*`, `REQ-TPD-sources-*` and
    // `REQ-TTF-sources-*`), including the ignored library references the CLI
    // and language server pass to resolution.
    ironplc_spec_requirements_gen::generate(&[
        "compatibility-libraries.md",
        "compatibility-library-format.md",
        "ignored-library-references.md",
        "project-configuration.md",
        "twincat-project-discovery.md",
        "twincat-task-files.md",
        // The folders that loading a project may read (`REQ-ARC-sources-*`).
        "mcp-server.md",
        // Base sets and library definitions (`REQ-BSD-sources-*`): discovery and activation.
        "base-sets-and-library-definitions.md",
    ]);
}
