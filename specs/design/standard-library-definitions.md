# Design: Standard Libraries and Library Definitions

status: proposed
date: 2026-12-18

## Overview

Some vendors declare the standard functions and function blocks in a library
of their own, under their own input names. Beckhoff's `Tc2_Standard` declares
`LEN` with the input `STR` where IEC 61131-3 has `IN`, and `CONCAT` with
`STR1` and `STR2` where IEC 61131-3 has `IN1` and `IN2`. A TwinCAT program
that names those inputs in a call does not compile against IronPLC's IEC
declarations (P4023), and in TwinCAT a project that does not reference
`Tc2_Standard` has no `LEN` at all.

This design keeps the IEC declarations in the analyzer's Rust tables and adds
two things:

- A **standard library**: a bundled TOML file that says which of the tables'
  functions and function blocks a compilation has with no library reference.
  The profile selects one
  ([ADR-0075](../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-standard-library.md)).
  Each file writes out the names it keeps. The IEC standard libraries keep
  every name; the `twincat` standard library's file keeps only the names
  TwinCAT has with no library reference, so `LEN` and `TON` are not in it.
- A **library definition**: a bundled data file that declares a vendor
  library's functions and function blocks under the vendor's names, each
  running one of the compiler's operations. `Tc2_Standard` is one, in scope
  when a project references it.

The two are independent. Selecting the `twincat` profile reads only its
standard library's file, which lists the names it keeps; it reads no library
definition.
Activating `Tc2_Standard` reads its definition, which brings its names into
visibility. Under the `twincat` profile, `Tc2_Standard` is the only route to
`LEN`, `TON` and its other members. Each entry of a definition runs one of the compiler's
own operations, so the operations, the bytecode and the VM do not change.
[ADR-0074](../adrs/0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md)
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
  function block (`StandardFunctionBlock`, such as `TON`). The analyzer's
  tables list the operations and declare each under IEC 61131-3's name.
- **Standard library.** Which of the tables' functions and function blocks a
  compilation has with no library reference. Exactly one is selected.
- **Library definition.** A file, bundled into the compiler, that declares the
  functions and function blocks of a vendor library and the operation each
  runs. It is in scope only when its library is activated, as a
  [compatibility library](compatibility-libraries.md) is.
- **Entry.** One function or function block in a library definition.
- **`iec61131-3-ed2`, `iec61131-3-ed3`.** The standard libraries IEC 61131-3
  defines in Edition 2 and Edition 3.
- **`twincat`.** The standard library a TwinCAT project has with no library
  reference: the IEC-named functions TwinCAT provides as operators.
- **`Tc2_Standard`.** The library definition of Beckhoff's `Tc2_Standard`.

## Where the standard names come from

The analyzer builds the compilation's standard functions (the function
environment) and standard function blocks (the type environment) from the
tables' names the selected standard library keeps and the entries of the
activated library definitions, and from nothing else. A standard name that neither
declares does not exist in the compilation, and a user may declare it.

- **REQ-SLD-analyzer-001** The standard functions and function blocks of a
  compilation are exactly the tables' names the selected standard library
  keeps, with the tables' declarations, and the entries of the activated
  library definitions, with theirs. A name none of them declares is undeclared: a call
  of it is P4017, and a variable of its type is reported as an undeclared type.

Some names are the same under every standard library, and stay outside the
selection: the `__` compiler intrinsics, which compatibility-library bodies
call ([ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md)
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
  the names of the standard libraries, compared case-sensitively. Any other
  name, including a library definition's, is rejected, and the error lists the
  names.

Discovering a project file never selects a standard library, whatever the
project references.

- **REQ-SLD-sources-001** Discovering a project file leaves the selected
  standard library as the options set it.

## Standard libraries

A standard library is a TOML file, bundled into the compiler beside the
library definitions, that the profile selects. The analyzer reads the selected
standard library's file and no other. The file says:

- which edition's tables it starts from: Edition 3's add `CTU_INT`, `CTD_INT`,
  `CTUD_INT` and `ATAN2` to Edition 2's;
- whether `CONCAT` and the comparison functions (`GT`, `GE`, `EQ`, `LE`, `LT`)
  take more than two inputs;
- which of those tables' names it keeps, each written out.

That is everything it can say. It never renames an input, changes a type or
adds a name the tables do not declare, and none of its keys depends on a
compiler option. The edition and the two extensibility choices replace the
four library flags ADR-0075 removes. A name of the tables it does not keep is
undeclared in the compilation until an activated library declares it.

| Key | Meaning |
|---|---|
| `name` | The standard library's name, as `--standard-library` takes it. |
| `references` | The public sources it was authored from. Not empty. |
| `edition` | `2` or `3`: which edition's tables it starts from. |
| `extensible_concat` | Whether `CONCAT` takes more than two inputs. |
| `extensible_compare` | Whether `GT`, `GE`, `EQ`, `LE` and `LT` take more than two inputs. |
| `keep` | The tables' names the compilation has, each written out. There are no patterns, so the file is the complete list a reviewer checks against the target's documentation. |

| Standard library | `edition` | `extensible_concat` | `extensible_compare` | `keep` |
|---|---|---|---|---|
| `iec61131-3-ed2` | 2 | true | true | every name of the Edition 2 tables |
| `iec61131-3-ed3` | 3 | true | true | every name of the Edition 3 tables |
| `twincat` | 2 | false (it keeps no `CONCAT`) | fact 3 | the names TwinCAT has with no library reference |

For example, the start of the `twincat` file might read:

```toml
name = "twincat"
references = ["https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528853899.html"]
edition = 2
extensible_concat = false
extensible_compare = false
keep = ["ABS", "SQRT", "LN", "LOG", "EXP", "SIN", "COS", "TAN",
        "ASIN", "ACOS", "ATAN", "EXPT", "SEL", "MUX", "MAX", "MIN", "LIMIT",
        "SHL", "SHR", "ROL", "ROR", "TRUNC",
        "INT_TO_REAL", "REAL_TO_INT"]  # and every other kept name
```

The `keep` list is written out in the file, not derived from any library
definition: selecting the `twincat` profile never reads `Tc2_Standard`. A test
holds the two in step instead (REQ-SLD-analyzer-018). The IEC files' lists are
long, mostly the type conversions, and a test holds them to the tables
(REQ-SLD-analyzer-019).

- **REQ-SLD-analyzer-004** With `iec61131-3-ed2` selected, `LEN(IN := s)`
  binds, `LEN(STR := s)` is P4023, and `CONCAT(a, b, c)` binds.
- **REQ-SLD-analyzer-005** With `iec61131-3-ed2` selected, `ATAN2` and
  `CTU_INT` are undeclared, and a program may declare them. With
  `iec61131-3-ed3` selected, both are declared.
- **REQ-SLD-analyzer-006** Every bundled standard library loads, records a
  non-empty list of references, and keeps only names its edition's tables
  declare, each once. Selecting a standard library reads no library
  definition.
- **REQ-SLD-analyzer-019** `iec61131-3-ed2` keeps every name of the Edition 2
  tables, and `iec61131-3-ed3` every name of the Edition 3 tables.

### The `twincat` standard library

The `twincat` standard library keeps the functions with IEC names that
TwinCAT provides as operators, such as `ABS`, `MUX` and the conversions. It
does not keep `LEN`, `CONCAT`, `TON` or any other name TwinCAT has only
through a library. Operators whose names are
not IEC names stay in the `Tc2_BuiltIns` compatibility library, which a
discovered `.plcproj` activates (REQ-CL-sources-008).

Its content comes from a clean-room interface spec of TwinCAT's operators,
authored under Tier B from Beckhoff's public documentation
([authoring policy](../steering/compatibility-library-authoring.md)), as
[tc2-builtins.md](library-interfaces/tc2-builtins.md) is, and its `references`
are the pages that spec cites. If the spec shows that TwinCAT declares an
operator differently from IEC 61131-3, such as with other input names, a
standard library cannot express it, and that operator needs a design of its
own (*Open questions*, fact 3).

- **REQ-SLD-analyzer-007** With `twincat` selected and `Tc2_Standard` not
  activated, `LEN(STR := s)` is P4017, and a variable of type `TON` is
  reported as an undeclared type.
- **REQ-SLD-analyzer-018** No name the `twincat` standard library keeps is
  declared by the `Tc2_Standard` definition, so activating `Tc2_Standard`
  under the `twincat` profile is never a duplicate.

## Library definitions

A library definition specifies every member of its library: for each, its
name, its inputs, its outputs or return type, and the operation it runs. No
entry depends on a compiler option.

### Bundled and checked

Definitions live in `compiler/analyzer/resources/definitions/`, one file per
library, beside the standard libraries in
`compiler/analyzer/resources/standard-libraries/`, and are embedded in the compiler when it is built. The compiler reads
no definition from outside itself, and the user cannot supply one: each
definition is a real target's ([ADR-0036](../adrs/0036-no-ironplc-dialect.md)).

Each entry names the operation it runs. When the analyzer loads a definition,
it checks every entry against that operation, so an entry can never disagree
with what the compiler emits for it (ADR-0042, "Rejected: manifest-bound
unnamed builtins"). A definition that fails the check does not load: the
compilation reports an internal error (P9998) naming the entry, and the test
below fails first.

- **REQ-SLD-analyzer-008** Loading a definition checks each entry against its
  operation: a function's inputs are exactly the operation's operands, each
  once; each input's type can be converted to a type the operation accepts at
  that operand; and the operation's result can be converted to the entry's
  return type. A function block's inputs, outputs and internal fields are the
  operation's fields, each once, of the same types. An entry that does not fit
  its operation, or that names an unknown operation or type, fails the load,
  and the error names the entry.
- **REQ-SLD-analyzer-009** Every bundled definition loads, and each records a
  non-empty list of the references it was authored from.

The names of inputs, outputs and fields are the definition's own. The check
holds operands and types to the operation, not names, which is what lets one
operation serve `IN` and `STR` alike.

### Input order

An entry lists its inputs in the vendor's order. Where that is not the
operation's order, each input says which operand it is. Call binding maps a
named or positional argument to the entry's input, and the input to its
operand, before lowering. `Tc2_Standard` lists its string inputs in IEC
61131-3's order (`MID(STR, LEN, POS)`, `REPLACE(STR1, STR2, L, P)`), so its
entries need no operand numbers; another vendor's may.

- **REQ-SLD-analyzer-010** A call of an entry whose inputs give operand
  numbers binds each argument to the operand its input names, by name and by
  position.

### Conversions at the declared types

An entry's types are the vendor's. A call converts each argument to its
input's type as an assignment to that input would, and converts the
operation's result to the entry's return type. Where the types are the same
as the operation's, there is nothing to convert.

`Tc2_Standard`'s strings are `STRING(255)`. A string longer than 255
characters passed to its `LEN` is truncated to 255 before `LEN` sees it, and
its `CONCAT` returns at most 255 characters.

- **REQ-SLD-codegen-001** A call of an entry converts each argument to the
  entry's input type and the result to the entry's return type, as an
  assignment would.

### Behavior

A definition changes declarations only. An entry runs the operation's one
implementation. Where a vendor's operation behaves differently from IEC
61131-3's in a way its declaration does not show, such as the result of
`MID` with a position past the end, the difference is a behavior policy
([ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md)), and
the profile selects the vendor's alternative. A policy applies to the
operation whichever declaration names it: `F_TRIG`'s first call follows
`--policy-f-trig-first-call` whether `F_TRIG` comes from an IEC standard
library or from `Tc2_Standard` ([behavior-policies.md](behavior-policies.md)).

### Entries IronPLC cannot run yet

A definition specifies all of its library's members, including those IronPLC
has no operation for. Such an entry names no operation. Its name is declared,
so a program that uses it is told why it does not compile, rather than that
the name does not exist.

- **REQ-SLD-analyzer-011** An entry with no operation is declared, and is not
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
| `name` | top level | The library's name, as a reference names it. |
| `vendor` | top level | Who defines the library. |
| `references` | top level | The public sources it was authored from. Not empty. |
| `[[function]]` | top level | One function entry. |
| `[[function_block]]` | top level | One function block entry. |
| `name` | entry | The name the program writes. |
| `operation` | entry | The compiler's operation, with its parameters where it has them, such as a conversion's source and target types or a counter's width. Absent for an entry IronPLC cannot run yet. |
| `inputs` | entry | `{ name, type }` for each input, in the vendor's order, with `operand` where the input is not the operation's operand at the same position. |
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
vendor = "Beckhoff"
references = ["https://infosys.beckhoff.com/content/1033/tcplclib_tc2_standard/74418699.html"]

[[function]]
name = "LEN"
operation = "LEN"
returns = "INT"
inputs = [{ name = "STR", type = "STRING(255)" }]

[[function_block]]
name = "TON"
operation = "TON"
inputs = [{ name = "IN", type = "BOOL" }, { name = "PT", type = "TIME" }]
outputs = [{ name = "Q", type = "BOOL" }, { name = "ET", type = "TIME" }]
```

The exact spelling of each operation's name and parameters is fixed by the
change that introduces the format, with the operations `Tc2_Standard` needs.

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

The requirements below hold with the `twincat` standard library selected and
`Tc2_Standard` activated.

- **REQ-SLD-analyzer-012** Each entry that `tc2-standard.md` lists has the
  declaration it lists: for a function, its inputs and return type; for a
  function block, its inputs and outputs.
- **REQ-SLD-analyzer-013** `LEN(STR := s)` binds with no problem.
- **REQ-SLD-analyzer-014** `LEN(IN := s)` is P4023.
- **REQ-SLD-analyzer-015** `CONCAT` takes exactly `STR1` and `STR2`:
  `CONCAT(STR1 := a, STR2 := b)` binds, and `CONCAT(a, b, c)` is P4018.
- **REQ-SLD-codegen-002** `LEN(STR := 'Hello')` is 5, and
  `CONCAT(STR1 := 'Iron', STR2 := 'PLC')` is `'IronPLC'`.
- **REQ-SLD-codegen-003** `LEN(STR := s)`, where `s` is a `STRING(300)`
  holding 300 characters, is 255, and `CONCAT` of two 200-character strings
  is the first 255 characters of their concatenation.

REQ-SLD-analyzer-014 holds only if TwinCAT rejects the IEC names when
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

Nothing else activates a library definition. The profile does not, and
neither does checking files with no project: a TwinCAT `.st` file checked on
its own has no references, so its `LEN` is undeclared until `--library
Tc2_Standard` activates the definition. TwinCAT's rules for which libraries a
project has are not reproduced by a default.

- **REQ-SLD-sources-003** With the `twincat` profile and no project file
  discovered, no library definition is activated unless `--library` names
  it.

In TwinCAT, whether a project sees the items of a library that one of its
libraries references depends on how that reference is configured. IronPLC
activates a library definition only by the project's own reference or by
`--library`, as it activates any compatibility library; a library's own
references activate nothing (*Non-goals*).

## Libraries are additive

A library adds names. A library, ST or definition, never replaces a name of
the selected standard library: one that declares such a name is a duplicate,
as a user's declaration is (REQ-CL-analyzer-007).

- **REQ-SLD-analyzer-016** An activated library that declares a function of
  the selected standard library is P4016, and one that declares a function
  block of it is P4015, whether the library is ST or a definition.

Under the `twincat` standard library, `Tc2_Standard` collides with nothing.
Under an IEC standard library, each of its standard names is a duplicate.

This settles the half of *Collision resolution / precedence* in
[compatibility-libraries.md](compatibility-libraries.md) that concerns a
library and the standard surface. A collision between two libraries stays
deferred there, and so does a project's own declaration of a name a library
declares (*Non-goals*).

## The library prefix

With `--allow-qualified-names`, a type name or a function call may carry the
library it comes from ([compatibility-libraries.md](compatibility-libraries.md),
*A prefix on a type name*, *A prefix on a function call*). A library
definition's name is a valid prefix for its entries, as an ST library's is for
its declarations.

- **REQ-SLD-analyzer-017** With `Tc2_Standard` activated, `Tc2_Standard.TON`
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
standard libraries' names.

## Documentation

Each page under `docs/reference/standard-library/` keeps the one declaration
it shows today, IEC 61131-3's, and its playground example. A page does not
show each profile's or library's declaration of its name. Instead, every page
links to one reference page that says how a profile changes the standard
functions and function blocks. This keeps the pages small; the cost is that a
reader of the `LEN` page sees `Tc2_Standard`'s `STR` only by following the
link.

- **The standard libraries.** One reference page: each standard library,
  which profile selects it, that `--standard-library` overrides it, and which
  names each leaves out. For `twincat`, the names that need `Tc2_Standard`.
- **Each library definition.** One reference page per definition, written by
  hand: each entry's declaration, and where it differs from IEC 61131-3's (the
  input names, `STRING(255)`, `CONCAT`'s two inputs). The compatibility
  libraries reference page says that a library may be a definition, and that
  `Tc2_Standard` is one.
- **The link.** Each standard function's and function block's page carries the
  same short note, shared through `docs/includes/`, linking to the standard
  libraries page.
- **Problem codes.** `P9004.rst`, and on `P4017.rst`, that under the `twincat`
  profile a `Tc2_Standard` member needs the reference.
- **Playground examples** on the standard library pages keep running under the
  default profile.

The docs build checks a library definition's page against its definition file,
as `docs/extensions/ironplc_flags.py` checks the flag and dialect pages
against `options.rs`, and `sphinx-build -W` turns a failed check into a failed
build. The check fails when a declaration on the page differs from its entry,
when it names an entry the definition does not have, or when an entry has no
declaration on the page. The docs build enforces this itself, so it carries no
requirement marker.

## Worked examples

### TcUnit

TcUnit 1.3.1 references `Tc2_Standard`, `Tc2_System`, `Tc2_Utilities`,
`SysFile` and `SysDir` ([tcunit-support.md](tcunit-support.md)).

- `ironplcc check --profile twincat TcUnit` reports no P6011 for
  `Tc2_Standard` and no P4023. `LEN(STR := s)` binds to the `Tc2_Standard`
  definition's `LEN`, and runs the operation `LEN(s)` runs today, on `s`
  converted to `STRING(255)`. The other references are diagnosed as before.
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

- **Moving the IEC declarations into data.** They stay in the Rust tables. A
  standard library's file only lists which of their names it keeps.
- **User-supplied files.** A user selects among the bundled standard
  libraries and definitions. A definition of their own could declare names no
  target has (ADR-0036).
- **A standard library per file.** The function and function block
  environments are built once per compilation, so the selection is per
  compilation.
- **ST bodies in a definition.** Every entry of a definition runs an operation
  or declares that IronPLC has none. A vendor library whose members can be
  written in ST is an ST compatibility library.
- **A default reference.** No profile treats `Tc2_Standard`, or any library,
  as referenced.
- **A library's own references.** Whether a project sees the items of a
  library another library references depends, in TwinCAT, on how that
  reference is configured. Reproducing that is deferred.
- **Shadowing.** TwinCAT lets a project declare its own `TON` or `DELETE`,
  which then overrides the library's. IronPLC keeps reporting a duplicate;
  resolving a project's declaration against a library's is deferred with the
  rest of *Collision resolution / precedence*.
- **Overloads that combine names**, such as an input that answers to both an
  IEC and a vendor name. The maintainer expects them in the distant future.
- **A profile overlay on the docs pages**, which would show a page's
  declarations as a chosen profile and its libraries have them. It may come
  later.
- **CODESYS.** The `codesys` profile's standard library, and a definition of
  CODESYS's `Standard` library, follow the pattern of `twincat` and
  `Tc2_Standard` once fact 4 is established. Until then the `codesys` profile
  keeps what the `codesys` dialect preset gives today.
- **Data types.** A definition declares functions and function blocks. If
  `Tc2_Standard` declares data types (*Open questions*, fact 2), the format
  grows to declare them.

## Open questions

These are facts about TwinCAT and CODESYS. They carry the numbers of
ADR-0074's *Facts*, which says where to find each.

- **Fact 1.** Does TwinCAT accept the IEC names, as in `LEN(IN := s)`, when
  `Tc2_Standard` is referenced? If it does, REQ-SLD-analyzer-014 is wrong, and
  an input needs two names, which is the overloads under *Non-goals*.
- **Fact 2.** The rest of `Tc2_Standard`'s members and their declarations.
  Its strings are `STRING(255)`.
- **Fact 3.** Which IEC names TwinCAT has with no library reference, and
  whether it declares any of them differently from IEC 61131-3. This sets the
  `twincat` standard library's list, and whether its `CONCAT` and comparisons
  are extensible.
- **Fact 4.** What CODESYS has with no library reference, and what its
  `Standard` library declares.
