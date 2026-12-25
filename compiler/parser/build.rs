fn main() {
    ironplc_spec_requirements_gen::generate(&[
        "reference-to-twincat.md",
        "adr-and-pointer-to.md",
        // Partial-access syntax (`REQ-PAB-parser-*`): tokens, grammar, AST and
        // gating.
        "partial-access-bit-syntax.md",
        // Behavior policies (`REQ-BP-parser-*`): the option surface and the
        // dialect presets.
        "behavior-policies.md",
        // Character string literals (`REQ-SL-parser-*`): `$` escapes.
        "string-literals.md",
        // Counter widths (`REQ-CW-parser-*`): the dialect that names the `INT`
        // counters `CTU_INT`, `CTD_INT` and `CTUD_INT`.
        "counter-widths.md",
        // ATAN2 (`REQ-AT-parser-*`): the dialect that makes `ATAN2` a standard function.
        "atan2-edition-3.md",
        // UNION (`REQ-UN-parser-*`): tokens, grammar, AST and gating.
        "union-types.md",
        // The BIT data type (`REQ-BIT-parser-*`): the flag and the keyword.
        "bit-data-type.md",
        // Variable-length arrays (`REQ-VLA-parser-*`): the flag and the grammar.
        "variable-length-arrays.md",
        // Base sets (`REQ-BSD-parser-*`): the base set each profile selects.
        "base-sets-and-library-definitions.md",
    ]);
}
