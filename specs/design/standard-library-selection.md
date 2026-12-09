# Design: Standard Library Selection

status: proposed
date: 2026-12-09

## Overview

Some vendors declare the standard functions and function blocks in a library
of their own, under their own input names. Beckhoff's `Tc2_Standard` declares
`LEN` with the input `STR` where IEC 61131-3 has `IN`, and `CONCAT` with
`STR1` and `STR2` where IEC 61131-3 has `IN1` and `IN2`. A TwinCAT program
that names those inputs in a call does not compile against IronPLC's IEC
declarations (P4023).

This design lets a compilation select its **standard library**: the set of
standard functions and function blocks it declares without activating
anything. The default is IEC 61131-3's. Selecting `Tc2_Standard` gives the
members `Tc2_Standard` declares `Tc2_Standard`'s declarations. Each member
still runs the built-in operation it runs today.
[ADR-0070](../adrs/0070-a-compilation-selects-its-standard-library-explicitly.md)
records why this option and not the others.

> **Requirement markers.** This document carries `REQ-SLS-*` requirement
> markers (area `SLS` = standard library selection) for each testable claim,
> per the [design requirement](../steering/development-standards.md). They
> become build-enforced when the owning crates (`parser`, `analyzer`,
> `sources`, `codegen`, `mcp` and `playground`) list this document in their
> `build.rs` and carry the matching `#[spec_test]` conformance tests.

## Terms

- **Standard library.** The standard functions and function blocks a
  compilation declares with no activation step. Exactly one is selected in
  every compilation. It is not a
  [compatibility library](compatibility-libraries.md): a compatibility library
  is dormant until activated and adds names, while a standard library is always
  there and declares names that would otherwise have their IEC declarations.
- **Member.** A name a standard library declares.
- **`iec61131-3`.** The standard library IEC 61131-3 defines, as IronPLC
  declares it today. Which of its names exist still depends on the edition and
  the `--allow-*` flags, as it does today.
- **`Tc2_Standard`.** Beckhoff's library of that name, as it declares the
  names IronPLC provides.

## The option

`--standard-library <NAME>` selects the standard library. It is a field of
`CompilerOptions`, so every surface that builds compiler options can set it:

| Surface | How the user selects it |
|---|---|
| `ironplcc` | `--standard-library`, on every command that takes `--dialect` |
| Language server and VS Code | the `ironplc.standardLibrary` setting, beside `ironplc.dialect` |
| MCP server | `standard_library` in the options object of a tool |
| Playground | a selector beside the dialect |

A standard library is named exactly as the vendor names it, so the user writes
the name their project's references show. `iec61131-3` names IEC 61131-3's,
since IEC 61131-3 gives it no name.

- **REQ-SLS-parser-001** The default compiler options select the
  `iec61131-3` standard library, and so does the preset of every dialect.
- **REQ-SLS-parser-002** A standard library is named exactly `iec61131-3` or
  `Tc2_Standard`. Any other name, including one that differs only in case, is
  rejected, and the error lists the names.

It is not an `--allow-*` flag, because it enables no syntax, and it is not a
behavior policy, because it changes declarations rather than what an
operation does. A dialect preset never selects it, and discovering a project
file never selects it (REQ-SLS-sources-003). It composes freely with dialects,
flags and policies
([ADR-0038](../adrs/0038-no-restrictions-on-flag-combinations.md)). A TwinCAT
program is compiled with:

```
ironplcc check --dialect twincat --standard-library Tc2_Standard path/to/project
```

## The members of `Tc2_Standard`

The members, and each member's declaration, come from
`library-interfaces/tc2-standard.md`, a clean-room interface spec authored
under Tier B from Beckhoff's public documentation
([authoring policy](../steering/compatibility-library-authoring.md)). That spec
is written before the code, and it is authoritative. The table below shows the
members this design expects, and the input names TcUnit 1.3.1's calls show.
The input names TcUnit does not use are left to the interface spec.

| Member | IEC inputs | `Tc2_Standard` inputs, as TcUnit calls them |
|---|---|---|
| `LEN` | `IN` | `STR` |
| `CONCAT` | `IN1`, `IN2`, ... | `STR1`, `STR2` |
| `LEFT` | `IN`, `L` | `STR`, `SIZE` |
| `RIGHT` | `IN`, `L` | `STR`, `SIZE` |
| `DELETE` | `IN`, `L`, `P` | `STR`, `LEN`, `POS` |
| `FIND` | `IN1`, `IN2` | `STR1`, `STR2` |
| `MID`, `INSERT`, `REPLACE` | as `stdlib_function.rs` declares them | not called by name |
| `TON`, `TOF`, `TP`, `R_TRIG`, `F_TRIG`, `CTU`, `CTD`, `CTUD`, `RS`, `SR` | as `stdlib_function_block.rs` declares them | not called by name |

Names `Tc2_Standard` does not declare keep their IEC declarations. They include
`ABS`, the conversions and the other names TwinCAT provides as operators
([tc2-builtins.md](library-interfaces/tc2-builtins.md)), and the typed counters
such as `CTU_DINT` unless the interface spec lists them.

### Declarations, not operations

A member's `Tc2_Standard` declaration replaces its IEC declaration in the
function environment or the function block environment, as
`get_two_input_concat_function` replaces `CONCAT`'s today
(REQ-CB-analyzer-056). The declaration names the same operation as the IEC
declaration (its `builtin_function`, or its standard function block), so
lowering, the bytecode and the VM are unchanged. Call binding maps named
arguments to positions before lowering, so a call by `Tc2_Standard`'s names
compiles to the call by position.

The declarations are tables in the analyzer, beside the IEC ones. They are not
read from a file, so no data file decides which operation a call runs
([ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md),
"Rejected: manifest-bound unnamed builtins"). A doc comment on each table
cites the interface spec.

- **REQ-SLS-analyzer-001** With `Tc2_Standard` selected, each member that
  `tc2-standard.md` lists has the declaration it lists: for a function, its
  inputs and return type; for a function block, its inputs and outputs.
- **REQ-SLS-analyzer-002** With `Tc2_Standard` selected, `LEN(STR := s)`
  binds with no problem.
- **REQ-SLS-analyzer-003** With `Tc2_Standard` selected, `LEN(IN := s)` is
  P4023.
- **REQ-SLS-analyzer-004** With `iec61131-3` selected, `LEN(IN := s)` binds
  and `LEN(STR := s)` is P4023.
- **REQ-SLS-analyzer-005** Each `Tc2_Standard` declaration names the
  operation of the IEC declaration it replaces, and has the same number of
  inputs, in the same order, of types that operation accepts.
- **REQ-SLS-analyzer-006** With `Tc2_Standard` selected, a name
  `Tc2_Standard` does not declare keeps its IEC declaration: `ABS(IN := x)`
  binds.
- **REQ-SLS-codegen-001** With `Tc2_Standard` selected,
  `LEN(STR := 'Hello')` is 5 and `CONCAT(STR1 := 'Iron', STR2 := 'PLC')` is
  `'IronPLC'`.
- **REQ-SLS-codegen-002** A call of a `Tc2_Standard` member by its input names
  compiles to the same code as the same call by position with `iec61131-3`
  selected.

REQ-SLS-analyzer-003 holds only if TwinCAT rejects the IEC names when
`Tc2_Standard` is referenced (*Open questions*, fact 1a).

**No member falls back to its IEC declaration.** If the interface spec shows
that a member's declaration needs something its operation does not do, such as
a type the operation does not accept, that member is designed before the
`Tc2_Standard` value ships. Its IEC declaration under `Tc2_Standard` would be a
combination no target declares
([ADR-0036](../adrs/0036-no-ironplc-dialect.md)).

### `CONCAT` and the dialect

With `iec61131-3` selected, `--allow-extensible-concat` decides whether
`CONCAT` is extensible, as it does today. The `codesys` and `twincat` presets
leave it off (REQ-CB-analyzer-056). With `Tc2_Standard` selected, `CONCAT` has
`Tc2_Standard`'s declaration, because an extensible `CONCAT` is IEC's
declaration and no target extends `Tc2_Standard`'s.

- **REQ-SLS-analyzer-007** With `Tc2_Standard` selected, `CONCAT` has
  `Tc2_Standard`'s declaration whether or not `allow_extensible_concat` is on:
  `CONCAT(STR1 := a, STR2 := b)` binds, and `CONCAT(a, b, c)` is P4018.

### Behavior policies

The selection changes no behavior policy. `F_TRIG`'s first call follows
`--policy-f-trig-first-call`, which the `twincat` preset sets to `no-edge`
([behavior-policies.md](behavior-policies.md)). With `--standard-library
Tc2_Standard` and the default dialect, `F_TRIG` keeps the default
alternative.

## Libraries are additive

A compatibility library adds names. It never replaces a member of the selected
standard library: a library that declares one is a duplicate, as a user's
declaration is (REQ-CL-analyzer-007).

- **REQ-SLS-analyzer-008** Under either standard library, an activated
  compatibility library that declares a function of the selected standard
  library is P4016, and one that declares a function block of it is P4015.

This settles the half of *Collision resolution / precedence* in
[compatibility-libraries.md](compatibility-libraries.md) that concerns a
library and the standard surface. A collision between two libraries stays
deferred there.

## References to the standard library

A project that uses `Tc2_Standard` references it. With `Tc2_Standard` selected,
the reference is satisfied by the selection, so it activates nothing. Without
it, the reference tells the user what to select: no library named
`Tc2_Standard` is bundled, and the fix is the option, not a missing file.

- **REQ-SLS-sources-001** With `Tc2_Standard` selected, a reference to
  `Tc2_Standard`, from a project file or from `--library`, activates no library
  and yields no diagnostic.
- **REQ-SLS-sources-002** With `iec61131-3` selected, a reference to
  `Tc2_Standard`, from a project file or from `--library`, is P6013, not
  P6011.
- **REQ-SLS-sources-003** Discovering a project file leaves the selected
  standard library as the options set it, whatever the project references.

P6013 (`StandardLibraryNotSelected`, "Referenced library is a standard library
that is not selected") is an error. Its message names the library and the
option that selects it: `--standard-library Tc2_Standard`. Its documentation
page, `docs/reference/compiler/problems/P6013.rst`, gives the same fix.

`--standard-library Tc2_Standard` with no reference to `Tc2_Standard` is
allowed, and gives `Tc2_Standard`'s declarations (*Open questions*, fact 1b).

Reference matching is case-sensitive, as for a library
(REQ-CL-sources-003): `tc2_standard` is not `Tc2_Standard`, and a reference to
it is P6011 as today.

## The library prefix

With `--allow-qualified-type-names`, a type name may carry the library it comes
from ([compatibility-libraries.md](compatibility-libraries.md), *A prefix on a
type name*). With `Tc2_Standard` selected, `Tc2_Standard` is the library that
declares its function blocks, so its name is a valid prefix for them.

- **REQ-SLS-analyzer-009** With `Tc2_Standard` selected, `Tc2_Standard.TON`
  names `TON`. With `iec61131-3` selected, it is P2046, as REQ-CL-analyzer-008
  has it.

A prefix naming `Tc2_Standard` before a type it does not declare stays P2046
(`Tc2_Standard.T_AmsNetId`: `Tc2_System` declares that type). A prefix on a
function call stays deferred, as it is for every library.

## The other surfaces

The MCP server and the playground take the selection as they take the dialect.

- **REQ-SLS-mcp-001** The MCP tools accept `standard_library` in their options
  object, with the names of REQ-SLS-parser-002. `list_options` lists the
  standard libraries and marks the default.
- **REQ-SLS-playground-001** The playground compiles with the standard library
  its caller names, and with `iec61131-3` when the caller names none.

The language server reads `ironplc.standardLibrary` as it reads
`ironplc.dialect`, and the VS Code extension declares the setting with the
names of REQ-SLS-parser-002.

## Documentation

- A reference page for the option, which says what each standard library is,
  that `iec61131-3` is the default under every dialect, and which command
  compiles a TwinCAT project.
- On each member's page under `docs/reference/standard-library/`, the member's
  `Tc2_Standard` declaration beside its IEC one.
- `P6013.rst`.
- The compatibility-libraries reference page, which says that
  `Tc2_Standard.TON` is reported: it is accepted with `Tc2_Standard` selected.

## Worked example: TcUnit

TcUnit 1.3.1 references `Tc2_Standard`, `Tc2_System`, `Tc2_Utilities`,
`SysFile` and `SysDir` ([tcunit-support.md](tcunit-support.md)).

- `ironplcc check --dialect twincat TcUnit` reports P6013 for `Tc2_Standard`,
  naming `--standard-library Tc2_Standard`, and P4023 for each call by
  `Tc2_Standard`'s input names.
- `ironplcc check --dialect twincat --standard-library Tc2_Standard TcUnit`
  reports neither. `LEN(STR := s)` binds to `LEN`'s `Tc2_Standard`
  declaration and runs the operation `LEN(s)` runs today. The other references
  are diagnosed as before.

## Non-goals

- **The whole of TwinCAT's standard surface.** The selection replaces the
  declarations of `Tc2_Standard`'s members. It does not remove IEC names that
  TwinCAT lacks, and it does not model differences in TwinCAT's operators.
- **Members that are not IEC names.** If `Tc2_Standard` declares names that are
  not IEC names, they are vendor names, which ADR-0042 rule 1 governs. How one
  ships beside the selection is decided when a program needs it.
- **CODESYS's `Standard` library.** It becomes another value of the option if
  its declarations differ from IEC's (*Open questions*, fact 3).
- **A standard library per file.** The function and function block
  environments are built once per compilation, so the selection is per
  compilation.
- **Moving dialect properties under the selection.** `CONCAT`'s input count
  under the IEC declaration (REQ-CB-analyzer-056) and `F_TRIG`'s first call
  keep their dialect presets.

## Open questions

These are facts about TwinCAT and CODESYS. They carry the numbers of
ADR-0070's *Facts to establish before accepting*, which says where to find
each.

- **Fact 1a.** Does TwinCAT accept the IEC names, as in `LEN(IN := s)`, when
  `Tc2_Standard` is referenced? If it does, REQ-SLS-analyzer-003 is wrong, and
  the `Tc2_Standard` declarations accept both.
- **Fact 1b.** Does TwinCAT give `Tc2_Standard`'s names when nothing
  references it? If it does not, selecting `Tc2_Standard` with no reference
  may need to be an error.
- **Fact 2.** `Tc2_Standard`'s exact declarations, including fixed `STRING`
  lengths. If a member declares a `STRING` input of fixed length, an argument
  longer than that binds as an assignment to that input's type does. Whether
  the operation then sees the shorter string, as TwinCAT's would, is settled
  with that member.
- **Fact 3.** Whether CODESYS's `Standard` library declares the same names as
  `Tc2_Standard`.
- **Fact 5.** Which IEC names `Tc2_Standard` declares, which TwinCAT provides
  as operators, and which it has neither way. This sets the members.
