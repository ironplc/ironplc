# Design: Base Sets and Library Definitions

status: partially implemented
date: 2026-12-28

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

- A **base set**: what a compilation has with no library reference. It is a
  bundled TOML file, which writes out which of the tables' functions and
  function blocks it keeps, with any ST source for vendor functions and data
  types the target has with no reference. The profile selects one
  ([ADR-0075](../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md)).
  The IEC base sets keep every name. The `twincat` base set keeps only the
  names TwinCAT has with no library reference, so `LEN` and `TON` are not in
  it, and it holds what the `Tc2_BuiltIns` compatibility library holds today,
  which it replaces.
- A **library definition**: a bundled data file that declares a vendor
  library's functions and function blocks under the vendor's names, each
  running one of the compiler's operations. `Tc2_Standard` is one, in scope
  when a project references it.

The two are independent. Selecting the `twincat` profile reads only its base
set; it reads no library definition. Activating `Tc2_Standard` reads its
definition, which brings its names into visibility. Under the `twincat`
profile, `Tc2_Standard` is the only route to `LEN`, `TON` and its other
members. Each entry of a definition runs one of the compiler's own operations,
so the operations, the bytecode and the VM do not change.
[ADR-0074](../adrs/0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md)
records why this option and not the others.

> **Requirement markers.** This document carries `REQ-BSD-*` requirement
> markers (area `BSD` = base sets and definitions) for each testable claim,
> per the [design requirement](../steering/development-standards.md). They
> become build-enforced when the owning crates (`parser`, `base-sets`,
> `analyzer`, `sources`, `codegen`, `mcp` and `playground`) list this document in their
> `build.rs` and carry the matching `#[spec_test]` conformance tests.

## Terms

- **Operation.** What the compiler runs for a call or an instance: a built-in
  function (`BuiltinFunction`, such as `LEN` or a conversion) or a standard
  function block (`StandardFunctionBlock`, such as `TON`). The analyzer's
  tables list the operations and declare each under IEC 61131-3's name.
- **Base set.** Which of the tables' functions and function blocks a
  compilation has with no library reference. Exactly one is selected.
- **Library definition.** A file, bundled into the compiler, that declares the
  functions and function blocks of a vendor library and the operation each
  runs. It is in scope only when its library is activated, as a
  [compatibility library](compatibility-libraries.md) is.
- **Entry.** One function or function block in a library definition.
- **`iec61131-3-ed2`, `iec61131-3-ed3`.** The base sets IEC 61131-3
  defines in Edition 2 and Edition 3.
- **`rusty`.** The base set of RuSTy's built-in functions and its standard
  library, `iec61131std`.
- **`twincat`.** The base set a TwinCAT project has with no library
  reference: the IEC-named functions TwinCAT provides as operators.
- **`Tc2_Standard`.** The library definition of Beckhoff's `Tc2_Standard`.

## Where the standard names come from

The analyzer builds the compilation's standard functions (the function
environment) and standard function blocks (the type environment) from the
tables' names the selected base set keeps and the entries of the
activated library definitions, and from nothing else. A standard name that neither
declares does not exist in the compilation, and a user may declare it.

- **REQ-BSD-analyzer-001** The standard functions and function blocks of a
  compilation are exactly the tables' names the selected base set
  keeps, with the tables' declarations, and the entries of the activated
  library definitions, with theirs. A name none of them declares is undeclared: a call
  of it is P4017, and a variable of its type is reported as an undeclared type.

Some names are the same under every base set, and stay outside the
selection: the `__` compiler intrinsics, which compatibility-library bodies
call ([ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md)
rule 3); the function-like operators of the dialect, such as `SIZEOF`
(ADR-0042 rule 4); and the elementary types.

- **REQ-BSD-analyzer-002** `__TRUNC` and `__MOD` are declared under every
  base set, and so is `SIZEOF` when `allow_sizeof` is on.

## Selecting the base set

The profile selects the base set, and `--base-set <NAME>`
replaces the profile's selection (ADR-0075):

| Profile | Base set |
|---|---|
| `iec61131-3-ed2` (default) | `iec61131-3-ed2` |
| `iec61131-3-ed3` | `iec61131-3-ed3` |
| `rusty` | `rusty` |
| `codesys` | `codesys` |
| `twincat` | `twincat` |
| `oip` | `oip` |

`--base-set` is a field of `CompilerOptions` that holds the name, so
every surface that builds compiler options can set it:

| Surface | How the user selects it |
|---|---|
| `ironplcc` | `--base-set`, on every command that takes `--profile` |
| Language server and VS Code | the `ironplc.baseSet` setting, beside `ironplc.profile` |
| MCP server | `base_set` in the options object of a tool |
| Playground | a selector beside the profile |

- **REQ-BSD-parser-001** The default compiler options select the
  `iec61131-3-ed2` base set, and each profile selects the standard
  library the table above gives it.
- **REQ-BSD-base-sets-004** The names `--base-set` takes are exactly
  the names of the base sets, compared case-sensitively. Any other
  name, including a library definition's, is rejected, and the error lists the
  names.

Discovering a project file never selects a base set, whatever the
project references.

- **REQ-BSD-sources-001** Discovering a project file leaves the selected
  base set as the options set it.

## Base sets

A base set is a directory, bundled into the compiler when it is built, in the
`ironplc-base-sets` crate (`compiler/base-sets/resources/`). It holds a
`base-set.toml` file and any ST source files that file lists. The crate parses
the files into plain data and knows nothing of the analyzer's tables; the
analyzer depends on it, checks each keep list against its tables, and parses
the ST sources. The profile selects one base set, and the compiler reads the
selected base set and no other. The file says:

- which edition's tables it starts from: Edition 3's add `CTU_INT`, `CTD_INT`,
  `CTUD_INT` and `ATAN2` to Edition 2's;
- whether `CONCAT` and the comparison functions (`GT`, `GE`, `EQ`, `LE`, `LT`)
  take more than two inputs;
- which of those tables' names it keeps, each written out;
- the declaration its target gives a kept function, where that differs from
  the tables' ([ADR-0078](../adrs/0078-a-base-set-declares-a-kept-name-its-target-declares-differently-with-an-entry.md));
- which ST source files it adds;
- which names stand for a list of its own functions, one of which the
  argument's type selects
  ([ADR-0094](../adrs/0094-a-base-set-declares-an-overloaded-name-as-a-list-of-its-own-functions.md)).

That is everything it can say. It changes a kept name's declaration only
through an entry. Only its overloads depend on a compiler option: they are
declared when `--allow-base-set-overloads` is on (*Overloads*, below).
The edition and the two extensibility choices replace the four library flags
ADR-0075 removes. A name of the tables it does not keep is undeclared in the
compilation until an activated library declares it.

| Key | Meaning |
|---|---|
| `name` | The base set's name, as `--base-set` takes it. |
| `references` | The public sources it was authored from. Not empty. |
| `edition` | `2` or `3`: which edition's tables it starts from. |
| `extensible_concat` | Whether `CONCAT` takes more than two inputs. |
| `extensible_compare` | Whether `GT`, `GE`, `EQ`, `LE` and `LT` take more than two inputs. |
| `keep` | The tables' names the compilation has, each written out. There are no patterns, so the file is the complete list a reviewer checks against the target's documentation. |
| `[[function]]` | A function entry, in the format of a library definition's (*Format*, below): the declaration of a function the base set keeps, which replaces the tables' declaration of it. Absent for none. |
| `[[overload]]` | An overload entry: a `name` and a written-out list of `implementations`, each a function the base set has. The argument's type selects one (*Overloads*, below). Absent for none. |
| `sources` | ST files in the base set's directory, declaring the vendor functions, function blocks and data types the target has with no library reference whose names are not the tables'. Absent for none. |
| `system_globals` | The globals the compiler provides that the ST sources read: `uptime` (`__SYSTEM_UP_TIME` and `__SYSTEM_UP_LTIME`) and `time-of-day` (`__SYSTEM_TIME_OF_DAY`). A compilation that selects the base set has them, whether or not its `--allow-system-*` flags are on. Absent for none. |

| Base set | `edition` | `extensible_concat` | `extensible_compare` | `keep` | `sources` |
|---|---|---|---|---|---|
| `iec61131-3-ed2` | 2 | true | true | every name of the Edition 2 tables | none |
| `iec61131-3-ed3` | 3 | true | true | every name of the Edition 3 tables | none |
| `rusty` | 3 | true | true | the names RuSTy provides, with an entry for `TRUNC` | `TIME` |
| `codesys` | 2 | false | false | every name of the Edition 2 tables, until fact 4 | `TIME` |
| `twincat` | 2 | false (it keeps no `CONCAT`) | false | the names TwinCAT has with no library reference, with entries for `TRUNC` and `EXPT`, and an overload `TO_STRING` | `BOOL_TO_STRING`, `ST_LibVersion` and `TIME` |
| `oip` | 3 | true | true | the names the Open Industry Project (OIP) documents | none |

For example, the `twincat` base set's `base-set.toml` might start:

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
sources = ["BOOL_TO_STRING.st", "ST_LibVersion.st"]
```

The `keep` list is written out in the file, not derived from any library
definition: selecting the `twincat` profile never reads `Tc2_Standard`. A test
holds the two in step instead (REQ-BSD-analyzer-018). The IEC files' lists are
long, mostly the type conversions, and a test holds them to the tables
(REQ-BSD-analyzer-019).

A base set's ST sources follow the rules of a compatibility library's
([ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md)
rules 2 and 3): a body that can be written in ST is ST, and a native
capability is reached through a `__` intrinsic. Their declarations are
ordinary source, like a library's (REQ-CL-analyzer-007), and none may declare
a name of the tables, kept or not: a base set adds vendor names, and never
redeclares a standard one.

- **REQ-BSD-analyzer-004** With `iec61131-3-ed2` selected, `LEN(IN := s)`
  binds, `LEN(STR := s)` is P4023, and `CONCAT(a, b, c)` binds.
- **REQ-BSD-analyzer-005** With `iec61131-3-ed2` selected, `ATAN2` and
  `CTU_INT` are undeclared, and a program may declare them. With
  `iec61131-3-ed3` selected, both are declared.
- **REQ-BSD-base-sets-001** Every bundled base set parses, records a
  non-empty list of references, and lists each kept name once.
- **REQ-BSD-base-sets-002** A `base-set.toml` with an unknown key, an empty
  `references` or a name kept twice does not parse, and the error names the
  base set.
- **REQ-BSD-analyzer-006** Every bundled base set keeps only names its
  edition's tables declare. Selecting a base set reads no library definition.
- **REQ-BSD-analyzer-019** `iec61131-3-ed2` keeps every name of the Edition 2
  tables, and `iec61131-3-ed3` every name of the Edition 3 tables.
- **REQ-BSD-analyzer-020** No declaration in a bundled base set's ST sources
  has the name of a function or function block of its edition's tables.

A base set's function entry is checked against its operation as a library
definition's entry is (REQ-BSD-analyzer-008), and replaces the tables'
declaration of the name in every compilation that selects the base set. The
name stays in `keep`, so the keep list remains the complete list of what the
base set has. An entry that does not fit its operation, or names a function
the base set does not keep, fails the compilation with an internal error.

- **REQ-BSD-base-sets-003** A `base-set.toml` may hold `[[function]]` tables;
  a `function` key that is not a list of tables does not parse.
- **REQ-BSD-analyzer-021** Every bundled base set's function entries fit their
  operations and name functions the base set keeps. A base set entry for a
  name the base set does not keep fails the compilation.

### Overloads

> **Not yet built.** This section specifies
> [ADR-0094](../adrs/0094-a-base-set-declares-an-overloaded-name-as-a-list-of-its-own-functions.md);
> the compiler does not implement it yet.

A target can have a name whose argument's type selects what it does, as
TwinCAT's `TO_STRING` does
([twincat-to-string.md](library-interfaces/twincat-to-string.md)). A base set
declares such a name with an overload entry, which lists, written out, the
functions the name stands for:

```toml
[[overload]]
name = "TO_STRING"
implementations = ["BOOL_TO_STRING", "SINT_TO_STRING", "INT_TO_STRING"]  # and the others
```

Each implementation is a function the base set has: a name it keeps, with or
without a function entry, or a function its ST sources declare. An overload
never names a library's function, and the overload's own name is not a
function the base set has. All implementations take the same number of
inputs, and no two take the same input types. Two spellings of one type, such
as `DT_TO_STRING` and `DATE_AND_TIME_TO_STRING`, take the same input, so an
overload lists one of them. A base set that breaks one of these rules fails
the compilation with an internal error.

The compiler option `--allow-base-set-overloads` makes the overloads
available. With it on, each overload's name is declared; with it off, the name
is undeclared. The option does nothing else. The `twincat` dialect turns it
on, and no other dialect does. So `--profile twincat --dialect iec61131-3-ed2`
selects the `twincat` base set without its overloads.

The analyzer selects an implementation once it knows the arguments' types. A
call of an overload is a call of the implementation whose input types are
exactly the arguments' types:

- A subrange argument selects by its base type. An argument whose type is
  declared as another elementary type, as `TYPE Count : UINT; END_TYPE`
  declares `Count`, selects by that type.
- An argument never converts to find a match: a `UINT` does not select a
  `UDINT` implementation.
- An untyped integer literal is a `DINT`, or a `LINT` where its value does not
  fit a `DINT`. An untyped real literal is an `LREAL`. The spec records that
  TwinCAT's choice is not established.
- A call takes its inputs by position. The spec does not establish whether
  TwinCAT accepts a named input.
- A call with no match is a problem of its own, which names the overload and
  the argument's type.

The analyzer then replaces the overload's name with the implementation's.
From there the call is an ordinary call of the implementation: lowering, the
lowered program, codegen and the VM see nothing new, and no backend has work
to do. `plc2plc` writes the call as the program wrote it.

Only a base set declares overloads. A program cannot declare its own, and a
program's own function with an overload's name is a duplicate (P4016), as a
program's `TIME` is.

The claims below are what the implementation tests. Each takes its
`REQ-BSD-*` marker in the change that builds and tests it, because a marker
with no test fails the build.

- A `base-set.toml` may hold `[[overload]]` tables, each with a `name` and a
  non-empty `implementations` list. An `overload` key that is not a list of
  tables, an overload with any other key, or one with no implementations does
  not parse, and the error names the base set.
- Every bundled base set's overloads name only functions the base set has,
  whose input counts agree and whose input types differ, and no overload has
  the name of a function the base set has.
- A base set whose overload names a function it does not have, mixes input
  counts, lists two implementations of one input type, or has the name of a
  function the base set has, fails the compilation.
- With `--allow-base-set-overloads` off, a call of an overload's name is
  P4017. With it on, the call binds.
- A call of an overload selects the implementation whose input type is the
  argument's type: a subrange selects by its base
  type, a declared elementary type by that type, an untyped integer literal
  as a `DINT` (a `LINT` beyond `DINT`'s range) and an untyped real literal as
  an `LREAL`. A `UINT` argument does not select a `UDINT` implementation.
- A call of an overload whose argument's type no implementation takes is the
  overload's problem code, naming the overload and the type.
- With `--allow-base-set-overloads` on, a program's own function with an
  overload's name is P4016.
- The `twincat` dialect turns on `allow_base_set_overloads`, and no other
  dialect does.

### The `twincat` base set

The `twincat` base set is what a TwinCAT project has with no library
reference. It keeps the functions with IEC names that TwinCAT provides as
operators, such as `ABS`, `MUX` and the conversions. It does not keep `LEN`,
`CONCAT`, `TON` or any other name TwinCAT has only through a library.

Its ST sources hold TwinCAT's operators whose names are not IEC names, and
the data types TwinCAT's PLC introduction documents outside any library:
today, `BOOL_TO_STRING`, `ST_LibVersion` and `TIME`. The first two are what the
`Tc2_BuiltIns` compatibility library held, and the `twincat` base set
replaces that library:

- `Tc2_BuiltIns` is removed from the bundled libraries, and with it the
  implicit activation of a library when a `.plcproj` is discovered
  (REQ-CL-sources-008). `Tc2_BuiltIns` was IronPLC's name for TwinCAT's
  implicit surface, never a TwinCAT library, so no project references it; a
  `--library Tc2_BuiltIns` is P6011, as for any library IronPLC does not
  bundle.
- Under the `twincat` profile, `BOOL_TO_STRING` and `ST_LibVersion` exist
  whether or not a project file is discovered, as they do in TwinCAT.
- Under another profile, they do not exist, even when a `.plcproj` is
  discovered.

Its content comes from clean-room interface specs authored under Tier B from
Beckhoff's public documentation
([authoring policy](../steering/compatibility-library-authoring.md)):
[tc2-builtins.md](library-interfaces/tc2-builtins.md), which already
specifies `BOOL_TO_STRING` and `ST_LibVersion`, and
[twincat-operators.md](library-interfaces/twincat-operators.md), TwinCAT's
IEC-named operators, for the `keep` list. Its `references` are the pages those
specs cite. The `keep` list leaves out the names of the Edition 2 tables that
TwinCAT does not document as operators: the counters of other widths, the
time functions with `CONCAT_DATE_TOD`, and the BCD conversions. TwinCAT also
documents conversions the tables do not have, such as
`TIME_OF_DAY_TO_STRING`; a base set keeps only names of its tables
(REQ-BSD-analyzer-006), so those are not declared. If a spec shows that TwinCAT declares an IEC-named operator
differently from IEC 61131-3, such as with other input names, a base set
cannot express it, and that operator needs a design of its own (*Open
questions*, fact 3). TwinCAT declares `TRUNC` and `EXPT` differently, and
the `twincat` base set declares both with function entries
([ADR-0078](../adrs/0078-a-base-set-declares-a-kept-name-its-target-declares-differently-with-an-entry.md)):

```toml
[[function]]
name = "TRUNC"
operation = "TRUNC"
returns = "DINT"
inputs = [{ name = "IN", type = "REAL" }]

[[function]]
name = "EXPT"
operation = "EXPT"
returns = "LREAL"
inputs = [{ name = "IN1", type = "LREAL" }, { name = "IN2", type = "LREAL" }]
```

An argument of `EXPT` converts to `LREAL` as it would for any `LREAL` input:
every integer type and `REAL` convert implicitly. TwinCAT also takes bit
string arguments, which do not convert to `LREAL` implicitly, so under the
`twincat` profile they are errors.

TwinCAT's `TO_STRING` takes an operand of an elementary type and gives what
the typed conversion of the operand's type gives
([twincat-to-string.md](library-interfaces/twincat-to-string.md)). The
`twincat` base set declares it with an overload (*Overloads*, above; not yet
built) of 20 implementations: `BOOL_TO_STRING` from its ST source, and the
kept `<T>_TO_STRING` for `SINT`, `INT`, `DINT`, `LINT`, `USINT`, `UINT`,
`UDINT`, `ULINT`, `REAL`, `LREAL`, `BYTE`, `WORD`, `DWORD`, `LWORD`, `TIME`,
`LTIME`, `DATE`, `TOD` and `DT`. `TO_STRING` of an enumeration, which TwinCAT
also takes, has no implementation.

- **REQ-BSD-analyzer-007** With `twincat` selected and `Tc2_Standard` not
  activated, `LEN(STR := s)` is P4017, and a variable of type `TON` is
  reported as an undeclared type.
- **REQ-BSD-analyzer-018** No name the `twincat` base set keeps is declared by
  the `Tc2_Standard` definition, so activating `Tc2_Standard` under the
  `twincat` profile is never a duplicate.
- **REQ-BSD-analyzer-022** With `twincat` selected, `TRUNC` of a `REAL` is a
  `DINT`, `EXPT` of two `INT`s is an `LREAL`, and `EXPT` of a `WORD` is an
  error.
- **REQ-BSD-codegen-004** With `twincat` selected, `TRUNC(REAL#2.7)` is `2`
  and `EXPT(2, 10)` is `1024.0`.
- Not yet built; this claim takes its marker with *Overloads*. With the
  `twincat` profile, `TO_STRING` of a `UINT`, of a `UINT` subrange, of `TRUE`
  and of `T#12ms` gives the text of `UINT_TO_STRING`, `BOOL_TO_STRING` and
  `TIME_TO_STRING` of the same value: `TO_STRING(UINT#42)` is `'42'`,
  `TO_STRING(TRUE)` is `'TRUE'` and `TO_STRING(T#12ms)` is `'T#12ms'`.
  `TO_STRING(342)` is `'342'`.
- **REQ-BSD-project-001** With `twincat` selected, `BOOL_TO_STRING` and
  `ST_LibVersion` are declared, with or without a discovered project file.
- **REQ-BSD-sources-005** Discovering a `.plcproj` activates no library its
  references do not name. With `iec61131-3-ed2` selected, `BOOL_TO_STRING` is
  undeclared in a discovered TwinCAT project.

### The vendor function `TIME`

CODESYS, TwinCAT and RuSTy each have a function `TIME()` with no input, which
IEC 61131-3 does not. The base set of each declares it in an ST source, from
the clean-room spec [time-function.md](library-interfaces/time-function.md).
`codesys` and `twincat` return the uptime, which is what CODESYS documents and
which serves TwinCAT's documented use, the difference of two results. `rusty`
returns the time since midnight, as RuSTy documents.
[ADR-0081](../adrs/0081-the-host-gives-the-time-of-day-a-program-starts-at.md)
records where the time of day comes from.

A source reads the value from a global the compiler provides, which the base
set asks for with `system_globals`. The base set asks because `--base-set`
selects it under any dialect, and its sources must compile there. For the same
reason a base set's sources parse with `TIME` allowed as a function name; the
program's own files still parse under the program's options.

- **REQ-BSD-analyzer-025** With `codesys`, `twincat` or `rusty` selected,
  `TIME()` is declared, and a program's own `FUNCTION TIME` is P4016. With an
  IEC base set selected it is undeclared, and a program may declare it.
- **REQ-BSD-analyzer-026** A compilation has the globals its base set's
  `system_globals` names under every dialect, and the globals its flags allow.
- **REQ-BSD-base-sets-005** `system_globals` takes `uptime` and `time-of-day`,
  and a file with any other name in it does not parse.
- **REQ-BSD-codegen-006** With `codesys` or `twincat` selected, `TIME()` is
  the uptime of the scan.
- **REQ-BSD-codegen-007** With `rusty` selected, `TIME()` is the time since
  midnight at the scan, and starts again at zero at midnight.
- **REQ-BSD-codegen-008** Every call of `TIME()` in one scan returns the same
  value.

A loop that waits for `TIME()` to change therefore never ends. An input of a
scan does not change during the scan, and the time is such an input.

`TIME` is 32 bits of milliseconds, and the `codesys`, `twincat` and `rusty`
profiles count it unsigned, as the three products do
([ADR-0088](../adrs/0088-time-sign-is-a-behavior-policy.md)). The uptime
reaches the largest value after about 49.7 days and continues from zero, and
the difference of two results is the time between them while that is under
about 49.7 days. Under `rusty`, the difference across midnight wraps to
2^32 ms less the day it fell short by.

### The `rusty` base set

The `rusty` base set is what RuSTy provides: its built-in functions, and the
names of its standard library, `iec61131std`. A RuSTy build links that library
to use them, but it is not a vendor library in the sense of `Tc2_Standard`. It
is RuSTy's own implementation of the IEC 61131-3 functions, a release installs
it, and parts of the language call it.

Its content comes from the clean-room spec
[rusty-operators.md](library-interfaces/rusty-operators.md), written from
RuSTy's published manual. It keeps the names of the Edition 3 tables that the
manual documents or describes, `ATAN2` and the `_INT` counters among them. It
leaves out:

- `CONCAT_DATE_TOD` and the BCD conversions;
- the conversions from a date or time type to a number, a bit string or a
  `STRING`, and from a number or a bit string to a date or time type other
  than `TIME` and `LTIME`;
- `SINT_TO_STRING` and `WORD_TO_STRING`.

The manual says that `INT_TO_STRING` does not exist either, but RuSTy has it
(the maintainer, 2026-12-25), so the base set keeps it.

RuSTy's `TRUNC` takes a `REAL` or an `LREAL` and returns `DINT`. An entry names
one type for each input, so the entry's input is `LREAL`, to which a `REAL`
converts without loss. The spec records operands of the built-in functions
that differ from IEC 61131-3's, such as a `REAL` operand of `MOD`; the base
set keeps those functions with IEC 61131-3's declarations.

- **REQ-BSD-analyzer-023** The `rusty` base set keeps every name of the
  Edition 3 tables but those listed above, and a call of one of those is
  P4017.
- **REQ-BSD-analyzer-024** With `rusty` selected, `TRUNC` of a `REAL` or an
  `LREAL` is a `DINT`.
- **REQ-BSD-codegen-005** With `rusty` selected, `TRUNC(REAL#2.7)` is `2` and
  `TRUNC(LREAL#-2.7)` is `-2`.

### The `oip` base set

The `oip` base set is what the Open Industry Project (OIP), a plant simulator
with its own Structured Text engine, has. OIP has no libraries, so all of it
is there with no reference. Its content comes from the clean-room spec
[oip-operators.md](library-interfaces/oip-operators.md), written from OIP's
documentation at the commit the root `justfile` pins as `oip_commit`. It keeps
the names of the Edition 3 tables that OIP documents, and leaves out:

- the conversions between a calendar type (`DATE`, `TOD`, `DT` and their
  64-bit forms) and a number or a bit string, which OIP refuses;
- the function forms of `AND`, `OR`, `XOR`, `NOT` and `MOD`, which OIP has
  only as operators;
- `ATAN2`, `CTU_INT`, `CTD_INT` and `CTUD_INT`, which OIP does not list.

In OIP a program's own function block replaces a standard one of the same
name. IronPLC reports a duplicate, as it does under every base set
(*Shadowing*, below).

- **REQ-BSD-analyzer-027** The `oip` base set keeps every name of the
  Edition 3 tables but those listed above, and a call of one of those is
  P4017.

## Library definitions

A library definition specifies every member of its library, except a member
the maintainer has left out for now (see *The `Tc2_Standard` library
definition*): for each, its name, its inputs, its outputs or return type, and the operation it runs. No
entry depends on a compiler option.

### Bundled and checked

Definitions live in `compiler/analyzer/resources/definitions/`, one file per
library, and are embedded in the compiler when it is built. The compiler reads
no definition from outside itself, and the user cannot supply one: each
definition is a real target's ([ADR-0036](../adrs/0036-no-ironplc-dialect.md)).

Each entry names the operation it runs. When the analyzer loads a definition,
it checks every entry against that operation, so an entry can never disagree
with what the compiler emits for it (ADR-0042, "Rejected: manifest-bound
unnamed builtins"). A definition that fails the check does not load: the
compilation reports an internal error (P9998) naming the entry, and the test
below fails first.

- **REQ-BSD-analyzer-008** Loading a definition checks each entry against its
  operation: a function's inputs are exactly the operation's operands, each
  once; each input's type can be converted to a type the operation accepts at
  that operand; and the operation's result can be converted to the entry's
  return type. A function block's inputs, outputs and internal fields are the
  operation's fields, each once, of the same types. An entry that does not fit
  its operation, or that names an unknown operation or type, fails the load,
  and the error names the entry.
- **REQ-BSD-analyzer-009** Every bundled definition loads, and each records a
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

An operand number counts from 1. An input that gives none is the operand at
its own position, and where any input gives one, the inputs are the
operation's operands, each once. A call's normal form lists the inputs in
the operation's order, which is the order its arguments are evaluated in.

- **REQ-BSD-analyzer-010** A call of an entry whose inputs give operand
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

- **REQ-BSD-codegen-001** A call of an entry converts each argument to the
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

- **REQ-BSD-analyzer-011** An entry with no operation is declared, and is not
  checked against an operation. A call of such a function is P9004, and a
  variable of such a function block's type is P9001.

P9004 is new: `StandardFunctionNotImplemented`, "Standard function is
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
| `inputs` | entry | `{ name, type }` for each input, in the vendor's order, with `operand`, counting from 1, where the input is not the operation's operand at the same position. A function block's fields give none. |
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

The `Tc2_Standard` definition specifies Beckhoff's `Tc2_Standard`, with
`Tc2_Standard`'s declarations, whether or not their names are IEC names. Its
members are (the maintainer, 2026-12-20):

- the function blocks `RS`, `SR`, `CTU`, `CTD`, `CTUD`, `TOF`, `TON`, `TP`,
  `F_TRIG` and `R_TRIG`, and `LTOF`, `LTON` and `LTP`;
- the functions `CONCAT`, `DELETE`, `FIND`, `INSERT`, `LEFT`, `LEN`, `MID`,
  `REPLACE` and `RIGHT`, and their `WSTRING` forms `WCONCAT`, `WDELETE`,
  `WFIND`, `WINSERT`, `WLEFT`, `WLEN`, `WMID`, `WREPLACE` and `WRIGHT`, which
  run the same operations;
- the constant `stLibVersion_Tc2_Standard`.

Two kinds of member are left out for now, so they are undeclared even with
`Tc2_Standard` activated:

- `stLibVersion_Tc2_Standard`, a global constant, which a definition cannot
  declare;
- `LTOF`, `LTON` and `LTP`, which count `LTIME`, and for which IronPLC has no
  operation.

A member whose declaration matches no operation is declared with no operation
(*Entries IronPLC cannot run yet*), even where IronPLC compiles a use of the
IEC name today. The counters count in `WORD`, which IronPLC's counters do
(ADR-0074 decision 20), so each runs its counter. Its content comes from `library-interfaces/tc2-standard.md`, a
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

The requirements below hold with the `twincat` base set selected and
`Tc2_Standard` activated.

- **REQ-BSD-analyzer-012** Each entry that `tc2-standard.md` lists has the
  declaration it lists: for a function, its inputs and return type; for a
  function block, its inputs and outputs.
- **REQ-BSD-analyzer-013** `LEN(STR := s)` binds with no problem.
- **REQ-BSD-analyzer-014** `LEN(IN := s)` is P4023.
- **REQ-BSD-analyzer-015** `CONCAT` takes exactly `STR1` and `STR2`:
  `CONCAT(STR1 := a, STR2 := b)` binds, and `CONCAT(a, b, c)` is P4018.
- **REQ-BSD-codegen-002** `LEN(STR := 'Hello')` is 5, and
  `CONCAT(STR1 := 'Iron', STR2 := 'PLC')` is `'IronPLC'`.
- **REQ-BSD-codegen-003** `LEN(STR := s)`, where `s` is a `STRING(300)`
  holding 300 characters, is 255, and `CONCAT` of two 200-character strings
  is the first 255 characters of their concatenation.

REQ-BSD-analyzer-014 rests on the assumption that TwinCAT rejects the IEC
names when `Tc2_Standard` is referenced, which the maintainer adopted on
2026-12-21 until a test in TwinCAT settles it (*Open questions*, fact 1).

## Activating a library definition

A library definition is activated as a compatibility library is: by a
reference in a discovered project file, or by `--library`
(REQ-CL-sources-005). IronPLC bundles `Tc2_Standard`, so a reference to it is
not P6011.

- **REQ-BSD-sources-002** A reference to `Tc2_Standard`, from a project file
  or from `--library`, activates the `Tc2_Standard` definition and yields no
  diagnostic.

Reference matching is case-sensitive, as for a library
(REQ-CL-sources-003): `tc2_standard` is not `Tc2_Standard`.

Nothing else activates a library definition. The profile does not, and
neither does checking files with no project: a TwinCAT `.st` file checked on
its own has no references, so its `LEN` is undeclared until `--library
Tc2_Standard` activates the definition. TwinCAT's rules for which libraries a
project has are not reproduced by a default.

- **REQ-BSD-sources-003** With the `twincat` profile and no project file
  discovered, no library definition is activated unless `--library` names
  it.

In TwinCAT, whether a project sees the items of a library that one of its
libraries references depends on how that reference is configured. IronPLC
activates a library definition only by the project's own reference or by
`--library`, as it activates any compatibility library; a library's own
references activate nothing (*Non-goals*).

## Libraries are additive

A library adds names. A library, ST or definition, never replaces a name of
the selected base set: one that declares such a name is a duplicate,
as a user's declaration is (REQ-CL-analyzer-007).

- **REQ-BSD-analyzer-016** An activated library that declares a function of
  the selected base set is P4016, and one that declares a function
  block of it is P4015, whether the library is ST or a definition.

Under the `twincat` base set, `Tc2_Standard` collides with nothing.
Under an IEC base set, each of its standard names is a duplicate.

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

- **REQ-BSD-analyzer-017** With `Tc2_Standard` activated, `Tc2_Standard.TON`
  names its `TON`, and `Tc2_Standard.LEN(STR := s)` calls its `LEN`.

A `Tc2_Standard` prefix before a name the definition does not list stays
reported (`Tc2_Standard.T_AmsNetId`: `Tc2_System` declares that type), and so
does a prefix before a name of the base set (REQ-CL-analyzer-008,
REQ-CL-analyzer-011).

## The other surfaces

The MCP server and the playground take the base set as they take the
profile, and activate a library definition by name as they activate any
library. Base sets, their ST sources included, and definitions are embedded
in the compiler, so the playground serves no file for one.

- **REQ-BSD-mcp-001** The MCP tools accept `base_set` in their options
  object, with the names of REQ-BSD-base-sets-004. `list_options` lists the
  base sets and marks the default.
- **REQ-BSD-playground-001** The playground compiles with the base set
  its caller names, or the one its profile selects, and activates
  `Tc2_Standard` when its caller names it.

The language server reads `ironplc.baseSet` as it reads
`ironplc.profile`, and the VS Code extension declares the setting with the
base sets' names.

## Documentation

Each page under `docs/reference/standard-library/` keeps the one declaration
it shows today, IEC 61131-3's, and its playground example. A page does not
show each profile's or library's declaration of its name. Instead, every page
links to one reference page that says how a profile changes the standard
functions and function blocks. This keeps the pages small; the cost is that a
reader of the `LEN` page sees `Tc2_Standard`'s `STR` only by following the
link.

- **The base sets.** One reference page: each base set, which profile selects
  it, that `--base-set` overrides it, which names each leaves out, and the
  vendor functions and types its ST sources add. For `twincat`, the names that
  need `Tc2_Standard`, and `BOOL_TO_STRING` and `ST_LibVersion`, whose page
  `docs/reference/compatibility-libraries/tc2-builtins.rst` moves under it.
  The pages that mention `Tc2_BuiltIns` (the compatibility libraries index,
  `ironplcc.rst` and the TwinCAT how-to on Beckhoff libraries) say the
  `twincat` base set instead.
- **Each library definition.** One reference page per definition, written by
  hand: each entry's declaration, and where it differs from IEC 61131-3's (the
  input names, `STRING(255)`, `CONCAT`'s two inputs). The compatibility
  libraries reference page says that a library may be a definition, and that
  `Tc2_Standard` is one.
- **The link.** Each standard function's and function block's page carries the
  same short note, shared through `docs/includes/`, linking to the base sets
  page.
- **Problem codes.** `P9004.rst`, and on `P4017.rst`, that under the `twincat`
  profile a `Tc2_Standard` member needs the reference. A page for the
  overload problem code (*Overloads*), and on `P4017.rst`, that an overload's
  name needs `--allow-base-set-overloads`.
- **Overloads.** The base sets page lists each base set's overloads and their
  implementations, and the choices the spec leaves unestablished (literal
  types, positional inputs). The flag's page comes from `options.rs`, as every
  flag's does.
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
- Once overloads are built, the same check reports no P4017 for
  `TO_STRING(TcUnitTestResults.TestSuiteResults[PrintingTestSuiteResultNumber].NumberOfTests)`
  in `FB_AdsTestResultLogger`: the operand is a `UINT` subrange, so the call
  selects `UINT_TO_STRING`.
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
  base set's file only lists which of their names it keeps.
- **User-supplied files.** A user selects among the bundled standard
  libraries and definitions. A definition of their own could declare names no
  target has (ADR-0036).
- **A base set per file.** The function and function block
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
- **CODESYS.** The `codesys` base set's real content, and a definition of
  CODESYS's `Standard` library, follow the pattern of `twincat` and
  `Tc2_Standard` once fact 4 is established. Until then the `codesys` base
  set holds what the `codesys` dialect preset gives today.
- **Data types and constants.** A definition declares functions and function
  blocks. `Tc2_Standard` declares no data types; the format grows to declare
  its constant `stLibVersion_Tc2_Standard` when that member is added.
- **The `LTIME` timers.** `LTOF`, `LTON` and `LTP` wait for an `LTIME` timer
  operation.

## Open questions

These are facts about TwinCAT and CODESYS. They carry the numbers of
ADR-0074's *Facts*, which says where to find each.

- **Fact 1.** Does TwinCAT accept the IEC names, as in `LEN(IN := s)`, when
  `Tc2_Standard` is referenced? If it does, REQ-BSD-analyzer-014 is wrong, and
  an input needs two names, which is the overloads under *Non-goals*. Until
  it is settled, IronPLC assumes TwinCAT rejects them (the maintainer,
  2026-12-21).
- **Fact 2.** `Tc2_Standard`'s declarations: each member's input names and
  their order, its types and its return type, or its outputs. Its members are
  known, and its strings are `STRING(255)`.
- **Fact 3.** Which IEC names TwinCAT has with no library reference, and
  whether it declares any of them differently from IEC 61131-3. This sets the
  `twincat` base set's list, and whether its `CONCAT` and comparisons
  are extensible.
- **Fact 4.** What CODESYS has with no library reference, and what its
  `Standard` library declares.
