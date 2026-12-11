fn main() {
    // The sources crate owns the compatibility-library loader, the on-disk
    // package format, and TwinCAT project discovery, so it enforces those
    // design docs' `sources`-slugged requirements (`REQ-CL-sources-*`,
    // `REQ-LF-sources-*` and `REQ-TPD-sources-*`).
    ironplc_spec_requirements_gen::generate(&[
        "compatibility-libraries.md",
        "compatibility-library-format.md",
        "twincat-project-discovery.md",
    ]);
}
