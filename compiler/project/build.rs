fn main() {
    // What a project compiles with under a base set (`REQ-BSD-project-*`).
    ironplc_spec_requirements_gen::generate(&["base-sets-and-library-definitions.md"]);
}
