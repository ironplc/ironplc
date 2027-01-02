# Syntax Support Guide

This guide describes everything needed to add support for new syntax in the IronPLC compiler. Follow this guide when adding new language features, extensions, or fixing syntax-related issues.

> **Note**: This covers the full pipeline from lexer through execution. For general compiler architecture, see [compiler-architecture.md](compiler-architecture.md). For IEC 61131-3 compliance rules, see [iec-61131-3-compliance.md](iec-61131-3-compliance.md).

## Quick Checklist

When adding new syntax, ensure every applicable item is complete:

- [ ] **Lexer**: Add token types in `parser/src/token.rs` (if new keywords/operators)
- [ ] **Token transforms**: Add demotion or insertion logic (if conditionally enabled)
- [ ] **Parser**: Add grammar rules in `parser/src/parser.rs`
- [ ] **AST**: Add/modify nodes in the `dsl` crate
- [ ] **Analyzer**: Add semantic validation in `analyzer/`
- [ ] **Codegen**: Add bytecode emission in `codegen/`
- [ ] **plc2plc renderer**: Update `plc2plc/src/renderer.rs` to render the new syntax
- [ ] **plc2plc round-trip test**: Parse → render → **re-parse** (in a focused file under `plc2plc/src/tests/` — see [Test File Organization](#test-file-organization-avoid-merge-conflicts) and [plc2plc round-trip tests](#plc2plc-round-trip-tests-always-re-parse))
- [ ] **End-to-end execution test**: Parse → compile → run → verify variable values
- [ ] **Whitespace invariance**: Every `_` a new grammar rule introduces earns a row in `parser/src/tests/whitespace.rs`, so a rule that later loses its `_` fails there (see [Which leg asserts what](#which-leg-asserts-what-avoid-duplicate-tests))
- [ ] **Non-standard gating**: If not standard IEC 61131-3, gate behind `--allow-x` flag
- [ ] **Problem code**: If a new `--allow-x` flag, give its rejection a new problem code of its own that names the flag (see [A Problem Code for Each Flag](#a-problem-code-for-each-flag))
- [ ] **LSP integration**: If a new `--allow-x` flag, add to LSP `extract_compiler_options`
- [ ] **Documentation**: If a new `--allow-x` flag, add its entry to `docs/includes/allow-flags.rst` and run `cd compiler && just docs-profiles`, which updates the lists of what each dialect enables

Not every syntax change requires all items. A new operator might not need new tokens. A token-level fix might not need codegen changes. Use judgment, but **always** include both round-trip and execution tests when the syntax produces executable code.

Each test leg must assert something the others do not — a parser test that only
checks "it parses" is subsumed by the round-trip test on the same snippet. See
[Which leg asserts what](#which-leg-asserts-what-avoid-duplicate-tests).

## plc2plc round-trip tests: always re-parse

Rendering is only half the job — what the renderer emits has to be text the
parser accepts. A test that only compares the rendering against a golden
`*_rendered.st` file cannot tell correct output from output the parser
rejects: it records the broken spelling as "expected".

So every renderer test **re-parses what it rendered**. A plc2plc test is one
of two shapes, both provided by `plc2plc/src/tests/common.rs`:

1. **Round trip** — `assert_round_trips(source, &options)`: parse → render →
   re-parse, requiring the same AST. This is the default; reach for it first.
2. **Round trip pinned to a golden file** — `assert_resource_renders_to(
   source_name, rendered_name, &options)`: the same round trip, plus an
   equality check of the rendered text against the committed
   `*_rendered.st`. Use it when the exact layout is worth freezing.

Both return the rendered text. Add `assert!(rendered.contains(...))` on top
only for what AST equality cannot see — identifier casing (`Id` compares
case-insensitively) or a spelling the AST does not record, such as
`STRING [ 255 ]` where the DSL keeps no bracket/paren marker. A `contains`
that merely restates something the re-parse already proves is redundant;
drop it. Never assert only `contains`.

When the rendering deliberately normalizes to a *different* AST spelling — a
bit-string literal that decimalizes, a mixed `VAR` block that renders one
block per declaration — use `assert_round_trips_idempotently` and say why at
the call site. It still re-parses; it asserts a second render reproduces
identical text instead of AST equality.

A rendering is re-parsed under the **same** options as its source. A
rendering that needs a laxer dialect than its source did is a renderer bug.
Where a normalization makes the output *stricter*-grammar-valid (`STRING(255)`
→ `STRING [ 255 ]`, `.%X0` → `.0`), add an explicit second parse under
`CompilerOptions::default()` to pin that.

## Test File Organization (avoid merge conflicts)

Tests are split into **small, feature-focused files** so that two feature
branches almost never edit the same lines. Adding tests for a feature area
should mean **a new file plus one `mod` line**, never appending to a large
shared file.

- **Parser** — `parser/src/tests/`: one file per feature area
  (`case.rs`, `enums.rs`, `reference_to.rs`, `duration.rs`, …). Shared
  imports and helpers live in `tests/common.rs`; each file starts with
  `use super::common::*;`. Register new files with a `mod` line in
  `tests/mod.rs` (kept sorted).
- **plc2plc** — `plc2plc/src/tests/`: same structure.
- **codegen** — `codegen/tests/it/`: one file per feature
  (`end_to_end_case.rs`, `compile_add.rs`, …), registered with a `mod` line
  in `tests/it/main.rs`.

Prefer a **new** file for a new sub-feature over appending to an existing
one: appending puts every branch's new tests on the same trailing lines,
which is exactly what causes the recurring conflicts. Only add to an
existing file when the new tests genuinely extend that same narrow feature.

### Which leg asserts what (avoid duplicate tests)

A feature gets tests in several crates, and each leg must assert something
the others do not. A round-trip test already parses the source with the same
options, so a parser test that only asserts `is_ok()` on that same snippet
adds no signal — it is subsumed. Keep the legs distinct:

| Leg | Asserts | Do **not** write |
|---|---|---|
| **Parser** (`parser/src/tests/`) | The AST *shape*: the node variant, its fields, counts, nesting | A bare "it parses" on a snippet a plc2plc round-trip already covers |
| **plc2plc** (`plc2plc/src/tests/`) | Text → AST → text → AST fidelity: the rendering re-parses to the same AST, optionally pinned against a golden file | A render assertion that never re-parses the rendering |
| **Analyzer** (`analyzer/src/rule_*.rs`) | The semantic outcome (accepted, or a specific problem code) | Anything about parse success or failure |
| **codegen `compile_*`** | The emitted instruction sequence / container structure | Run results |
| **codegen `end_to_end_*`** | Run results — the nominal behavior matrix reachable from ST | — |
| **VM** (`vm/tests/it/`) | Traps, overflow/wrap edges, and states codegen cannot emit | A nominal case its codegen twin already runs |
| **Whitespace** (`parser/src/tests/whitespace.rs`) | That the gaps the grammar permits stay permitted, and that adjacencies inside one lexical unit stay rejected | A row duplicating a rejection another file already owns — `REF=` belongs to `parser/src/tests/reference_to.rs` |

Parser tests asserting only `is_ok()` are still right when there is **no**
round-trip counterpart — a dialect-flag rejection, a pragma, or a corpus file
plc2plc does not render. The rule is about the same snippet being asserted
twice at the same strength, not about `is_ok()` itself.

When a VM test and a codegen end-to-end test would cover the same behavior,
the codegen test owns it and the VM file says so in its module header (see
`vm/tests/it/execute_fb_ton.rs` or `execute_string_ops.rs` for the wording).

## Lexer and Token Patterns

The lexer lives in `parser/src/lexer.rs` and uses the `logos` crate. Token types are defined in `parser/src/token.rs` with ~200+ variants.

### Adding New Tokens

Add token definitions to `parser/src/token.rs`:

```rust
// For keywords (case-insensitive):
#[token("MY_KEYWORD", ignore(case))]
MyKeyword,

// For operators/punctuation:
#[token("=>")]
FatArrow,
```

Keywords are case-insensitive (`ignore(case)`). Identifiers have lower priority than keywords to avoid conflicts.

### Token Demotion Pattern

**When to use**: When a keyword is only valid under certain conditions (e.g., Edition 3 mode, or an extension flag) and programs may use that keyword as an identifier otherwise.

**How it works**: Define the token as a specific type in the lexer, then "demote" it to `TokenType::Identifier` when the feature is disabled. All flag-gated demotions live in **one** module, `parser/src/xform_demote_keywords.rs`, which is the single place that defines *which keyword demotes under which flag*.

**Reference implementation**: `parser/src/xform_demote_keywords.rs`

To add a demotion, precompute the gate once and add a `match` arm to `apply`:

```rust
pub fn apply(tokens: &mut [Token], options: &CompilerOptions) {
    // Precompute each gate once. Demotion happens when the gate is `true`.
    let demote_time_types = !options.allow_long_time_types;
    let demote_ref = !options.allow_ref_to;
    let demote_oop = !options.allow_fb_inheritance;
    // ...one gate per feature...

    for tok in tokens.iter_mut() {
        let demote = match tok.token_type {
            TokenType::Ltime | TokenType::Ldate | TokenType::Ltod | TokenType::Ldt => {
                demote_time_types
            }
            TokenType::RefTo | TokenType::Ref | TokenType::Null => demote_ref,
            TokenType::Extends | TokenType::Implements | TokenType::Interface
                | TokenType::EndInterface | TokenType::Abstract => demote_oop,
            // ...one arm per keyword group...
            _ => false,
        };
        if demote {
            tok.token_type = TokenType::Identifier;
        }
    }

    apply_time(tokens, options); // context-sensitive cases stay separate
}
```

**Key points**:
- The transform runs between lexing and parsing
- When the feature is enabled, tokens keep their specific type and the parser can match on them
- When disabled, tokens become identifiers, so programs can use those names freely
- Adding a keyword is normally **one `match` arm plus one gate** in `xform_demote_keywords.rs` — no new module and no `lib.rs` registration
- A **context-sensitive** demotion (one that depends on neighbouring tokens, like `TIME`) stays its own private function in that module (see `apply_time`), called from `apply`

### Validation Rule Pattern

**When to use**: When the syntax should always be recognized by the lexer but rejected unless a flag is set. Useful when the syntax cannot be confused with an identifier (e.g., `//` comments).

**How it works**: The lexer always tokenizes the syntax. A separate validation rule checks the tokens and produces diagnostics when the flag is not set.

**Reference implementation**: `parser/src/rule_token_no_c_style_comment.rs`

```rust
pub fn apply(tokens: &[Token], options: &CompilerOptions) -> Result<(), Vec<Diagnostic>> {
    if options.allow_c_style_comments {
        return Ok(());
    }

    let mut errors = Vec::new();
    for tok in tokens {
        if tok.token_type == TokenType::Comment && tok.text.starts_with("//") {
            errors.push(Diagnostic::problem(
                Problem::CStyleComment,
                Label::span(tok.span.clone(), "Comment"),
            ));
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(())
}
```

**Key points**:
- Returns `Result<(), Vec<Diagnostic>>` — collects multiple errors
- Uses problem codes from the shared `ironplc_problems` crate
- Always include tests for both allowed and disallowed cases

### Choosing Between Demotion and Validation

| Scenario | Use |
|----------|-----|
| New keyword that could conflict with existing identifiers | Token demotion |
| Syntax that is always distinct from standard syntax | Validation rule |
| Feature controlled by `--dialect` (edition selection) | Token demotion |
| Feature controlled by `--allow-x` flag | Either, depending on conflict risk |

### Token Insertion Pattern

**When to use**: When the compiler needs to fix up the token stream to handle common non-standard patterns (e.g., missing semicolons).

**Reference implementation**: `parser/src/xform_tokens.rs`

```rust
pub fn insert_keyword_statement_terminators(
    input: Vec<Token>,
    _file_id: &FileId,
    options: &CompilerOptions,
) -> Vec<Token> {
    if !options.allow_missing_semicolon {
        return input;
    }
    // ... insert semicolons after END_IF, END_STRUCT when missing
}
```

## Non-Standard Syntax Gating (`--allow-x` Flags)

> **Not every vendor difference is syntax.** If the difference is in what a
> standard operation *does* at runtime (what `STRING_TO_INT('12abc')`
> returns), it is a [behavior policy](glossary.md#behavior-policy), not an
> extension: it gets a `--policy-*` selection encoded in the bytecode, never
> an `--allow-*` flag. See
> [behavior-policies.md](../design/behavior-policies.md) for how to add one.

**Rule**: Anything not in IEC 61131-3 Edition 2 **must** be gated behind an `--allow-x` flag. That includes Edition 3 syntax, which is gated the same way.

### Before Creating a New Flag

**Always check existing flags first**. Group related extensions under one flag when they represent the same vendor behavior.

The full list of existing flags is intentionally **not** duplicated here — a
mirrored table drifts out of date. Consult these instead:

- **Authoritative (code):** the `define_compiler_options!` macro invocation in
  `compiler/parser/src/options.rs`, exposed at runtime via
  `CompilerOptions::FEATURE_DESCRIPTORS` and the `ironplcc dialects` command.
- **Reader-friendly (docs):**
  [`docs/includes/allow-flags.rst`](../../docs/includes/allow-flags.rst)
  describes every `--allow-*` flag once and is included in both
  [`docs/reference/compiler/ironplcc.rst`](../../docs/reference/compiler/ironplcc.rst)
  and the explanation page, and
  [`docs/explanation/enabling-dialects-and-features.rst`](../../docs/explanation/enabling-dialects-and-features.rst)
  explains which dialects enable each flag.

Scan those before adding a flag to confirm an existing one doesn't already cover
your syntax.

### Dialects

Dialects (`--dialect`) set the base configuration. Individual `--allow-*` flags can override on top.

The dialects are `iec61131-3-ed2` (the default), `iec61131-3-ed3`, `rusty`,
`codesys`, `twincat` and `oip`.

Which flags each one enables is **not** listed here, for the same reason the
flags themselves are not: a mirrored table drifts. Run `ironplcc dialects`, or
read the per-dialect `**Enables:**` lists in
[`docs/explanation/enabling-dialects-and-features.rst`](../../docs/explanation/enabling-dialects-and-features.rst),
which are generated from the compiler.

### Grouping Guidance

- If the extension is a syntactic variation of something an existing flag covers, add it to that flag
- If the extension is common across multiple vendors and represents the same concept, group under one flag
- If the extension is unique to a specific vendor behavior, create a new flag
- Keep flag names descriptive: `allow_<what_it_allows>`

#### Naming: be specific, avoid umbrella terms

Flag names must describe the **specific syntax** they enable, not a broad
category. Vague umbrella words — `extensions`, `features`, `oop`, `advanced`,
`extra`, `misc` — are ambiguous the moment a second, unrelated extension in the
same category is added: `allow_oop_extensions` gives no hint whether it covers
`EXTENDS`, `METHOD`/`PROPERTY`, `THIS^`/`SUPER^`, or interface dispatch, and a
future OOP flag would have no room left to name itself distinctly.

Prefer names that spell out the construct(s) gated:

| Avoid (ambiguous) | Prefer (specific) |
|-------------------|-------------------|
| `allow_oop_extensions` | `allow_fb_inheritance` (`EXTENDS`/`IMPLEMENTS`/`INTERFACE`/`ABSTRACT` shape) |
| `allow_pointer_features` | `allow_ref_to`, `allow_ref_arithmetic`, … (one flag per construct) |
| `allow_string_extras` | `allow_paren_string_length` |

When one flag genuinely gates several related constructs, name it after the
concept they share (e.g. the `REF_TO` family), not after the vendor or the word
"extension". If you cannot name the flag without a generic umbrella term, that
usually means it should be split into more than one flag.

The same applies to the flag's **description** and doc comments: describe the
*syntax* it gates, not the vendor it came from. A construct is rarely exclusive
to one tool — the same OOP or reference syntax often appears across several —
so "OOP function-block declaration syntax" ages better than "TwinCAT/CODESYS OOP
extensions". Let the [Dialects](#dialects) table express which dialects turn the
flag on; that is where the vendor mapping belongs.

### A Problem Code for Each Flag

**Rule**: When the compiler rejects syntax because an `--allow-x` flag is off, it reports a problem code that belongs to that flag alone. Add a new code for each new flag; do not reuse a code another flag owns, and do not settle for a generic one such as P0002 (syntax error) when the compiler can recognize the construct.

This is decided, so it is not a question to ask again for each flag. The reason is the user: the diagnostic has to tell them which flag (or dialect) accepts their code, and a code shared by several flags, or a syntax error, cannot. One code per flag also gives each flag one documentation page that explains the extension and how to enable it.

For the new code:

- Add it to `compiler/problems/resources/problem-codes.csv` with the next free number, a `...NotAllowed` name, and a message of the form "*construct* requires choosing a dialect or --allow-x flag".
- Document it in `docs/reference/compiler/problems/P####.rst`: what triggers it, why the standard does not allow it, the standard spelling as the fix, and, last, the `enabled-by-flag.rst` include with the flag's name.
- Name it in the flag's entry in `docs/includes/allow-flags.rst` ("Without this flag ... produces P####").

Prefer a gate that can recognize the construct, so that it can report the flag's code: a validation rule on tokens, or an analyzer rule on the parsed structure (ADR-0040). Token demotion is the exception: once a keyword is demoted to an identifier, the parser cannot tell the construct from a typo, so the result is P0002. Use demotion only where a keyword would otherwise take a name away from standard programs, and say in the flag's `allow-flags.rst` entry that the rejection is a syntax error.

### Adding a New Flag

When no existing flag covers the extension, add a new one. Update these files in order:

#### 1. `CompilerOptions` struct (`parser/src/options.rs`)

```rust
#[derive(Debug, Default, Clone, Copy)]
pub struct CompilerOptions {
    // ... existing fields ...
    pub allow_my_extension: bool,
}
```

#### 2. CLI `FileArgs` (`plc2x/bin/main.rs`)

Add the clap argument:

```rust
/// Allow [description of what this enables].
/// This is an extension not part of the IEC 61131-3 standard.
#[arg(long)]
allow_my_extension: bool,
```

The `compiler_options()` method uses `|=` to overlay flags on the dialect preset:

```rust
fn compiler_options(&self) -> CompilerOptions {
    let mut options = CompilerOptions::from_dialect(self.dialect.to_dialect());
    // ... existing overlays ...
    options.allow_my_extension |= self.allow_my_extension;
    options
}
```

**Also add the flag to the relevant dialects** by listing them in the flag's own entry in `define_compiler_options!` (in `parser/src/options.rs`), e.g. `[Codesys, TwinCat]`. `from_dialect()` is generated from those tags — there are no per-dialect arms to edit.

#### 3. LSP extraction (`plc2x/src/lsp.rs`)

Add to `extract_compiler_options()` using the `|=` pattern:

```rust
options.allow_my_extension |= flag("allowMyExtension");  // camelCase for LSP
```

Add a test for the LSP extraction.

#### 4. Playground defaults (`playground/src/lib.rs`)

If the extension should be enabled by default in the playground, set it there.

#### 5. Implement the gating

Use either the token demotion pattern, validation rule pattern, or analyzer-level check (see sections above). Always test both the allowed and disallowed cases.

The rejection gets a new problem code of its own; see [A Problem Code for Each Flag](#a-problem-code-for-each-flag).

#### 6. Documentation

Update these files to document the new flag:
- `docs/includes/allow-flags.rst` — add the flag's entry. Both `docs/reference/compiler/ironplcc.rst` and `docs/explanation/enabling-dialects-and-features.rst` include this file, so do not describe the flag on either page directly
- `docs/extensions/profiles.json` — run `cd compiler && just docs-profiles`. The list of flags each dialect enables is [generated from it](doc-standards.md#generate-lists-of-profiles)

## plc2plc Round-Trip Testing

**Requirement**: Every new syntax feature must have a plc2plc test that proves the compiler can parse the syntax and render it back out correctly.

### How Round-Trip Tests Work

The test pattern parses an `.st` source file, renders it back to text via the `plc2plc` renderer, and compares the output against an expected file.

### File Locations

| What | Where |
|------|-------|
| Shared input `.st` files | `compiler/resources/test/` |
| Expected rendered output | `compiler/plc2plc/resources/test/` |
| Test code | `compiler/plc2plc/src/tests/` (one focused file per feature; helpers in `tests/common.rs`) |
| Renderer implementation | `compiler/plc2plc/src/renderer.rs` |

### Test Pattern

From `plc2plc/src/tests/common.rs`:

```rust
fn parse_and_render_resource(name: &'static str) -> String {
    let source = read_shared_resource(name);
    let library = parse_program(&source, &FileId::default(), &CompilerOptions::default()).unwrap();
    write_to_string(&library).unwrap()
}

#[test]
fn write_to_string_my_feature() {
    let rendered = parse_and_render_resource("my_feature.st");
    let expected = read_resource("my_feature_rendered.st");
    assert_eq!(rendered, expected);
}
```

### Steps to Add a Round-Trip Test

1. **Create the input file**: Add `compiler/resources/test/my_feature.st` with valid IEC 61131-3 source that uses the new syntax
2. **Create the expected output file**: Add `compiler/plc2plc/resources/test/my_feature_rendered.st` with the expected rendered output
3. **Add the test**: Add a test function to the matching focused file under `plc2plc/src/tests/` (or create a new file plus a `mod` line in `tests/mod.rs`), following the pattern above
4. **Update the renderer**: If the new syntax requires new AST nodes, update `plc2plc/src/renderer.rs` to render them

For non-standard syntax that requires a parse option:

```rust
fn parse_and_render_with_options(name: &'static str, options: CompilerOptions) -> String {
    let source = read_shared_resource(name);
    let library = parse_program(&source, &FileId::default(), &options).unwrap();
    write_to_string(&library).unwrap()
}

#[test]
fn write_to_string_my_dialect_extension() {
    let options = CompilerOptions {
        allow_my_extension: true,
        ..CompilerOptions::default()
    };
    let rendered = parse_and_render_with_options("my_extension.st", options);
    let expected = read_resource("my_extension_rendered.st");
    assert_eq!(rendered, expected);
}
```

### What Round-Trip Tests Validate

- The parser correctly understands the syntax structure
- The AST captures all relevant information
- The renderer can reproduce the syntax from the AST
- No information is lost in the parse → AST → render pipeline

## End-to-End Execution Testing

**Requirement**: Every syntax feature that produces executable code must have an end-to-end test that compiles and runs the code, then verifies the results.

### How End-to-End Tests Work

Tests use inline IEC 61131-3 source, run the full pipeline (parse → analyze → compile → VM execute), and read variables **by name**. A test never uses a slot index or a data-region offset, and compares IEC values rather than how the VM stores them. See [End-to-End Test Observation](../design/end-to-end-test-observation.md).

### File Locations

| What | Where |
|------|-------|
| Test helpers | `compiler/codegen/tests/it/common/` |
| End-to-end tests | `compiler/codegen/tests/it/end_to_end_*.rs` |

### Test Helpers

| Helper | Purpose |
|--------|---------|
| `e2e_i32!`, `e2e_i64!`, `e2e_f32!`, `e2e_f64!` (and `_with`, `_near` forms) | Declare a test that runs the source for one scan and compares `(name, expected)` pairs |
| `e2e!` | The same, with the expected type taken from typed values: `Duration::seconds(5)`, `date!(2024-01-01)`, `0xFFFF_FFFF_u32` |
| `assert_run::<T>`, `assert_run_with::<T>` | The functions behind the macros, for a test that builds its source |
| `Snapshot::run(source, options)` | Runs one scan; `read("name")` returns the variable's `Value`, and `read_as::<T>("name")` converts it without loss |
| `run_scans(source, options, \|session\| ...)` | Drives several scans; `session.write("name", value)`, `session.scan(time_us)` and `session.read("name")` |
| `drive_fb(source, options, &[write(..), run(..), expect(..), pulse(..)])` | A table of steps for timers, counters and other function blocks |
| `parse_and_try_run(source, options)` | Returns `Result` so you can test runtime traps |

### Test Pattern

From `codegen/tests/it/end_to_end_if.rs`:

```rust
//! End-to-end integration tests for IF/ELSIF/ELSE statements.

e2e_i32!(
    end_to_end_when_if_true_then_executes_body,
    "
PROGRAM main
  VAR
    x : DINT;
    y : DINT;
  END_VAR
  x := 5;
  IF x > 0 THEN
    y := 1;
  END_IF;
END_PROGRAM
",
    &[("x", 5), ("y", 1)],
);
```

A value is compared as the IEC value of its declared type: a `BOOL` as 1 or 0, an unsigned type as its unsigned value, and a duration or date as a `Duration`, `Date`, `Time` or `PrimitiveDateTime`, never as a count. A conversion that would lose information fails the test.

### Steps to Add an Execution Test

1. **Create or extend a test file**: Add `compiler/codegen/tests/it/end_to_end_my_feature.rs` (registered with a `mod` line in `tests/it/main.rs`) or add tests to an existing file if the feature is closely related
2. **Write inline source**: Use valid IEC 61131-3 source that exercises the new syntax
3. **Assert by name**: Use an `e2e_*!` macro, or `Snapshot::read("name")` for anything the macros do not cover. To check a value inside a structure, array or function block, copy it into a program variable (`r := s.names[2];`) and assert that variable
4. **Test both success and edge cases**: Include tests for the happy path and boundary conditions

### Testing Non-Standard Syntax Execution

If the syntax is behind an `--allow-x` flag, pass the options to a `_with` form:

```rust
e2e_i32_with!(
    end_to_end_when_my_extension_then_executes,
    CompilerOptions {
        allow_my_extension: true,
        ..CompilerOptions::default()
    },
    "...",
    &[("x", 1)],
);
```

### What Execution Tests Validate

- The full compiler pipeline works end-to-end for the syntax
- Generated bytecode is correct
- The VM executes the bytecode and produces expected results
- Runtime behavior matches IEC 61131-3 semantics

## Pipeline Integration Points

The token processing pipeline in `parser/src/lib.rs` (`tokenize_program` function) runs these steps in order:

1. **`preprocess()`** — normalize source text
2. **`tokenize()`** — lexer produces raw tokens (via `logos`)
3. **`insert_keyword_statement_terminators()`** — token transform (flag-gated)
4. **`xform_demote_keywords::apply()`** — token demotion (edition- and flag-gated)
5. **`check_tokens()`** — runs validation rules (flag-gated)
6. **`parse_library()`** — PEG parser consumes tokens, produces AST

New token transforms go between steps 2 and 5. New validation rules are registered in `check_tokens()`:

```rust
fn check_tokens(tokens: &[Token], options: &CompilerOptions) -> Result<(), Vec<Diagnostic>> {
    let rules: Vec<fn(&[Token], &CompilerOptions) -> Result<(), Vec<Diagnostic>>> =
        vec![rule_token_no_c_style_comment::apply];  // Add your rule here

    let mut errors = vec![];
    for rule in rules {
        match rule(tokens, options) {
            Ok(_) => {}
            Err(mut diagnostics) => errors.append(&mut diagnostics),
        };
    }
    // ...
}
```

Keyword demotions are added as a `match` arm in `xform_demote_keywords::apply()` (already wired into `tokenize_program()`), not as new modules. That single pass runs **before** `check_tokens()` and **before** `parse_library()`: demotion must happen before parsing so the parser sees identifiers, not keywords.

## Common Mistakes

- **Forgetting dialect presets**: Every new `--allow-x` flag must list the dialects that enable it in its `define_compiler_options!` entry. Without this, every dialect silently ignores the new feature.
- **Missing LSP wiring**: The flag works on the CLI but not in VS Code because `extract_compiler_options()` in `plc2x/src/lsp.rs` was not updated. Always add LSP extraction for new flags.
- **No round-trip test**: The feature parses but the renderer in `plc2plc` cannot write it back. Always add the round-trip test.
- **No execution test**: The feature parses and analyzes but was never proven to execute correctly. Always add at least one end-to-end test.
- **Creating a flag for standard syntax**: Only extensions get `--allow-x` flags. Standard IEC 61131-3 syntax is always on (or gated by `--dialect`).
- **Stateful lexer changes**: The lexer (`logos`) is stateless. Use token transforms for context-dependent behavior, not lexer rules.
- **Not registering transforms**: Adding a new `xform_*.rs` module but forgetting to call it from `tokenize_program()` in `parser/src/lib.rs`, or adding a new rule module but forgetting to register it in `check_tokens()`.

## Step-by-Step Walkthrough

This walkthrough shows the typical sequence for adding a new syntax feature.

### Example: Adding Support for a Hypothetical Language Extension

Suppose a vendor allows `REPEAT ... UNTIL ... END_REPEAT` with an optional `LIMIT` clause (non-standard).

#### Step 1: Check Existing Flags

Review `parser/src/options.rs` — does an existing flag cover this? If not, proceed with a new flag.

#### Step 2: Add the Flag

1. Add `allow_repeat_limit` to `CompilerOptions` dialect fields in the `define_compiler_options!` macro
2. Add `--allow-repeat-limit` to CLI `FileArgs`
3. Add `|= self.allow_repeat_limit` in `compiler_options()`
4. Add to relevant dialect presets in `CompilerOptions::from_dialect()`
5. Add LSP extraction for `"allowRepeatLimit"`

#### Step 3: Add Tokens (if needed)

If the syntax uses a new keyword like `LIMIT`, add it to `parser/src/token.rs`:

```rust
#[token("LIMIT", ignore(case))]
Limit,
```

Then add a demotion so that `LIMIT` is treated as an identifier when the flag is off — a gate plus a `match` arm in the existing `xform_demote_keywords::apply`:

```rust
// In xform_demote_keywords::apply, alongside the other gates:
let demote_limit = !options.allow_repeat_limit;

// ...and in the match inside the loop:
TokenType::Limit => demote_limit,
```

#### Step 4: Add Parser Rules

Update `parser/src/parser.rs` to handle the new syntax in the grammar.

#### Step 5: Add AST Nodes

Update the `dsl` crate to represent the new syntax in the AST.

#### Step 6: Add Analyzer Validation

Add semantic checks in `analyzer/` if needed.

#### Step 7: Add Codegen

Add bytecode emission for the new syntax in `codegen/`.

#### Step 8: Update plc2plc Renderer

Update `plc2plc/src/renderer.rs` to render the new AST nodes.

#### Step 9: Add Round-Trip Test

1. Create `compiler/resources/test/repeat_limit.st`
2. Create `compiler/plc2plc/resources/test/repeat_limit_rendered.st`
3. Add test in the matching focused file under `plc2plc/src/tests/`

#### Step 10: Add Execution Test

Create `compiler/codegen/tests/end_to_end_repeat_limit.rs` with tests that compile and run programs using the new syntax, verifying correct variable values.

#### Step 11: Run CI

```bash
cd compiler && just
```

All checks must pass before creating a PR.
