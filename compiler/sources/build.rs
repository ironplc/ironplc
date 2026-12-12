fn main() {
    // The sources crate owns the compatibility-library loader, the on-disk
    // package format, and TwinCAT project discovery, so it enforces those
    // design docs' `sources`-slugged requirements (`REQ-CL-sources-*`,
    // `REQ-LF-sources-*` and `REQ-TPD-sources-*`), including the ignored
    // library references the CLI and language server pass to resolution.
    ironplc_spec_requirements_gen::generate(&[
        "compatibility-libraries.md",
        "compatibility-library-format.md",
        "ignored-library-references.md",
        "twincat-project-discovery.md",
    ]);
}
