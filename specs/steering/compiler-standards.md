# Compiler Standards

This steering file defines the coding standards and conventions for the IronPLC
compiler — the Rust workspace under `compiler/`. It covers module organization,
testing, error handling, performance, and Rust-specific rules.

> **Note**: This file covers *how to write compiler code*. For the compiler's
> structure and pipeline, see [compiler-architecture.md](compiler-architecture.md).
> For problem-code mechanics, see
> [problem-code-management.md](problem-code-management.md). For adding syntax, see
> [syntax-support-guide.md](syntax-support-guide.md). For build/test commands and
> the pre-PR CI gate, see [common-tasks.md](common-tasks.md).

## Applies To

This guidance is relevant when working with Rust code in `compiler/**` (all
crates). Cross-component process rules — planning, prefactoring, the specs
directory, the git workflow — live in
[development-standards.md](development-standards.md).

## Code Organization

### Module Structure
- Follow the existing pattern of organizing related functionality in subdirectories (e.g., `analyzer/src/intermediates/`)
- Use descriptive module names that reflect their purpose in the compilation pipeline
- Keep modules focused on a single responsibility
- **Maximum 1000 lines per module.** Split a module that grows past the limit
  into smaller, focused modules (see
  [compiler-architecture.md](compiler-architecture.md#size-constraints))

## Testing Standards

### Test Naming
**Always use BDD-style test names** following the pattern:
```rust
#[test]
fn function_name_when_condition_then_expected_result() {
    // Test implementation
}
```

Examples:
- `validate_subrange_bounds_with_various_types_then_validates_correctly`
- `try_from_with_invalid_range_then_p0004_error`

### Test Implementation Rules
- **No branching logic** in tests (no `if`, `match`, loops)
- **No global state dependencies** - each test must be self-contained
- **Terminate on failure** - use `assert!`, `assert_eq!`, etc. rather than continuing
- **One assertion per logical concept** - but multiple assertions for the same concept are fine
- **No panic! in tests** - Use `assert!` macros instead of `panic!()` for test failures
  - ❌ Bad: `match result { Ok(x) => assert_eq!(x, 5), _ => panic!("Expected Ok") }`
  - ✅ Good: `assert!(result.is_ok()); assert_eq!(result.unwrap(), 5);`
  - ✅ Better: `assert!(matches!(result, Ok(5)))`

### Test Organization
- Group related tests in the same module
- Use `rstest` to group related tests and eliminate boilerplate — parameterize
  cases with `#[case(...)]` and share setup with fixtures instead of copying a
  test body per input
- Reuse the IEC 61131-3 source snippets in `ironplc_test::fixtures` (a
  minimal program, a syntax error, a semantic error, a user type, a program
  that runs, ...) before inlining a new literal; they are plain `const`
  strings, so integration tests and `wasm` crates can use them too. Add a
  snippet there only when a second test target needs the same shape
- Use descriptive test function names that explain the scenario and expected outcome
- Include both positive and negative test cases
- Test edge cases and boundary conditions

### Rule Tests

A rule's tests (the `#[cfg(test)]` module of an analyzer `rule_*.rs` or parser
token `rule_*.rs`, and any `rule_*/` test files) assert **exactly the
problems the rule reports**:

- **Call the rule's own `apply`**, not the `analyze` pipeline: a pipeline
  assertion passes when another rule reports something. That every rule runs
  in the pipeline is checked once, by `test_rule_conventions.rs`, which
  requires each `rule_*` module's `apply` to be called from `stages.rs`
  (analyzer) or `lib.rs` (parser).
- **Assert the exact list** of problem codes, in order: an empty list for a
  program the rule accepts, `[P]` or `[P; n]` otherwise. Never `.is_err()`,
  `has_diagnostics()`, or "some diagnostic has code P", which also hold
  when the rule reports a problem twice or reports a different one too.
- **Name codes as `Problem` variants**, never `"P####"` strings. The
  compiler-located `P9xxx` variants are deprecated so that only their
  `Diagnostic` constructors build them; compare against
  `test_helpers::NOT_IMPLEMENTED_CODE` or `NOT_SUPPORTED_CODE` instead.
- **Use the context the rule sees.** Every helper and macro below runs the
  rule against the context resolution builds. Never hand a rule an empty
  `SemanticContextBuilder` context: a rule that reads its context is then
  tested against nothing.
- **One-liners**, in `analyzer/src/test_macros.rs`, each with an optional
  trailing `CompilerOptions` argument:
  - `rule_ok!(name, program)`: the rule reports nothing.
  - `rule_err!(name, program, [P])`: exactly the listed problems, in order:
    `[P]`, `[P, Q]` or `[P; n]`.
  - `rule_err_at!(name, program, P, "text")`: one `P`, labelled at the first
    `"text"` in the program.
- **Hand-written and `#[rstest]` bodies**, for a test the macros cannot
  express (a message, a parameterised case), use the shared helpers in
  `analyzer/src/test_helpers.rs` rather than their own setup:
  `rule_codes(apply, program, &options)` and `rule_diagnostics(...)` resolve
  the program and run the rule against the resolved context; compare with
  `codes(&[Problem::…])`, or `diagnostic_codes(&diagnostics)` when the test
  also checks a message. `fb_inheritance_options()` and `edition3_options()`
  build the common options. A rule `stages::analyze` runs after
  `xform_insert_implicit_conversions` (`rule_constant_range`) sees the
  library the pass returns, which the macros do not build; its tests use
  `rule_codes_after_conversions` and `rule_diagnostics_after_conversions`.
  Parser token rules use `token_rule_ok!(name, tokens)` and
  `token_rule_err!(name, tokens, [P])` in `parser/src/test_rule_macros.rs`,
  with `token` and `result_codes` in `parser/src/test_rule_helpers.rs` for
  the tests the macros cannot express.
- **Messages and labels** are asserted only when they are the feature (a
  "did you mean" hint, the location of the offending text), and alongside
  the code, never instead of it.
- Every rule has a test where it reports nothing and a test naming each
  problem it reports.

`test_rule_conventions.rs` in the analyzer and parser checks these by reading
the rule tests (see `ironplc_test::rule_conventions`). When an exact
assertion would encode a result that is wrong (a second, cascaded
diagnostic), keep the weaker assertion, say why in a comment, and opt the
line out with `// rule-test-conventions: allow(<check>)`.

For where each kind of test lives (VM, codegen, plc2plc, parser) and which leg
asserts what, see [compiler-architecture.md](compiler-architecture.md#testing-architecture)
and [syntax-support-guide.md](syntax-support-guide.md).

## Error Handling

Every user-facing error message **must** have a unique problem code: `P####`
for the compiler and `V####` for the runtime. The full lifecycle — choosing a
code, the CSV registry, the documentation template, and the
diagnostic-construction patterns — lives in
[problem-code-management.md](problem-code-management.md). Do not restate that
material here.

When writing compiler code:
- Prefer `Result<T, Diagnostic>` for fallible operations; propagate with `?`
- Collect multiple diagnostics rather than failing on the first, where practical.
  In the analyzer this is not a matter of judgement: a semantic rule's visitor
  cannot return `Err` at all (see
  [compiler-architecture.md](compiler-architecture.md#error-handling) and
  [ADR-0048](../adrs/0048-semantic-rules-cannot-fail.md))
- Provide clear, actionable error messages: include what was expected vs. found
- Use `Diagnostic::problem()` with an appropriate `Label::span()` for source location
- Use the `internal_error` and `not_supported` helpers for the special cases they
  name — a compiler invariant that was violated (a bug) and a construct that is
  valid IEC 61131-3 but not yet implemented — rather than inventing a new
  problem code for either
- Match IEC 61131-3 terminology in messages

## Code Documentation
- **Best effort** documentation for now, but focus on public APIs
- Use Rust doc comments (`///`) for public functions and types
- Include examples in documentation when helpful
- Document complex algorithms or IEC 61131-3 specific behavior
- A comment carrying a decision states what was chosen and why, not only what
  the code does — the next reader's question is whether they may change it
- Nothing checks that a comment is still true. A comment asserting behaviour is
  as capable of going stale as a design document, and is read more often; when
  you change behaviour, re-read the comments around it

## Performance Considerations

### Memory Usage
- Design for embedded/PLC contexts where memory may be constrained
- Use appropriate data structures for the compilation pipeline
- Consider memory layout for type representations (see `ByteSized` enum)

### Compilation Speed
- Optimize for reasonable compilation times
- Use efficient algorithms for type checking and semantic analysis
- Profile performance-critical paths when needed

## Code Quality

### Rust Best Practices
- Do not suppress clippy warnings with `#[allow(...)]` — fix the underlying code instead. The only acceptable exception is `#[allow(dead_code)]` or `#[allow(unused_*)]` for in-progress code that is not yet wired up; remove these suppressions once the code is complete
- Never use `panic!`, `unwrap`, `expect`, `todo!`, `unreachable!`, or similar
  panicking constructs. Return `Result<T, E>` and propagate; for a violated
  compiler invariant use `Diagnostic::internal_error()` instead of panicking
  - `ironplc-vm` and `ironplc-container` enforce this with Clippy: their
    `lib.rs` denies `unwrap_used`, `expect_used`, `panic`, `unreachable`,
    `todo`, `unimplemented` and `panic_in_result_fn`, checked by the
    `cargo clippy -p ironplc-vm -p ironplc-container --lib` pass in
    `just lint`. The attribute is conditional on the `test-support` feature
    being off, because the `test_support` helpers are meant to panic and
    `#[allow]` is not an option; the `--all-targets` pass turns that feature
    on (each crate dev-depends on itself with it), so only the `--lib` pass
    sees these lints
  - `debug_assert!` is not covered by any of those lints. Do not use it on a
    VM runtime path: return an error, or make the type rule the case out
- Use appropriate visibility modifiers (`pub`, `pub(crate)`, etc.)
- Follow Rust naming conventions and idioms

### Safety
- Leverage Rust's safety guarantees
- **`unsafe` code is rejected at compile time.** The workspace sets `unsafe_code = "deny"` in `[workspace.lints.rust]` (root `compiler/Cargo.toml`), and every member crate inherits it via `[lints] workspace = true`. Any `unsafe` block, function, trait, or impl in IronPLC code fails the build
- **Do not bypass the check with `#[allow(unsafe_code)]`.** The standards already forbid `#[allow(...)]` suppressions (see [Rust Best Practices](#rust-best-practices)); `unsafe_code` is no exception. `deny` (rather than `forbid`) is the chosen level only so that proc-macros which wrap unsafe internally — e.g. `ctor::ctor`, whose expansion includes `#[allow(unsafe_code)]` — keep working. If a feature appears to require `unsafe`, raise it for discussion
  - The one exception is the OIP controller module's FFI module, `compiler/oip-module/src/ffi.rs`, which may use `unsafe` for its Wasm exports and imports and nothing else ([ADR-0085](../adrs/0085-the-oip-module-wrapper-may-use-unsafe-in-its-ffi-module.md)).
- Use strong typing to prevent logic errors: wrap primitives in newtypes so the
  compiler rejects mixing them up. Prefer a domain type over a bare `String`
  (e.g., `TypeName` vs `String`) or a bare integer — wrap a `u16` element count
  as `struct ElementCount(u16)` and a `u16` address as `struct Address(u16)` so
  one cannot be passed where the other is expected
- Classify an enum's variants in one place. When several sites ask the same
  question of an enum (is this operator a comparison? what kind of operation
  is it?), answer it with one method on the enum that matches every variant,
  and have each site call it. Never list the variants again at a site, in a
  `matches!`, an or-pattern or beside a `_` arm: each list is another place
  where an added variant is classified, and the lists drift apart
  - `CompareOp::kind()` in `ironplc-dsl` is the model: the analyzer matches
    on `CompareOpKind` (`Equality`, `Ordering`, `Bitwise`) or calls
    `is_comparison()` / `is_bitwise()`, never on a list of `CompareOp`s
  - A match that gives each variant its own result (an opcode, a spelling, a
    row) is not a classification; it names every variant and has no `_` arm,
    so an added variant is a compile error there

### Dependencies
- Keep dependencies minimal and well-justified
- Use workspace dependencies for consistency
- Regular dependency updates via `just update`

## Cross-Platform Support
- Support Windows, macOS, and Linux
- Use platform-specific just recipes when needed (`_command-{{os_family()}}`)
- Test in Dev Container environment when possible

## IEC 61131-3 Compliance

The compiler follows a **permissive parsing, configurable validation** approach.
The compliance philosophy, type-system expectations, and validation rules live in
[iec-61131-3-compliance.md](iec-61131-3-compliance.md) (especially relevant for
`**/analyzer/**`). Reference the relevant IEC 61131-3 standard sections in error
messages when applicable.
