# Problem Code Management

This steering file provides specific guidance for managing problem codes in IronPLC. It applies when working with error handling in the compiler or the VS Code extension.

> **Note**: This file covers the technical implementation of error handling. For general development workflow and build processes, see [CONTRIBUTING.md](../../CONTRIBUTING.md).

## Fundamental Rule

**Every user-facing error message MUST have a unique problem code.** This applies to all components — the compiler, the VS Code extension, and any other tooling. Error codes allow users to look up documentation, search for solutions, and report issues precisely. Never display an error to the user without an associated code.

- **Compiler errors** use the `P####` prefix (e.g., P2016)
- **VS Code extension errors** use the `E####` prefix (e.g., E0001)

## Applies To

This guidance is particularly relevant when working with:
- Files in `compiler/problems/*`
- Files in `integrations/vscode/src/*` (extension error handling)
- Files in `integrations/vscode/resources/problem-codes.csv`

## One Code for Each Cause and Fix

Give a problem its own code when what the user does about it is different. This
includes a problem that several environments share but fix differently: a code
for each lets its message and its page name that environment's own files and
menus, and no one reads about a product they do not use.

- **Share a code** when the same words help everyone, as for a syntax error.
- **Split a code** when its page would say "if you have X", or list what to do
  for each vendor.

A code for one environment has a page about that environment. Add the page to
`VENDOR_PAGES` in `docs/extensions/ironplc_vendor_neutral.py`. See
[Write for One Environment at a Time](doc-standards.md#write-for-one-environment-at-a-time).

Codes keep their meaning across releases (see
[Version Compatibility](#version-compatibility)), so to split an existing code,
add new ones rather than narrowing it.

## Problem Code Lifecycle

### Adding New Problem Codes

1. **Choose the next available code**: Use the next sequential P#### number
2. **Add to CSV**: Update `compiler/problems/resources/problem-codes.csv`
3. **Create documentation**: Add `docs/reference/compiler/problems/P####.rst`
4. **Implement usage**: Use the problem code in diagnostic creation
5. **Add tests**: Verify the error is generated correctly

### CSV Format
```csv
Code,Name,Message
P2016,SubrangeOutOfBounds,Subrange is outside base type bounds
```

- **Code**: P#### format (e.g., P2016)
- **Name**: PascalCase enum variant name (e.g., SubrangeOutOfBounds)
- **Message**: Brief, generic description of the error class

### Documentation Template

Create `docs/reference/compiler/problems/P####.rst`:

```rst
=====
P####
=====

.. problem-summary:: P####

[Clear description of when this error occurs and why it's a problem]

Example
-------

The following code will generate error P####:

.. code-block::

   TYPE
       [Example that demonstrates the error]
   END_TYPE

[Explanation of why this specific code triggers the error]

To fix this error, [specific guidance]:

.. code-block::

   TYPE
       [Corrected version of the example]
   END_TYPE

[Optional: Additional examples or edge cases]
```

## Problem Code Categories

### Compiler Problem Codes (P-prefix)

#### Parsing Errors (P0001-P1999)
- Syntax errors, unexpected tokens, malformed input
- Examples: P0001 (OpenComment), P0002 (SyntaxError)

#### Type System Errors (P2000-P3999)
- Type declaration issues, type compatibility problems
- Examples: P2002 (SubrangeMinStrictlyLessMax), P2016 (SubrangeOutOfBounds)

#### Semantic Analysis Errors (P4000-P5999)
- Variable scoping, function calls, semantic validation
- Examples: P4007 (VariableUndefined), P4012 (FunctionBlockNotInScope)

#### File System Errors (P6000-P7999)
- File I/O, path resolution, encoding issues
- Examples: P6001 (CannotCanonicalizePath), P6004 (CannotReadFile)

#### Internal Errors (P9000+)
- Compiler bugs, unimplemented features, and limits the compiler will not lift
- Examples: P9997 (NotSupported), P9998 (InternalError), P9999 (NotImplemented)

### VS Code Extension Error Codes (E-prefix)

Extension errors use the `E####` format and are tracked separately from compiler problem codes.

- **Registry**: `integrations/vscode/resources/problem-codes.csv`
- **Documentation**: `docs/vscode/problems/E####.rst`
- **Index**: `docs/vscode/problems/index.rst`

#### Adding New Extension Error Codes

1. **Choose the next available code**: Use the next sequential E#### number
2. **Add to CSV**: Update `integrations/vscode/resources/problem-codes.csv`
3. **Run the build**: The `generate-problems` script auto-generates `src/problems.ts` from the CSV
4. **Create documentation**: Add `docs/vscode/problems/E####.rst`
5. **Update index**: Add the new entry to `docs/vscode/problems/index.rst`
6. **Use the generated constants**: Import `ProblemCode` and `formatProblem` from `./problems`

#### Extension Error Message Pattern

Error messages are generated from `integrations/vscode/resources/problem-codes.csv`
at build time. The generated `src/problems.ts` module provides typed constants and
a formatting helper. Use `formatProblem()` to compose messages:

```typescript
import { ProblemCode, formatProblem } from './problems';

// In VS Code notification messages:
vscode.window.showErrorMessage(
  formatProblem(ProblemCode.NoCompiler, 'IronPLC is not installed or not configured.'),
);

// In webview HTML error displays:
getErrorHtml(
  formatProblem(ProblemCode.ViewerCompilerNotFound, 'Install the compiler to view .iplc files.'),
);
```

The output format is: `{code} - {primary message}[. {contextual detail}]`

**Do not** hardcode error code strings (e.g., `'E0001 - ...'`) — always use the
generated constants so that messages stay in sync with the CSV and documentation.

#### Extension Error Documentation Template

Create `docs/vscode/problems/E####.rst`:

```rst
=====
E####
=====

.. problem-summary:: E####

[Clear description of when this error occurs]

**Solutions**:

1. [First solution with clear steps]
2. [Additional solutions]
```

### VM Runtime Error Codes (V-prefix)

Runtime errors use the `V####` format and are tracked separately from compiler and editor error codes.

- **Registry**: `compiler/vm-cli/resources/problem-codes.csv`
- **Documentation**: `docs/reference/runtime/problems/V####.rst`
- **Index**: Auto-generated by the Sphinx extension

#### Categories

| V-Code Range | Exit Code | Category | Compiler Parallel |
|-------------|-----------|----------|------------------|
| V4001–V4999 | 1 | Runtime execution errors (user's program faulted) | P4xxx (semantic analysis) |
| V6001–V6999 | 2 | File system / IO errors | P6xxx (file system) |
| V9001–V9999 | 3 | Internal VM errors (compiler or VM bug) | P9xxx (internal) |

#### Adding New VM Error Codes

1. **Choose code in the correct range**: V4xxx for execution, V6xxx for IO, V9xxx for internal
2. **Add to CSV**: For trap errors (V4xxx/V9xxx), update `compiler/vm/resources/problem-codes.csv`. For IO errors (V6xxx), update `compiler/vm-cli/resources/problem-codes.csv`
3. **Update Rust code**: For trap errors, add the variant to the `Trap` enum in `compiler/vm/src/error.rs` (the `v_code()` and `exit_code()` methods are generated automatically from the CSV by `build.rs`). For IO errors, the constant is generated automatically from the CSV
4. **Create documentation**: Add `docs/reference/runtime/problems/V####.rst`
5. **Add tests**: Verify the error code appears in stderr output with the correct exit code

#### VM Error Message Pattern

Error messages follow the format: `V#### - {message}`

```
Error: V4001 - runtime error: divide by zero (task 0, instance 0)
Error: V6001 - Unable to open /path/to/file.iplc: No such file or directory
Error: V9001 - runtime error: stack overflow (task 0, instance 0)
```

**Do not** hardcode V-code strings — they are generated from CSV files by `build.rs`. Use `Trap::v_code()` for trap codes and the generated constants from `vm-cli/src/error.rs` for IO codes.

#### VM Error Documentation Template

Create `docs/reference/runtime/problems/V####.rst`:

```rst
=====
V####
=====

.. problem-summary:: V####

[Clear description of when this error occurs]

[For V4xxx: include Example section with ST code and fix guidance]
[For V6xxx: include Solutions section with numbered steps]
[For V9xxx: explain this is an internal error and ask users to report it]
```

## Implementation Patterns

### Creating Diagnostics

```rust
// Simple error with primary location
Diagnostic::problem(
    Problem::SubrangeOutOfBounds,
    Label::span(
        type_name.span(),
        format!(
            "Subrange [{}, {}] is outside base type bounds [{}, {}]",
            min_value, max_value, type_min, type_max
        ),
    ),
)

// Error with additional context
Diagnostic::problem(
    Problem::ParentTypeNotDeclared,
    Label::span(node_name.span(), "Subrange declaration"),
)
.with_secondary(Label::span(base_type_name.span(), "Base type not found"))
```

#### Compiler-located problems (P9997 / P9998 / P9999)

`Problem::NotSupported` (P9997), `Problem::NotImplemented` (P9999) and
`Problem::InternalError` (P9998) describe a gap in the *compiler*, not the
program. Their most useful "location" is the compiler `file#Lline` that produced
them — the telemetry dashboards rank that to point maintainers at the code that
needs work. Constructing them via `Diagnostic::problem(...)` drops that location,
so **all three variants are `#[deprecated]` and the workspace denies the
`deprecated` lint — using them directly does not compile.** Use the dedicated
constructors, which capture the call site's location automatically via
`#[track_caller]`:

```rust
// Unimplemented capability, with a descriptive label + IEC span:
return Err(Diagnostic::not_implemented(Label::span(
    span.clone(),
    format!("Structure field '{}' exceeds maximum nesting depth", field.name),
)));

// Capability the compiler will not offer, with a descriptive label + IEC span:
return Err(Diagnostic::not_supported(Label::span(
    span.clone(),
    "Array exceeds maximum 32768 elements",
)));

// "Should never happen" invariant violation, with a custom label:
return Err(Diagnostic::internal_error_at(Label::span(
    node_name.span(),
    "Subrange start bound is an unresolved constant",
)));

// Internal error with the generic message (no custom label):
return Err(Diagnostic::internal_error());

// Unimplemented capability with the generic message; the `todo_with_*`
// variants attach an IEC 61131-3 span (id, type name or span):
return Err(Diagnostic::todo_with_span(span.clone()));
```

None of these constructors take `file!()`/`line!()` — they are `#[track_caller]`
and record the call site themselves.

##### Choosing between P9997 and P9999

P9999 promises *not yet*: a later release is expected to accept the program, and
the Playground offers a **Submit Code** button on it so the program can be sent
in and the work prioritized. P9997 makes no such promise — the program itself has
to change.

So the question is not "does the compiler reject this?" but "would accepting it
be a feature or a redesign?":

| The compiler refuses because… | Code |
|---|---|
| the construct is not built yet (an element type, a field type, a statement form) | P9999 |
| the program reached a fixed limit of the bytecode format — a slot index, an `i32` data region offset, a `u32` count that overflowed | P9997 |
| an invariant the analyzer should have enforced was violated | P9998 |

**One limit reports one code.** The limits in the second row are reachable from
several places — an array of a primitive, an array of structures and a structure
all reach the 32768-slot cap — and a program that hits the same wall two ways and
is told two different things has been told that one of them is wrong. When a
check duplicates one that already exists elsewhere, share the code that raises it
(`codegen/src/data_region.rs` is the shared data region reservation) rather than
writing a second copy that can drift. Mark any such shared helper
`#[track_caller]` so the `file#Lline` still names the site that reached the
limit.

A P9999 always names a location in the IEC 61131-3 source: there is no
span-less `todo()`. The compiler `file#Lline` tells a maintainer which code
needs work, but only the program span tells the user which construct the
compiler refused, and the CLI renders a diagnostic without one as `┌─ :1:1`
with an empty file name. When the helper raising the diagnostic has no span in
scope, add a parameter and pass the span of the declaration or statement being
compiled rather than defaulting it.


### Error Message Guidelines

1. **Be specific**: Include actual values when helpful
2. **Be actionable**: Tell the user what they need to fix
3. **Provide context**: Use secondary labels for related information
4. **Use consistent terminology**: Match IEC 61131-3 language

### Testing Error Conditions

```rust
#[test]
fn function_when_invalid_condition_then_p####_error() {
    // Arrange
    let invalid_input = create_invalid_scenario();

    // Act
    let result = function_under_test(invalid_input);

    // Assert
    assert!(result.is_err());
    let error = result.unwrap_err();
    assert_eq!(Problem::SpecificError.code(), error.code);
}
```

## Documentation Requirements

### Problem Documentation Must Include:

1. **Clear trigger condition**: When does this error occur?
2. **Concrete example**: Real code that triggers the error
3. **Explanation**: Why is this problematic?
4. **Solution**: How to fix the issue
5. **Corrected example**: Working version of the code

### Example Synchronization

**Critical**: Examples in problem documentation should have corresponding tests in the compiler to ensure accuracy.

```rust
#[test]
fn apply_when_subrange_out_of_bounds_then_error() {
    let program = "
TYPE
OUT_OF_BOUNDS : SINT (-200..200) := 0;
END_TYPE
    ";
    // This example should match the documentation for P2016
}
```

## Build Integration

### Automatic Validation

The build system automatically:
- Generates `Problem` enum from CSV
- Validates that all problem codes have documentation
- Ensures examples compile correctly

For complete build system usage and CI workflow, see [CONTRIBUTING.md](../../CONTRIBUTING.md).

### Build Failure Conditions

The build will fail if:
- Problem code is used but not defined in CSV
- Problem code is defined but not documented
- Documentation examples contain syntax errors
- Problem codes are duplicated

## Maintenance Guidelines

### Deprecating Problem Codes

**Never remove problem codes** - they may be referenced in user documentation or tooling.

Instead:
1. Mark as deprecated in CSV comments
2. Update documentation to indicate deprecation
3. Redirect users to replacement codes if applicable

### Refactoring Problem Codes

When refactoring code that uses problem codes:
1. Ensure the same logical errors still generate the same codes
2. Update tests to verify error code consistency
3. Update documentation if error conditions change

### Version Compatibility

Problem codes are part of the public API:
- Codes should remain stable across versions
- New codes can be added freely
- Existing codes should not change meaning
- Document any behavioral changes in release notes

## Quality Checklist

### Compiler Problem Codes (P-prefix)

Before adding a new compiler problem code:

- [ ] Code follows P#### format
- [ ] Name is descriptive and follows PascalCase
- [ ] Message is clear and generic
- [ ] Documentation file created with proper format
- [ ] Example code is realistic and demonstrates the error
- [ ] Corrected example shows proper solution
- [ ] Test exists that verifies the error is generated
- [ ] Test verifies the correct problem code is returned
- [ ] Build passes with new problem code

### Extension Error Codes (E-prefix)

Before adding a new extension error code:

- [ ] Code follows E#### format
- [ ] Added to `integrations/vscode/resources/problem-codes.csv`
- [ ] Build generates updated `src/problems.ts` (run `npm run generate-problems`)
- [ ] Error message uses `formatProblem(ProblemCode.Name, context)` — no hardcoded strings
- [ ] Documentation file created in `docs/vscode/problems/E####.rst`
- [ ] Added to `docs/vscode/problems/index.rst`
- [ ] Documentation describes the error condition and solutions

### VM Runtime Error Codes (V-prefix)

Before adding a new VM error code:

- [ ] Code follows V#### format in the correct range (V4xxx, V6xxx, or V9xxx)
- [ ] Added to the correct CSV: `compiler/vm/resources/problem-codes.csv` for trap codes (V4xxx/V9xxx), `compiler/vm-cli/resources/problem-codes.csv` for IO codes (V6xxx)
- [ ] Rust code updated: for trap codes, add the variant to the `Trap` enum in `compiler/vm/src/error.rs` (v_code/exit_code are auto-generated). For IO codes, the constant is auto-generated from CSV
- [ ] Documentation file created in `docs/reference/runtime/problems/V####.rst`
- [ ] Integration test verifies the V-code appears in stderr and the exit code is correct
- [ ] Build passes (`cd compiler && just`)

## Common Patterns

### Range Validation Errors
```rust
if min_value > max_value {
    return Err(Diagnostic::problem(
        Problem::SubrangeMinStrictlyLessMax,
        Label::span(node_name.span(), "Subrange instance"),
    ));
}
```

### Type Not Found Errors
```rust
let base_type = type_environment.get(&base_type_name).ok_or_else(|| {
    Diagnostic::problem(
        Problem::ParentTypeNotDeclared,
        Label::span(node_name.span(), "Type declaration"),
    )
    .with_secondary(Label::span(base_type_name.span(), "Type not found"))
})?;
```

### Bounds Checking Errors
```rust
if value < type_min || value > type_max {
    return Err(Diagnostic::problem(
        Problem::SubrangeOutOfBounds,
        Label::span(
            location.span(),
            format!("Value {} is outside type bounds [{}, {}]", value, type_min, type_max),
        ),
    ));
}
```
