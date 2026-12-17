# Design: Standard Library Definitions

status: proposed
date: 2026-12-16

## Overview

Some vendors declare the standard functions and function blocks in a library
of their own, under their own input names. Beckhoff's `Tc2_Standard` declares
`LEN` with the input `STR` where IEC 61131-3 has `IN`, and `CONCAT` with
`STR1` and `STR2` where IEC 61131-3 has `IN1` and `IN2`. A TwinCAT program
that names those inputs in a call does not compile against IronPLC's IEC
declarations (P4023), and in TwinCAT a project that does not reference
`Tc2_Standard` has no `LEN` at all.

This design takes the names away from the compiler's standard operations and
gives them to bundled **definitions**. The profile's standard library is one
definition, in scope in every compilation that selects it
([ADR-0075](../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-standard-library.md)).
`Tc2_Standard` is another, in scope when a project references it. Under the
`twincat` profile, `Tc2_Standard` is the only route to `LEN`, `TON` and its
other members. Each entry of a definition runs one of the compiler's own
operations, so lowering, the bytecode and the VM do not change.
[ADR-0074](../adrs/0074-only-bundled-definitions-name-the-standard-operations.md)
records why this option and not the others.

> **Requirement markers.** This document carries `REQ-SLD-*` requirement
> markers (area `SLD` = standard library definitions) for each testable claim,
> per the [design requirement](../steering/development-standards.md). They
> become build-enforced when the owning crates (`parser`, `analyzer`,
> `sources`, `codegen`, `mcp` and `playground`) list this document in their
> `build.rs` and carry the matching `#[spec_test]` conformance tests.

## Terms

- **Operation.** What the compiler runs for a call or an instance: a built-in
  function (`BuiltinFunction`, such as `LEN` or a conversion) or a standard
  function block (`StandardFunctionBlock`, such as `TON`). An operation has no
  name of its own; a definition names it.
- **Definition.** A file, bundled into the compiler, that lists functions and
  function blocks and the operation each runs.
- **Entry.** One function or function block in a definition.
- **Standard library definition.** A definition that is in scope in every
  compilation that selects it, with no activation. Exactly one is selected.
- **Library definition.** A definition that is in scope only when its library
  is activated, as a [compatibility library](compatibility-libraries.md) is.
- **`iec61131-3-ed2`, `iec61131-3-ed3`.** The standard libraries IEC 61131-3
  defines in Edition 2 and Edition 3.
- **`twincat`.** The standard library a TwinCAT project has with no library
  reference: the IEC-named functions TwinCAT provides as operators.
- **`Tc2_Standard`.** The library definition of Beckhoff's `Tc2_Standard`.

## Operations have no names

The analyzer builds the compilation's standard functions (the function
environment) and standard function blocks (the type environment) from the
selected standard library definition and the activated library definitions,
and from nothing else. The compiler's tables declare no name of their own. A
standard name that no such entry declares does not exist in the compilation,
and a user may declare it.

- **REQ-SLD-analyzer-001** The standard functions and function blocks of a
  compilation are exactly the entries of the selected standard library
  definition and of the activated library definitions. A name one of them
  lists is declared as it declares it. A name none lists is undeclared: a call
  of it is P4017, and a variable of its type is reported as an undeclared type.

Some names are the same under every definition, and stay in code: the `__`
compiler intrinsics, which compatibility-library bodies call
([ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md)
rule 3); the function-like operators of the dialect, such as `SIZEOF`
(ADR-0042 rule 4); and the elementary types.

- **REQ-SLD-analyzer-002** `__TRUNC` and `__MOD` are declared under every
  standard library, and so is `SIZEOF` when `allow_sizeof` is on.

## Selecting the standard library

The profile selects the standard library, and `--standard-library <NAME>`
replaces the profile's selection (ADR-0075):

| Profile | Standard library |
|---|---|
| `iec61131-3-ed2` (default) | `iec61131-3-ed2` |
| `iec61131-3-ed3` | `iec61131-3-ed3` |
| `rusty` | `iec61131-3-ed2` |
| `codesys` | see *Non-goals* |
| `twincat` | `twincat` |

`--standard-library` is a field of `CompilerOptions` that holds the name, so
every surface that builds compiler options can set it:

| Surface | How the user selects it |
|---|---|
| `ironplcc` | `--standard-library`, on every command that takes `--profile` |
| Language server and VS Code | the `ironplc.standardLibrary` setting, beside `ironplc.profile` |
| MCP server | `standard_library` in the options object of a tool |
| Playground | a selector beside the profile |

- **REQ-SLD-parser-001** The default compiler options select the
  `iec61131-3-ed2` standard library, and each profile selects the standard
  library the table above gives it.
- **REQ-SLD-analyzer-003** The names `--standard-library` takes are exactly
  the names of the bundled standard library definitions, compared
  case-sensitively. Any other name, including a library definition's, is
  rejected, and the error lists the names.

Discovering a project file never selects a standard library, whatever the
project references.

- **REQ-SLD-sources-001** Discovering a project file leaves the selected
  standard library as the options set it.

## Definitions

A definition specifies every function and function block of what it defines:
for each, its name, its inputs, its outputs or return type, and the operation
it runs. A standard library definition lists every function and function block
a compilation has with no library reference. A library definition lists every
member of its library. No entry depends on a compiler option.

### Bundled and checked

Definitions live in `compiler/analyzer/resources/definitions/`, one file per
definition, and are embedded in the compiler when it is built. The compiler
reads no definition from outside itself, and the user cannot supply one: each
definition is a real target's ([ADR-0036](../adrs/0036-no-ironplc-dialect.md)).

Each entry names the operation it runs. When the analyzer loads a definition,
it checks every entry against that operation, so an entry can never disagree
with what the compiler emits for it (ADR-0042, "Rejected: manifest-bound
unnamed builtins"). A definition that fails the check does not load: the
compilation reports an internal error (P9998) naming the entry, and the test
below fails first.

- **REQ-SLD-analyzer-004** Loading a definition checks each entry against its
  operation: a function's inputs are as many as the operation's operands, in
  the same order, each of a type the operation accepts, and its return type is
  one the operation produces; a function block's inputs, outputs and internal
  fields are the operation's fields, in the same order and of the same types.
  An entry that does not fit its operation, or that names an unknown
  operation or type, fails the load, and the error names the entry.
- **REQ-SLD-analyzer-005** Every bundled definition loads, and each records a
  non-empty list of the references it was authored from.

The names of inputs, outputs and fields are the definition's own. The check
holds positions and types to the operation, not names, which is what lets one
operation serve `IN` and `STR` alike.

`F_TRIG`'s first call is a behavior policy, not part of any definition. It
follows `--policy-f-trig-first-call` whichever definition names `F_TRIG`
([behavior-policies.md](behavior-policies.md)).

### Entries IronPLC cannot run yet

A definition specifies all of its items, including those IronPLC has no
operation for. Such an entry names no operation. Its name is declared, so a
program that uses it is told why it does not compile, rather than that the
name does not exist.

- **REQ-SLD-analyzer-006** An entry with no operation is declared, and is not
  checked against an operation. A call of such a function is P9004, and a
  variable of such a function block's type is P9001.

P9004 is new: `StandardFunctionNotImplemented`, "Standard library function is
declared but not implemented". P9001 already means a standard type IronPLC
declares but does not implement.

### Format

A definition is a TOML file, as a compatibility library's manifest is
([compatibility-library-format.md](compatibility-library-format.md)). Every
entry is written out: there are no patterns or families, so the file is the
complete list a reviewer checks against the vendor's documentation.

| Key | Where | Meaning |
|---|---|---|
| `name` | top level | The definition's name: the standard library's, as `--standard-library` takes it, or the library's, as a reference names it. |
| `kind` | top level | `standard-library` or `library`. |
| `vendor` | top level | Who defines it: `IEC` or the vendor. |
| `references` | top level | The public sources it was authored from. Not empty. |
| `[[function]]` | top level | One function entry. |
| `[[function_block]]` | top level | One function block entry. |
| `name` | entry | The name the program writes. |
| `operation` | entry | The compiler's operation, with its parameters where it has them, such as a conversion's source and target types or a counter's width. Absent for an entry IronPLC cannot run yet. |
| `inputs` | entry | `{ name, type }` for each input, in order. |
| `returns` | function | The return type. |
| `extensible` | function | Further inputs continue the last input's numbering, as `ADD`'s `IN3` after `IN1` and `IN2`. |
| `max_inputs` | function | The most inputs an extensible function takes. Absent for no limit. |
| `outputs` | function block | `{ name, type }` for each output, in order. |
| `internals` | function block | `{ name, type }` for each field the operation keeps, in order, such as `R_TRIG`'s `M`. |

A type is an elementary type (`INT`, `STRING`, `STRING(255)`) or a generic
category (`ANY_NUM`, `ANY_STRING`). For example, `Tc2_Standard`'s `LEN` and
`TON` might read:

```toml
name = "Tc2_Standard"
kind = "library"
vendor = "Beckhoff"
references = ["https://infosys.beckhoff.com/content/1033/tcplclib_tc2_standard/74418699.html"]

[[function]]
name = "LEN"
operation = "LEN"
returns = "INT"
inputs = [{ name = "STR", type = "STRING" }]

[[function_block]]
name = "TON"
operation = "TON"
inputs = [{ name = "IN", type = "BOOL" }, { name = "PT", type = "TIME" }]
outputs = [{ name = "Q", type = "BOOL" }, { name = "ET", type = "TIME" }]
```

The exact spelling of each operation's name and parameters is fixed by the
change that introduces the format, with the operations the IEC definitions
need.

## The IEC standard libraries

The `iec61131-3-ed2` and `iec61131-3-ed3` definitions are generated from the
analyzer's tables (`stdlib_function.rs`, `stdlib_conversion_function.rs`,
`stdlib_time_function.rs`, `operator_function_form.rs` and
`stdlib_function_block.rs`) and replace them. `iec61131-3-ed2` declares what
the tables declare under the `iec61131-3-ed2` dialect today, with `CONCAT`,
`GT`, `GE`, `EQ`, `LE` and `LT` extensible. `iec61131-3-ed3` declares the same
and also `CTU_INT`, `CTD_INT`, `CTUD_INT` and `ATAN2`, which ADR-0075 takes
from `--allow-int-counter-names` and `--allow-atan2`.

- **REQ-SLD-analyzer-007** With `iec61131-3-ed2` selected, `LEN(IN := s)`
  binds, `LEN(STR := s)` is P4023, and `CONCAT(a, b, c)` binds.
- **REQ-SLD-analyzer-008** With `iec61131-3-ed2` selected, `ATAN2` and
  `CTU_INT` are undeclared, and a program may declare them. With
  `iec61131-3-ed3` selected, both are declared.

## The `twincat` standard library

The `twincat` definition specifies what a TwinCAT project has with no library
reference: the functions with IEC names that TwinCAT provides as operators,
such as `ABS`, `MUX` and the conversions, with TwinCAT's declarations. It does
not declare `LEN`, `CONCAT`, `TON` or any other member of `Tc2_Standard`.
Operators whose names are not IEC names stay in the `Tc2_BuiltIns`
compatibility library, which a discovered `.plcproj` activates
(REQ-CL-sources-008).

Its content comes from a clean-room interface spec of TwinCAT's operators,
authored under Tier B from Beckhoff's public documentation
([authoring policy](../steering/compatibility-library-authoring.md)), as
[tc2-builtins.md](library-interfaces/tc2-builtins.md) is (*Open questions*,
fact 3).

- **REQ-SLD-analyzer-009** With `twincat` selected and `Tc2_Standard` not
  activated, `LEN(STR := s)` is P4017, and a variable of type `TON` is
  reported as an undeclared type.

## The `Tc2_Standard` library definition

The `Tc2_Standard` definition specifies every member of Beckhoff's
`Tc2_Standard`, with `Tc2_Standard`'s declarations, whether or not their names
are IEC names. Its content comes from `library-interfaces/tc2-standard.md`, a
clean-room interface spec authored under Tier B. That spec is merged before
the definition, and the definition's `references` are the pages it cites.

The table below shows the names TcUnit 1.3.1 calls by name. The rest of the
definition is left to the interface spec.

| Entry | IEC inputs | `Tc2_Standard` inputs, as TcUnit calls them |
|---|---|---|
| `LEN` | `IN` | `STR` |
| `CONCAT` | `IN1`, `IN2`, ... | `STR1`, `STR2` |
| `LEFT` | `IN`, `L` | `STR`, `SIZE` |
| `RIGHT` | `IN`, `L` | `STR`, `SIZE` |
| `DELETE` | `IN`, `L`, `P` | `STR`, `LEN`, `POS` |
| `FIND` | `IN1`, `IN2` | `STR1`, `STR2` |

Call binding maps named arguments to positions before lowering, so a call by
`Tc2_Standard`'s names compiles to the call by position.

The requirements below hold with the `twincat` standard library selected and
`Tc2_Standard` activated.

- **REQ-SLD-analyzer-010** Each entry that `tc2-standard.md` lists has the
  declaration it lists: for a function, its inputs and return type; for a
  function block, its inputs and outputs.
- **REQ-SLD-analyzer-011** `LEN(STR := s)` binds with no problem.
- **REQ-SLD-analyzer-012** `LEN(IN := s)` is P4023.
- **REQ-SLD-analyzer-013** `CONCAT` takes exactly `STR1` and `STR2`:
  `CONCAT(STR1 := a, STR2 := b)` binds, and `CONCAT(a, b, c)` is P4018.
- **REQ-SLD-codegen-001** `LEN(STR := 'Hello')` is 5, and
  `CONCAT(STR1 := 'Iron', STR2 := 'PLC')` is `'IronPLC'`.
- **REQ-SLD-codegen-002** A call of a `Tc2_Standard` entry by its input names
  compiles to the same code as the same call by position with `iec61131-3-ed2`
  selected, where both definitions name the same operation.

REQ-SLD-analyzer-012 holds only if TwinCAT rejects the IEC names when
`Tc2_Standard` is referenced (*Open questions*, fact 1).

## Activating a library definition

A library definition is activated as a compatibility library is: by a
reference in a discovered project file, or by `--library`
(REQ-CL-sources-005). IronPLC bundles `Tc2_Standard`, so a reference to it is
not P6011.

- **REQ-SLD-sources-002** A reference to `Tc2_Standard`, from a project file
  or from `--library`, activates the `Tc2_Standard` definition and yields no
  diagnostic.

Reference matching is case-sensitive, as for a library
(REQ-CL-sources-003): `tc2_standard` is not `Tc2_Standard`.

## Libraries are additive

A library adds names. A library, ST or definition, never replaces a name of
the selected standard library: one that declares such a name is a duplicate,
as a user's declaration is (REQ-CL-analyzer-007).

- **REQ-SLD-analyzer-014** An activated library that declares a function of
  the selected standard library is P4016, and one that declares a function
  block of it is P4015, whether the library is ST or a definition.

Under the `twincat` standard library, `Tc2_Standard` collides with nothing.
Under an IEC standard library, each of its standard names is a duplicate.

This settles the half of *Collision resolution / precedence* in
[compatibility-libraries.md](compatibility-libraries.md) that concerns a
library and the standard surface. A collision between two libraries stays
deferred there.

## The library prefix

With `--allow-qualified-names`, a type name or a function call may carry the
library it comes from ([compatibility-libraries.md](compatibility-libraries.md),
*A prefix on a type name*, *A prefix on a function call*). A library
definition's name is a valid prefix for its entries, as an ST library's is for
its declarations.

- **REQ-SLD-analyzer-015** With `Tc2_Standard` activated, `Tc2_Standard.TON`
  names its `TON`, and `Tc2_Standard.LEN(STR := s)` calls its `LEN`.

A `Tc2_Standard` prefix before a name the definition does not list stays
reported (`Tc2_Standard.T_AmsNetId`: `Tc2_System` declares that type), and so
does a prefix before a name of the standard library (REQ-CL-analyzer-008,
REQ-CL-analyzer-011).

## The other surfaces

The MCP server and the playground take the standard library as they take the
profile, and activate a library definition by name as they activate any
library. Definitions are embedded in the compiler, so the playground serves no
file for one.

- **REQ-SLD-mcp-001** The MCP tools accept `standard_library` in their options
  object, with the names of REQ-SLD-analyzer-003. `list_options` lists the
  standard libraries and marks the default.
- **REQ-SLD-playground-001** The playground compiles with the standard library
  its caller names, or the one its profile selects, and activates
  `Tc2_Standard` when its caller names it.

The language server reads `ironplc.standardLibrary` as it reads
`ironplc.profile`, and the VS Code extension declares the setting with the
bundled names.

## Documentation

- A reference page for the standard libraries: what each declares, which
  profile selects it, and that `--standard-library` overrides it.
- On each standard function's and function block's page under
  `docs/reference/standard-library/`, the definitions that declare it, and
  each one's declaration, with `Tc2_Standard`'s beside the IEC one. The pages
  are written by hand, not generated from the definition files, so that a page
  can show a special case of one definition, such as `Tc2_Standard`'s `CONCAT`
  taking exactly two inputs, or `LEN` being undeclared under `twincat` without
  the reference (the maintainer, 2026-12-16).
- Each playground example on those pages names the profile it runs under, and
  activates `Tc2_Standard` where that profile needs it. The playground
  directives, which take `:dialect:` today, take both.
- `P9004.rst`, and on `P4017.rst`, that under the `twincat` profile a
  `Tc2_Standard` member needs the reference.
- The compatibility-libraries reference page, which says that a library may be
  a definition, and that `Tc2_Standard` is one.

### Keeping the pages in step with the definitions

The pages are written by hand, so the docs build checks them against the
bundled definition files, as `docs/extensions/ironplc_flags.py` checks the
flag and dialect pages against `options.rs`. `sphinx-build -W` turns a failed
check into a failed build, so `cd docs && just` and the docs CI catch a page
that has drifted before it merges.

Each declaration a page shows is marked with the definition and the entries
it shows. The marker wraps the hand-written signature and inputs table and
does not change how they render. The change that builds the check fixes the
marker's name and syntax.

The check fails the build when:

- **A declaration differs from its entry.** Its inputs' names, order or types,
  its outputs (for a function block) or its return type are not what the named
  definition's entry declares.
- **A declaration names something that does not exist**: an unknown
  definition, or an entry the definition does not have.
- **An entry has no page.** Every entry of every bundled definition, including
  one IronPLC cannot run yet, is shown by a marked declaration. A page that
  documents a family, such as the type conversions, may name its entries by a
  pattern such as `*_TO_*`.
- **A page leaves out a definition.** A page that shows a name for one
  definition shows it for every definition that declares that name, so the
  `LEN` page cannot show IEC 61131-3's declaration and omit `Tc2_Standard`'s.

The check reads only the marked declarations. The prose around them, where a
special case is explained, is the author's. A page that shows a declaration
differently from its entry on purpose is listed in an allowlist beside the
extension, one line per page, definition and entry, with the reason. The check
skips a listed difference, and fails on a line that no longer matches one, so
a stale exemption is removed rather than kept.

The docs build enforces these checks itself, as it does `ironplc_flags.py`'s,
so they carry no requirement markers.

## Worked examples

### TcUnit

TcUnit 1.3.1 references `Tc2_Standard`, `Tc2_System`, `Tc2_Utilities`,
`SysFile` and `SysDir` ([tcunit-support.md](tcunit-support.md)).

- `ironplcc check --profile twincat TcUnit` reports no P6011 for
  `Tc2_Standard` and no P4023. `LEN(STR := s)` binds to the `Tc2_Standard`
  definition's `LEN`, and runs the operation `LEN(s)` runs today. The other
  references are diagnosed as before.
- `ironplcc check --profile iec61131-3-ed2 TcUnit` reports each standard name
  `Tc2_Standard` declares as a duplicate, besides TwinCAT syntax the
  `iec61131-3-ed2` dialect does not accept.

### AstroBROT

AstroBROT references `Tc3_Module`, which it does not use, and
`Tc2_Standard`, whose function blocks, such as `TON`, it does
([ignored-library-references.md](ignored-library-references.md)). Under the
`twincat` profile, its reference activates `Tc2_Standard` and `TON` is
TwinCAT's. `--ignore-library` is needed only for `Tc3_Module`.

### A single file

A TwinCAT `.st` file checked with no project has no references. Under the
`twincat` profile, a call of `LEN` in it is P4017 until `--library
Tc2_Standard` activates the definition, as adding the reference does in
TwinCAT.

## Non-goals

- **User-supplied definitions.** A user selects among the bundled definitions.
  A definition of their own could declare names no target has (ADR-0036).
- **A standard library per file.** The function and function block
  environments are built once per compilation, so the selection is per
  compilation.
- **ST bodies in a definition.** Every entry of a definition runs an operation
  or declares that IronPLC has none. A vendor library whose members can be
  written in ST is an ST compatibility library.
- **Overloads that combine names**, such as an input that answers to both an
  IEC and a vendor name. The maintainer expects them in the distant future.
- **CODESYS.** The `codesys` profile's standard library, and a definition of
  CODESYS's `Standard` library, follow the pattern of `twincat` and
  `Tc2_Standard` once fact 4 is established. Until then the `codesys` profile
  keeps what the `codesys` dialect preset gives today.
- **Data types.** A definition declares functions and function blocks. If
  `Tc2_Standard` declares data types (*Open questions*, fact 2), the format
  grows to declare them.

## Open questions

These are facts about TwinCAT and CODESYS. They carry the numbers of
ADR-0074's *Facts to establish before accepting*, which says where to find
each.

- **Fact 1.** Does TwinCAT accept the IEC names, as in `LEN(IN := s)`, when
  `Tc2_Standard` is referenced? If it does, REQ-SLD-analyzer-012 is wrong, and
  an input needs two names, which is the overloads under *Non-goals*.
- **Fact 2.** `Tc2_Standard`'s members and exact declarations, including fixed
  `STRING` lengths. If a member declares a `STRING` input of fixed length, an
  argument longer than that binds as an assignment to that input's type does.
  Whether the operation then sees the shorter string, as TwinCAT's would, is
  settled with that member.
- **Fact 3.** What TwinCAT has with no library reference. This sets the
  entries of the `twincat` definition.
- **Fact 4.** What CODESYS has with no library reference, and what its
  `Standard` library declares.
