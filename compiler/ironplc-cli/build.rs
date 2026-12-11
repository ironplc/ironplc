fn main() {
    // The CLI crate owns the command-line and language-server channels that
    // name library references to ignore (`REQ-CL-cli-*`).
    ironplc_spec_requirements_gen::generate(&["ignored-library-references.md"]);
}
