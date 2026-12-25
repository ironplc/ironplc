fn main() {
    ironplc_spec_requirements_gen::generate(&[
        "reference-to-twincat.md",
        // plc2plc owns the round-trip requirement (`REQ-CL-plc2plc-001`): user
        // source renders unchanged and injected library declarations are never
        // emitted.
        "compatibility-libraries.md",
        // plc2plc owns the POINTER TO rendering requirements
        // (`REQ-PTR-plc2plc-*`).
        "adr-and-pointer-to.md",
        // Partial-access syntax (`REQ-PAB-plc2plc-*`): round-trip rendering.
        "partial-access-bit-syntax.md",
        // Character string literals (`REQ-SL-plc2plc-*`): escaped rendering.
        "string-literals.md",
        // Inspecting the expression type annotation (`REQ-ETR-plc2plc-*`):
        // the annotated rendering.
        "expression-type-resolution.md",
        // UNION (`REQ-UN-plc2plc-*`): round-trip rendering.
        "union-types.md",
        // TwinCAT task files (`REQ-TTF-plc2plc-*`): exact rendering of a
        // duration, such as a task's cycle time.
        "twincat-task-files.md",
        // Variable-length arrays (`REQ-VLA-plc2plc-*`): round-trip rendering.
        "variable-length-arrays.md",
    ]);
}
