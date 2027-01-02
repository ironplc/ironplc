fn main() {
    // The CLI crate owns the command-line and language-server channels that
    // name library references to ignore (`REQ-CL-cli-*`), and the language
    // server's reading of TwinCAT files (`REQ-TPD-cli-*`) and task files
    // (`REQ-TTF-cli-*`), and the compile option that writes OIP output
    // (`REQ-OIP-cli-*`).
    ironplc_spec_requirements_gen::generate(&[
        "ignored-library-references.md",
        "project-configuration.md",
        "twincat-project-discovery.md",
        "twincat-task-files.md",
        "oip-controller-module.md",
    ]);
}
