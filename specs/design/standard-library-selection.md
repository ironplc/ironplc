# Design: Standard Library Selection

status: proposed
date: 2026-12-15

## Overview

Some vendors declare the standard functions and function blocks in a library
of their own, under their own input names. Beckhoff's `Tc2_Standard` declares
`LEN` with the input `STR` where IEC 61131-3 has `IN`, and `CONCAT` with
`STR1` and `STR2` where IEC 61131-3 has `IN1` and `IN2`. A TwinCAT program
that names those inputs in a call does not compile against IronPLC's IEC
declarations (P4023).

This design lets a compilation select its **standard library**: a complete
definition, bundled with the compiler as data, of every standard function and
function block the compilation has. The default is IEC 61131-3's, which
declares exactly what IronPLC declares today. Selecting `Tc2_Standard` gives
the compilation TwinCAT's standard functions and function blocks, with
TwinCAT's declarations. Each entry of a definition runs one of the compiler's
own operations, so lowering, the bytecode and the VM do not change.
[ADR-0074](../adrs/0074-a-compilation-selects-its-standard-library-explicitly.md)
records why this option and not the others.

> **Requirement markers.** This document carries `REQ-SLS-*` requirement
> markers (area `SLS` = standard library selection) for each testable claim,
> per the [design requirement](../steering/development-standards.md). They
> become build-enforced when the owning crates (`parser`, `analyzer`,
> `sources`, `codegen`, `mcp` and `playground`) list this document in their
> `build.rs` and carry the matching `#[spec_test]` conformance tests.

## Terms

- **Standard library.** The standard functions and function blocks a
  compilation has with no activation step. Exactly one is selected in every
  compilation. It is not a
  [compatibility library](compatibility-libraries.md): a compatibility library
  is dormant until activated and adds names, while a standard library is always
  there and is every standard name the compilation has.
- **Definition.** The file that specifies a standard library. It lists every
  function and function block of the standard library, and nothing else does.
- **Entry.** One function or function block in a definition.
- **Operation.** What the compiler runs for an entry: a built-in function
  (`BuiltinFunction`, such as `LEN` or a conversion) or a standard function
  block (`StandardFunctionBlock`, such as `TON`). Operations are the
  compiler's; a definition only names them.
- **`iec61131-3`.** The standard library IEC 61131-3 defines, as IronPLC
  declares it.
- **`Tc2_Standard`.** The standard library a TwinCAT program has: the members
  Beckhoff's `Tc2_Standard` declares, and the functions with IEC names that
  TwinCAT provides as operators.

## The option

`--standard-library <NAME>` selects the standard library by its definition's
name. It is a field of `CompilerOptions` that holds the name, so every surface
that builds compiler options can set it:

| Surface | How the user selects it |
|---|---|
| `ironplcc` | `--standard-library`, on every command that takes `--dialect` |
| Language server and VS Code | the `ironplc.standardLibrary` setting, beside `ironplc.dialect` |
| MCP server | `standard_library` in the options object of a tool |
| Playground | a selector beside the dialect |

A definition is named as its vendor names the library, so the user writes the
name their project's references show. `iec61131-3` names IEC 61131-3's, since
IEC 61131-3 gives it no name.

- **REQ-SLS-parser-001** The default compiler options select the
  `iec61131-3` standard library, and so does the preset of every dialect.
- **REQ-SLS-analyzer-001** The names of the standard libraries are exactly
  the names of the bundled definitions, compared case-sensitively. Any other
  name is rejected, and the error lists the names.

It is not an `--allow-*` flag, because it enables no syntax, and it is not a
behavior policy, because it chooses declarations rather than what an
operation does. A dialect preset never selects it, and discovering a project
file never selects it (REQ-SLS-sources-003). It composes freely with dialects,
flags and policies
([ADR-0038](../adrs/0038-no-restrictions-on-flag-combinations.md)). A TwinCAT
program is compiled with:

```
ironplcc check --dialect twincat --standard-library Tc2_Standard path/to/project
```

## Definitions

A definition specifies every function and function block of its standard
library: for each, its name, its inputs, its outputs or return type, and the
operation it runs. The analyzer builds the compilation's standard functions
(the function environment) and standard function blocks (the type
environment) from the selected definition alone. Nothing falls back to
another definition: a name the definition does not list does not exist in the
compilation, and a user may declare it as their own.

- **REQ-SLS-analyzer-002** The standard functions and function blocks of a
  compilation are exactly the entries of the selected definition. A name the
  definition lists is declared as the definition declares it, and a standard
  name it does not list is undeclared.

Some names are the same under every standard library, and stay in code: the
`__` compiler intrinsics, which compatibility-library bodies call
([ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md)
rule 3); the function-like operators of the dialect axis, such as `SIZEOF`
(ADR-0042 rule 4); and the elementary types.

- **REQ-SLS-analyzer-003** `__TRUNC` and `__MOD` are declared under every
  standard library, and so is `SIZEOF` when `allow_sizeof` is on.

### Bundled and checked

Definitions live in `compiler/analyzer/resources/standard-libraries/`, one
file per standard library, and are embedded in the compiler when it is built.
The compiler reads no definition from outside itself, and the user cannot
supply one: each definition is a real target's
([ADR-0036](../adrs/0036-no-ironplc-dialect.md)).

Each entry names the operation it runs. When the analyzer loads a definition,
it checks every entry against that operation, so an entry can never disagree
with what the compiler emits for it (ADR-0042, "Rejected: manifest-bound
unnamed builtins"). A definition that fails the check does not load: the
compilation reports an internal error (P9998) naming the entry, and the test
below fails first.

- **REQ-SLS-analyzer-004** Loading a definition checks each entry against its
  operation: a function's inputs are as many as the operation's operands, in
  the same order, each of a type the operation accepts, and its return type is
  one the operation produces; a function block's inputs, outputs and internal
  fields are the operation's fields, in the same order and of the same types.
  An entry that does not fit its operation, or that names an unknown
  operation, type or compiler option, fails the load, and the error names the
  entry.
- **REQ-SLS-analyzer-005** Every bundled definition loads, and each records a
  non-empty list of the references it was authored from.

The names of inputs, outputs and fields are the definition's own. The check
holds positions and types to the operation, not names, which is what lets one
operation serve `IN` and `STR` alike.

### Entries that depend on a dialect option

An entry may name a compiler option it depends on. `requires` declares the
entry only when the option is on, and `unless` only when it is off. This is how
the `iec61131-3` definition keeps what the dialects give today:

- `CTU_INT`, `CTD_INT` and `CTUD_INT` require `allow_int_counter_names`.
- `CONCAT` has two entries: an extensible one that requires
  `allow_extensible_concat`, and one with exactly `IN1` and `IN2` unless it
  is on (REQ-CB-analyzer-056).

- **REQ-SLS-analyzer-006** An entry that `requires` a compiler option is
  declared only when that option is on, and an entry declared `unless` an
  option only when it is off.

`F_TRIG`'s first call is a behavior policy, not part of any definition. It
follows `--policy-f-trig-first-call` under every standard library
([behavior-policies.md](behavior-policies.md)).

### Entries IronPLC cannot run yet

A definition specifies all of its library's items, including those IronPLC has
no operation for. Such an entry names no operation. Its name is declared, so
a program that uses it is told why it does not compile, rather than that the
name does not exist.

- **REQ-SLS-analyzer-007** An entry with no operation is declared, and is not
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
| `name` | top level | The standard library's name, as `--standard-library` takes it. |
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
| `requires`, `unless` | entry | A compiler option the entry depends on. |

A type is an elementary type (`INT`, `STRING`, `STRING(255)`) or a generic
category (`ANY_NUM`, `ANY_STRING`). For example, `Tc2_Standard`'s `LEN` and
`TON` might read:

```toml
name = "Tc2_Standard"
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
change that introduces the format, with the operations the `iec61131-3`
definition needs.

## The `iec61131-3` definition

The `iec61131-3` definition is generated from the analyzer's tables
(`stdlib_function.rs`, `stdlib_conversion_function.rs`,
`stdlib_time_function.rs`, `operator_function_form.rs` and
`stdlib_function_block.rs`) and replaces them. It declares exactly what they
declare, under every combination of options, so every existing test of a
standard function or function block still holds.

- **REQ-SLS-analyzer-008** With `iec61131-3` selected, `LEN(IN := s)` binds
  and `LEN(STR := s)` is P4023.

## The `Tc2_Standard` definition

The `Tc2_Standard` definition specifies every standard function and function
block a TwinCAT program has:

- the members Beckhoff's `Tc2_Standard` declares, with `Tc2_Standard`'s
  declarations, whether or not their names are IEC names;
- the functions with IEC names that TwinCAT provides as operators, such as
  `ABS` and the conversions, with TwinCAT's declarations
  ([tc2-builtins.md](library-interfaces/tc2-builtins.md));
- and no IEC name TwinCAT has neither way.

Its content comes from `library-interfaces/tc2-standard.md`, a clean-room
interface spec authored under Tier B from Beckhoff's public documentation
([authoring policy](../steering/compatibility-library-authoring.md)). That spec
is merged before the definition, and the definition's `references` are the
pages it cites. Operators whose names are not IEC names stay in the
`Tc2_BuiltIns` compatibility library, which a discovered `.plcproj` activates
(REQ-CL-sources-008); the definition does not repeat them.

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

- **REQ-SLS-analyzer-009** With `Tc2_Standard` selected, each entry that
  `tc2-standard.md` lists has the declaration it lists: for a function, its
  inputs and return type; for a function block, its inputs and outputs.
- **REQ-SLS-analyzer-010** With `Tc2_Standard` selected, `LEN(STR := s)`
  binds with no problem.
- **REQ-SLS-analyzer-011** With `Tc2_Standard` selected, `LEN(IN := s)` is
  P4023.
- **REQ-SLS-analyzer-012** With `Tc2_Standard` selected, `CONCAT` takes
  exactly `STR1` and `STR2` whether or not `allow_extensible_concat` is on:
  `CONCAT(STR1 := a, STR2 := b)` binds, and `CONCAT(a, b, c)` is P4018.
- **REQ-SLS-codegen-001** With `Tc2_Standard` selected,
  `LEN(STR := 'Hello')` is 5 and `CONCAT(STR1 := 'Iron', STR2 := 'PLC')` is
  `'IronPLC'`.
- **REQ-SLS-codegen-002** A call of a `Tc2_Standard` entry by its input names
  compiles to the same code as the same call by position with `iec61131-3`
  selected, where both definitions name the same operation.

REQ-SLS-analyzer-011 holds only if TwinCAT rejects the IEC names when
`Tc2_Standard` is referenced (*Open questions*, fact 1a).

## Libraries are additive

A compatibility library adds names. It never replaces an entry of the
selected standard library: a library that declares one is a duplicate, as a
user's declaration is (REQ-CL-analyzer-007).

- **REQ-SLS-analyzer-013** Under any standard library, an activated
  compatibility library that declares a function of the selected standard
  library is P4016, and one that declares a function block of it is P4015.

This settles the half of *Collision resolution / precedence* in
[compatibility-libraries.md](compatibility-libraries.md) that concerns a
library and the standard surface. A collision between two libraries stays
deferred there.

## References to the standard library

The selection is independent of the project's references: a reference never
selects a standard library, and a standard library may be selected with no
reference to it. With `Tc2_Standard` selected, a reference to `Tc2_Standard`
names what the compilation already has, so it activates nothing. Without the
selection, the reference is what it is today: a library IronPLC does not
bundle, which is P6011.
[ignored-library-references.md](ignored-library-references.md) is for
references a project does not need, and a project that uses `Tc2_Standard`'s
names needs it.

- **REQ-SLS-sources-001** With `Tc2_Standard` selected, a reference to
  `Tc2_Standard`, from a project file or from `--library`, activates no library
  and yields no diagnostic.
- **REQ-SLS-sources-002** With another standard library selected, a reference
  to `Tc2_Standard` is P6011, as before, and its message says that
  `--standard-library Tc2_Standard` selects it.
- **REQ-SLS-sources-003** Discovering a project file leaves the selected
  standard library as the options set it, whatever the project references.

Reference matching is case-sensitive, as for a library
(REQ-CL-sources-003): `tc2_standard` is not `Tc2_Standard`.

## The library prefix

With `--allow-qualified-names`, a type name or a function call may carry the
library it comes from ([compatibility-libraries.md](compatibility-libraries.md),
*A prefix on a type name*, *A prefix on a function call*). With `Tc2_Standard`
selected, `Tc2_Standard` is the library that declares its entries, so its name
is a valid prefix for them.

- **REQ-SLS-analyzer-014** With `Tc2_Standard` selected, `Tc2_Standard.TON`
  names `TON` and `Tc2_Standard.LEN(STR := s)` calls `LEN`. With `iec61131-3`
  selected, both prefixes are reported, as REQ-CL-analyzer-008 and
  REQ-CL-analyzer-011 have it.

A `Tc2_Standard` prefix before a name the definition does not list stays
reported (`Tc2_Standard.T_AmsNetId`: `Tc2_System` declares that type).

## The other surfaces

The MCP server and the playground take the selection as they take the dialect.

- **REQ-SLS-mcp-001** The MCP tools accept `standard_library` in their options
  object, with the names of REQ-SLS-analyzer-001. `list_options` lists the
  standard libraries and marks the default.
- **REQ-SLS-playground-001** The playground compiles with the standard library
  its caller names, and with `iec61131-3` when the caller names none.

The language server reads `ironplc.standardLibrary` as it reads
`ironplc.dialect`, and the VS Code extension declares the setting with the
bundled names.

## Documentation

- A reference page for the option, which says what each standard library is,
  that `iec61131-3` is the default under every dialect, and which command
  compiles a TwinCAT project.
- On each standard function's and function block's page under
  `docs/reference/standard-library/`, its `Tc2_Standard` declaration beside
  its IEC one, or that TwinCAT does not have it.
- `P9004.rst`, and on `P6011.rst`, what to do for a reference to
  `Tc2_Standard`.
- The compatibility-libraries reference page, which says that
  `Tc2_Standard.TON` is reported: it is accepted with `Tc2_Standard` selected.

## Worked examples

### TcUnit

TcUnit 1.3.1 references `Tc2_Standard`, `Tc2_System`, `Tc2_Utilities`,
`SysFile` and `SysDir` ([tcunit-support.md](tcunit-support.md)).

- `ironplcc check --dialect twincat TcUnit` reports P6011 for `Tc2_Standard`,
  naming `--standard-library Tc2_Standard`, and P4023 for each call by
  `Tc2_Standard`'s input names.
- `ironplcc check --dialect twincat --standard-library Tc2_Standard TcUnit`
  reports neither. `LEN(STR := s)` binds to the `Tc2_Standard` definition's
  `LEN`, and runs the operation `LEN(s)` runs today. The other references are
  diagnosed as before.

### AstroBROT

AstroBROT references `Tc3_Module`, which it does not use, and
`Tc2_Standard`, whose function blocks, such as `TON`, it does
([ignored-library-references.md](ignored-library-references.md)). With
`--standard-library Tc2_Standard`, the reference to `Tc2_Standard` is
satisfied and `TON` is TwinCAT's. `--ignore-library` is then needed only for
`Tc3_Module`.

## Non-goals

- **User-supplied definitions.** A user selects among the bundled definitions.
  A definition of their own could declare names no target has (ADR-0036).
- **A standard library per file.** The function and function block
  environments are built once per compilation, so the selection is per
  compilation.
- **Moving dialect properties into the selection.** `CONCAT`'s input count
  under the `iec61131-3` definition and `F_TRIG`'s first call stay on the
  dialect axis for now.
- **Overloads that combine names**, such as an input that answers to both an
  IEC and a vendor name. The maintainer expects them in the distant future.
- **CODESYS's `Standard` library.** It becomes another definition if its
  declarations differ from IEC's (*Open questions*, fact 3).
- **Data types.** A definition declares functions and function blocks. If
  `Tc2_Standard` declares data types (*Open questions*, fact 5), the format
  grows to declare them.

## Open questions

These are facts about TwinCAT and CODESYS. They carry the numbers of
ADR-0074's *Facts to establish before accepting*, which says where to find
each.

- **Fact 1a.** Does TwinCAT accept the IEC names, as in `LEN(IN := s)`, when
  `Tc2_Standard` is referenced? If it does, REQ-SLS-analyzer-011 is wrong, and
  an input needs two names, which is the overloads under *Non-goals*.
- **Fact 2.** `Tc2_Standard`'s exact declarations, including fixed `STRING`
  lengths. If a member declares a `STRING` input of fixed length, an argument
  longer than that binds as an assignment to that input's type does. Whether
  the operation then sees the shorter string, as TwinCAT's would, is settled
  with that member.
- **Fact 3.** Whether CODESYS's `Standard` library declares the same names as
  `Tc2_Standard`.
- **Fact 5.** TwinCAT's whole standard surface: which names `Tc2_Standard`
  declares, which TwinCAT provides as operators, which IEC names it has
  neither way, and whether `Tc2_Standard` declares data types. This sets the
  entries of the `Tc2_Standard` definition.
