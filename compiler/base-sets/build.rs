fn main() {
    // The base sets' file format and names (`REQ-BSD-base-sets-*`).
    ironplc_spec_requirements_gen::generate(&["base-sets-and-library-definitions.md"]);
}
