fn main() {
    ironplc_spec_requirements_gen::generate(&[
        "bytecode-container-format.md",
        "bytecode-instruction-set.md",
        // The container owns the ENUM_DEF payload requirement (REQ-EN-container-*)
        // from the enumeration design; codegen owns the rest of that same doc.
        // This is the cross-crate conformance case: one design doc, two crates.
        "enumeration-codegen.md",
        "variable-value-rendering.md",
        // Behavior policies (`REQ-BP-container-*`): the policy enums and the
        // STRING_TO_<numeric> func_id block.
        "behavior-policies.md",
        // Value-level variable access (`REQ-VA-container-*`): the read-only
        // variables sub-table. Codegen and the VM own the rest of the
        // document.
        "vm-variable-access.md",
    ]);
}
