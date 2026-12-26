fn main() {
    // The playground owns the browser-activation requirement
    // (`REQ-CL-playground-001`) for compatibility libraries.
    // Base sets (`REQ-BSD-playground-*`): the base set the caller names.
    ironplc_spec_requirements_gen::generate(&[
        "compatibility-libraries.md",
        "base-sets-and-library-definitions.md",
    ]);
}
