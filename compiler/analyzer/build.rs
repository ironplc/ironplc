fn main() {
    ironplc_spec_requirements_gen::generate(&[
        "reference-to-twincat.md",
        // The analyzer owns the resolution/scoping requirements
        // (`REQ-CL-analyzer-*`) for activated compatibility libraries.
        "compatibility-libraries.md",
        // The analyzer owns the explicit-dereference semantics requirements
        // (`REQ-PTR-analyzer-*`) for POINTER TO.
        "adr-and-pointer-to.md",
        // The function forms of operators (`REQ-KF-analyzer-*`).
        "keyword-function-forms.md",
        // Arithmetic operator overloads (`REQ-AO-analyzer-*`).
        "arithmetic-operator-overloads.md",
        // Implicit conversions recorded in the AST (`REQ-IC-analyzer-*`).
        "implicit-conversions.md",
        // Comparison operand type (`REQ-CMP-analyzer-*`).
        "comparison-operand-type.md",
        // Partial-access syntax (`REQ-PAB-analyzer-*`): slice range checks.
        "partial-access-bit-syntax.md",
        // Constant variable inference (`REQ-CVI-analyzer-*`): which
        // never-written declarations become CONSTANT.
        "constant-variable-inference.md",
        // Inspecting the expression type annotation (`REQ-ETR-analyzer-*`):
        // how a type is spelled in the annotated rendering.
        "expression-type-resolution.md",
        // The language rules on task parameters (`REQ-EM-analyzer-*`).
        // Lowering owns the resolved execution model.
        "execution-model.md",
        // Initial values (`REQ-IV-analyzer-*`): the starting value of each declaration.
        "initial-values.md",
        // Variable binding (`REQ-VB-analyzer-*`): which declaration a
        // variable name refers to.
        "variable-binding.md",
        // Call binding (`REQ-CB-analyzer-*`): what a call reaches.
        "call-binding.md",
        // Counter widths (`REQ-CW-analyzer-*`): the `_INT` names of the `INT`
        // counters.
        "counter-widths.md",
        // ATAN2 (`REQ-AT-analyzer-*`): `ATAN2` as an Edition 3
        // standard function.
        "atan2-edition-3.md",
        // UNION (`REQ-UN-analyzer-*`): a union as a type.
        "union-types.md",
        // The BIT data type (`REQ-BIT-analyzer-*`): the type and where it is allowed.
        "bit-data-type.md",
        // Variable-length arrays (`REQ-VLA-analyzer-*`): the type, its placement and its
        // arguments, and LOWER_BOUND and UPPER_BOUND.
        "variable-length-arrays.md",
        // Bit shift operands (`REQ-BS-analyzer-*`): which types SHL, SHR,
        // ROL and ROR take.
        "bit-shift-operands.md",
        // Base sets and library definitions (`REQ-BSD-analyzer-*`): which
        // standard names a compilation has, and how an entry declares one.
        "base-sets-and-library-definitions.md",
    ]);
}
