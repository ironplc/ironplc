fn main() {
    ironplc_spec_requirements_gen::generate(&[
        // The resolved execution model (`REQ-EM-lowering-*`): the
        // configuration, its tasks and program instances, and the globals in
        // scope. The analyzer, the IR and codegen own the rest of the
        // document.
        "execution-model.md",
        // UNION (`REQ-UN-lowering-*`): unions are not lowered yet.
        "union-types.md",
        // Variable-length arrays (`REQ-VLA-lowering-*`): not lowered yet.
        "variable-length-arrays.md",
        // Bit shift operands (`REQ-BS-lowering-*`): a shift of an integer.
        "bit-shift-operands.md",
    ]);
}
