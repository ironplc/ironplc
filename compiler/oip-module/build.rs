fn main() {
    // The module owns the `REQ-OIP-oip-module-*` requirements.
    ironplc_spec_requirements_gen::generate(&["oip-controller-module.md"]);
}
