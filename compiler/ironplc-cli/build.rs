fn main() {
    // The CLI crate owns the command-line and language-server channels that
    // name library references to ignore (`REQ-CL-cli-*`), and the language
    // server's reading of TwinCAT files (`REQ-TPD-cli-*`).
    ironplc_spec_requirements_gen::generate(&[
        "ignored-library-references.md",
        "twincat-project-discovery.md",
    ]);
}
