# Design: Compatibility Libraries

## Overview

This document describes a mechanism for supporting vendor-defined constants,
functions, and function blocks — such as TwinCAT's `PI`, `Tc2_Math` functions,
and the OSCAT library — **without** baking any of them into the compiler as
keywords or per-symbol feature flags.

The core idea: IronPLC ships a collection of **compatibility libraries**. Each
is a named, dormant bundle of declarations (constants, function signatures,
function block types) using the *exact* names the originating vendor uses. A
library is activated out of band — either because a project file references it,
or because the user activated it explicitly on the command line. Activation
injects the library's declarations into the compilation unit, where they resolve
by the same machinery user source does.

> **Requirement markers.** This document carries `REQ-CL-*` requirement markers
> (area `CL` = compatibility libraries) for each testable claim, per the
> [design requirement](../steering/development-standards.md). They become
> build-enforced: the owning crates — `sources`, `analyzer`, `plc2plc` and
> `playground` — list this document in their `build.rs` and carry the matching
> `#[spec_test]` conformance tests.

## The Portability Promise

The value proposition — and the invariant that constrains this entire design —
is bidirectional, zero-diff, same-behavior portability:

1. A source file written for TwinCAT (or CODESYS, or OSCAT) compiles **and runs
   identically** in IronPLC with **no edits**.
2. A file that compiles in IronPLC targeting a given vendor goes **back** to that
   vendor with **no edits**.
3. **The source text is sacred.** IronPLC may not require, inject, or rename
   anything inside a POU to make compatibility work.

Two consequences follow directly, and both rule out mechanisms that were
considered earlier:

- **No name prefixing.** TwinCAT code says `FLOOR`, not `Tc2_Math.FLOOR`. If
  IronPLC injected a namespace qualifier, the in-memory representation would
  diverge from the source, and `plc2plc` would render the qualifier back out —
  breaking round-trip byte-fidelity. Therefore compatibility symbols are always
  injected **flat**, under their exact vendor names.
- **No required in-source directive.** In TwinCAT the set of referenced
  libraries lives in the *project* (`.plcproj` / `.tsproj`), never in the POU
  body. IronPLC must not require a source-level directive (e.g. a `{library}`
  pragma) that vendor files do not carry. Therefore library activation is
  **entirely out of band** — it never touches POU text.

### Scope of the promise

The promise applies to the **paved path**: activating a library (or a dialect
that references one) and staying within it. It is explicitly **not** a promise
that:

- Arbitrary combinations of `--allow-*` flags cohere. Per
  [ADR-0038](../adrs/0038-no-restrictions-on-flag-combinations.md), flag
  combinations are unrestricted; a user can enable flags that no real vendor
  environment combines and get code that compiles here but nowhere else.
- Mixing libraries — **especially across vendors** — works. A single real
  project targets one environment; combining, say, a TwinCAT library and a
  Siemens library is not a supported configuration and carries no guarantee.

Both are the unpaved path. The guarantee is: *stay on the paved path and it just
works by default.*

### Safety first

Where compatibility cannot be delivered faithfully, the compiler must **refuse
to compile** rather than silently produce code whose behavior it cannot
reproduce. This is a safety requirement, not a convenience one. Concretely:

- An unsupported library configuration is diagnosed and rejected, not compiled
  into something with undefined behavior; the failure mode is fixed — "does not
  compile," never "compiles and misbehaves."

The first increment ships only constants (`Tc2_System`'s `PI`), so there are no
callable library POUs that could be unimplemented. The concrete enforcement — a
call to a declare-only POU is a compile error — arrives with *bindings* (see
*Future Goals*).

## Goals

- Support vendor constants (`PI`, `e`), functions (`Tc2_Math` numerics, OSCAT
  functions), and function blocks under their exact vendor names.
- Scale to arbitrarily many libraries with **zero** new per-symbol flags.
- Restrict availability by activation: a non-standard name like `PI` is only in
  scope when a library that provides it has been explicitly activated. Activation
  is independent of dialect (see *Dialect and vendor are different concepts*).
- Auto-activate from a real vendor project file, so a genuine TwinCAT project
  drops in unchanged, *including its own statement of which libraries it uses*.
- Preserve bidirectional round-trip fidelity (`plc2plc` renders user source
  unchanged; injected library declarations are never emitted as user source).
- **Support the playground.** Libraries are additional plain-text files that can
  be served and loaded, so the browser playground can activate a library and
  compile against it, not just the CLI.

## Non-Goals

- A general package manager, remote fetch, or dependency resolution across the
  network. Libraries are bundled with the compiler (or added locally).
- **Moving compiler-only intrinsics into libraries.** Names with a `__` prefix
  (e.g. `__SYSTEM_UP_TIME`, `__ISVALIDREF`) mark things that *only the compiler
  can provide*. That is precisely the functional line between what already
  exists (compiler-provided) and what this design adds (libraries). Compiler-only
  intrinsics stay compiler-provided.
- **Making library code work regardless of compiler flags.** The user must set
  the right flags / target for the library they are using; the compiler does not
  try to make a library work under an arbitrary flag set. (In-source pragmas to
  express this may come in the future, but are not a goal now.)
- **Shipping Tier C (vendored third-party) libraries through this mechanism.** It
  bundles only own-authored Tier A/B content; redistributing vendored third-party
  source (e.g. OSCAT) is a *separate distribution mechanism* with its own
  licensing, out of scope here (see *Licensing, provenance, and clean-room
  authoring*).
- Collision resolution between simultaneously-active libraries — deferred (see
  *Future Goals*).
- Bindings, non-ST implementations (VM intrinsics), and the declare-only state —
  deferred with the bindings mechanism (see *Future Goals*). The first increment
  ships only fully-defined ST.

## Current State

Three existing facts make this cheap to build:

1. **Multi-library merge already works.** `analyze(sources: &[&Library])`
   concatenates every parsed `Library` into one via `library.extend()` in
   `analyzer/src/stages.rs::resolve_types()`. Injecting "a library of
   declarations the user did not write" is not new machinery — it is one more
   `&Library` in the slice.
2. **The stdlib is already seeded, and already conditional.**
   `resolve_types()` builds the type/function/symbol environments from Rust
   builder tables (`get_all_stdlib_functions`, `get_all_stdlib_function_blocks`),
   and already seeds conditionally — e.g. `SIZEOF` only when `allow_sizeof`.
   "Conditionally add named things to the environment" is an established pattern.
   (Note: `__`-prefixed compiler intrinsics like `__SYSTEM_UP_TIME` are seeded
   the same way but are *not* candidates for libraries — see *Non-Goals*.)
3. **Project discovery already reads vendor project files.**
   `sources/src/discovery/` detects TwinCAT `.plcproj` and reads
   `<Compile Include>` file references. Reading the project's *library*
   references is an extension of an existing capability, not a new subsystem.

What is missing today: there are no named constants at all (`PI` resolves as an
undeclared variable → `VariableUndefined`), and there is no notion of a named,
provenance-tagged bundle of declarations that can be turned on as a unit.

## Design

### Compatibility libraries

A compatibility library is a bundled, named collection of declarations with
provenance metadata. IronPLC ships many; all are **dormant by default**. A
library provides some mix of:

- **Constants** — e.g. `PI`, `e`, expressed as ordinary
  `VAR_GLOBAL CONSTANT PI : LREAL := 3.14159265358979;`. This folds at compile
  time and satisfies [ADR-0024](../adrs/0024-function-local-reinit-via-bytecode-prologue.md)
  (initializers must constant-fold) with no new keyword and no codegen change.
- **Function signatures** — e.g. TwinCAT `FLOOR` declared with an `LREAL`
  parameter (matching Beckhoff, which differs from the base IEC signature).
- **Function block types** — e.g. vendor-specific FBs.

Testable behavior:

- **REQ-CL-analyzer-001** A compatibility library is dormant by default: its
  declarations are in scope only when the library is activated.
- **REQ-CL-analyzer-003** When a math compatibility library is active, `PI`
  resolves as a constant and folds at compile time, so it is usable in a `VAR`
  initializer (e.g. `d2r : LREAL := PI/180.0;`).
- **REQ-CL-analyzer-004** A declaration in a function, function block or
  method hides an activated library global of the same name within that
  unit, as it hides any global (ADR-0051).
- **REQ-CL-analyzer-007** An activated library's declarations merge as
  ordinary source: a user declaration of the same name in the same scope is
  a duplicate and is diagnosed as one.

Library declarations are not special. Before `REQ-CL-analyzer-007`, a user
function named like a library function caused the library's function to be
dropped before the merge, so the user's won silently. That let a library
body that called the dropped function call the user's version instead, with
whatever signature and behaviour that had. A user who does not want a
library's declaration does not activate the library, or renames their own.

### Activation channels

A dormant library is activated **only** out of band, through one of:

1. **Project file reference.** When IronPLC compiles a discovered vendor project
   (e.g. a `.plcproj`), it reads the project's declared library references and
   activates the matching bundled libraries — pulling them into the composition
   (the merged compilation unit). The statement of "which libraries this project
   uses" is *the vendor's own*, read from the project; the user writes nothing
   new.
2. **Explicit command-line activation.** `--library <name>[@<version>]`
   (repeatable) for source that has no project context.
What a vendor environment has in *every* project, with no library reference
anywhere (TwinCAT's conversion operators are the motivating case), is not a
library: the selected base set declares it (see
[Base Sets and Library Definitions](base-sets-and-library-definitions.md)).
Discovering a project file activates only the libraries it references.

In the playground, the same libraries are served as plain-text files and loaded
as additional sources, so a library can be activated in the browser too.

Neither channel modifies POU source, preserving the portability invariant.

- **REQ-CL-sources-001** The compiler reads the set of referenced libraries from
  a discovered `.plcproj` project file's declared library references and
  activates the matching bundled libraries.
- **REQ-CL-sources-006** An explicit activation request (e.g. the
  `--library <name>` CLI option) activates the named bundled library for source
  that has no project context.
- **REQ-CL-playground-001** The playground activates a library by loading it from
  the plain-text library files served alongside the app.

`REQ-CL-sources-008`, which activated a bundled `Tc2_BuiltIns` library on
discovering a TwinCAT project, is withdrawn: the `twincat` base set declares
what that library held. The number is not reused.

**Never sniff, never guess.** The active library set comes *only* from
out-of-band signals: a project-file reference or explicit CLI/playground
activation. Guessing wrong would silently change behavior, which the
portability promise forbids.

- **REQ-CL-sources-005** The active library set derives only from out-of-band
  activation (a project-file reference or explicit CLI/playground activation);
  the compiler never infers a library from POU source content.

**"Dormant by default" and "just works by default" are not in tension.**
Libraries are off for *bare, context-free source*, but on *automatically when a
project declares them*. The paved path is "compile the actual project," and
activation is **inferred from the project file** — never asked of the user. So
the default outcome of compiling a real TwinCAT project is that its libraries
light up.

### Flat names

Symbols inject **flat**, under their exact vendor names — this is required by the
portability invariant.

- **REQ-CL-analyzer-002** An activated library's symbols resolve under their
  exact vendor names (flat), with no compiler-injected namespace qualifier.

Two rules govern qualifiers:

- IronPLC **accepts** a qualifier the source already wrote (e.g.
  `Tc2_Standard.TON`) and **never adds** one the source did not. Whether such a
  qualified access path is *supported by the parser today* is irrelevant to the
  design: if the access path is valid in a source environment, IronPLC must be
  able to reproduce it. Whether qualification is a *requirement* for some
  libraries (rather than merely optional) is deferred — see *Future Goals*.
- Resolving genuine collisions between two simultaneously-active libraries is
  **deferred** — see *Future Goals*. The initial increment assumes an activated
  library provides names that do not collide with each other. A library that
  declares a standard name is a duplicate (`REQ-CL-analyzer-007`). A vendor
  library whose members are the compiler's standard operations, such as
  `Tc2_Standard`, is a bundled definition rather than ST, and the profile's
  base set does not declare its names (proposed in
  [Base Sets and Library Definitions](base-sets-and-library-definitions.md)).

#### A prefix on a type name

A type name may carry the library it comes from, as TwinCAT and CODESYS let it
(`BROTLib.E_Blink`, `TcUnit.FB_TestSuite`, and before an enumerated value,
`BROTLib.E_Blink.slow`), behind `--allow-qualified-names`. Names stay flat:
the prefix takes no part in finding the type. It is checked instead.

- **REQ-CL-analyzer-008** A library prefix on a type name is accepted only when
  it names, ignoring case, the library whose source files declare the type: an
  activated compatibility library, by its manifest `name`, or a project loaded
  alongside, by its project name (`REQ-CL-sources-009`). Any other prefix is
  reported, including one before a type no library declares.
- **REQ-CL-analyzer-009** A library prefix that names the library the file
  writing it belongs to is reported, even though that library declares the
  type.

Decided by Garret Fick:

- The prefix must name the *declaring* library, not merely an activated one,
  because TwinCAT rejects a prefix that names a library which does not declare
  the type (`Tc2_Standard.T_AmsNetId`: the type is in `Tc2_System`).
- A project loaded alongside counts as a library. No bundled library declares a
  type, so with library names alone no prefixed type name could resolve, while
  real projects write the names of their sibling projects (`BROTLib.`).
- A type IronPLC provides itself, such as `TON`, belongs to no library, so
  `Tc2_Standard.TON` is reported even though TwinCAT accepts it, until a library
  of that name exists.
- A prefix may not name the file's own library or project, because TwinCAT
  rejects a project's own name as a prefix (`Good.FB_Local` inside the project
  `Good`). The prefix is not also required to name a library the project
  references: names stay flat, so a type from a loaded project that is not
  referenced resolves without a prefix too, and only the reference itself
  could tell the two apart.

A declaration names the type it declares without a prefix.

#### A prefix of more than one level

A prefix may have more than one level, each separated by a `.`, as TcUnit
writes `SysFile.SysTypes.RTS_IEC_HANDLE`. A library lists the libraries it
references, each with a namespace, and a further level names one of them:
CODESYS's `SysFile` references "SysTypes2 Interfaces" with the namespace
`SysTypes`, which declares `RTS_IEC_HANDLE`
([ADR-0093](../adrs/0093-a-librarys-own-references-give-the-levels-of-a-library-prefix.md)).
A bundled library lists its references in its manifest (`REQ-LF-sources-009`);
a project loaded alongside references what its `.plcproj` references, with
each reference's `<Namespace>`.

- **REQ-CL-analyzer-016** A type name may carry a library prefix of any number
  of levels, behind `--allow-qualified-names`. The first level names a library
  or project by its name, as a one-level prefix does. Each further level names,
  ignoring case, the namespace of a reference that the library of the level
  before it records, or the referenced library's name when the reference has
  no namespace; that reference's library is the level's library. The library
  of the last level must declare the type (`REQ-CL-analyzer-008`).
- **REQ-CL-analyzer-017** A level that names no library is reported: a first
  level that names no library or project of the build, or a further level that
  names no reference of the library before it (`P2054`).
- **REQ-CL-analyzer-018** A first level that names the library the file
  writing it belongs to is reported, as a one-level prefix is
  (`REQ-CL-analyzer-009`).
- **REQ-CL-sources-015** A project loaded alongside records the references its
  `.plcproj` declares, with each one's namespace, for the levels after it.

Decided by Garret Fick:

- Every level is checked, not only the last: a level must name a library that
  the level before it references.
- A further level matches a reference's namespace, not the referenced
  library's name: SysTypes2 Interfaces is written `SysTypes`.
- A chain through a loaded project is checked by that project's `.plcproj`
  references, as a chain through a bundled library is by its manifest.
- Activating a library does not activate the libraries it references; that is
  decided when a library with references is bundled.
- A prefix of more than one level before a value, a constant or a call, and a
  library prefix before a bare enumerated value, follow in their own change
  (#2764).
- The flag is `--allow-qualified-names`.

#### A prefix on a function call

A function call may carry the library it comes from as well
(`Tc2_Math.LTRUNC(x)`, `AstroBROT.JD2LST(jd := t, lon := l)`), behind the same
flag, `--allow-qualified-names`. The parser reads `Lib.F(args)` as a method
call, as it reads `instance.Method(args)`; the analyzer decides which it is
once it knows the names in scope. TwinCAT looks for the first name of a dotted
name among local variables, then global variables, then the names of function
blocks, types, global variable lists and programs, and among the namespaces of
libraries last, so a name in scope keeps its meaning.

- **REQ-CL-analyzer-010** `Lib.F(args)` in an expression is a call of the
  function `F` when nothing in scope declares the name `Lib` and `F` names a
  function. When a variable, a function block instance, a type, a function
  block or a program is named `Lib`, the call keeps its meaning as a method
  call.
- **REQ-CL-analyzer-011** A library prefix on a function call is accepted only
  when it names, ignoring case, the library whose source files declare the
  function, as for a type name (`REQ-CL-analyzer-008`). Any other prefix is
  reported, including one before a function IronPLC provides itself.
- **REQ-CL-analyzer-012** A library prefix on a function call that names the
  library the file writing it belongs to is reported, as for a type name
  (`REQ-CL-analyzer-009`).
- **REQ-CL-analyzer-013** A call written with a library prefix calls the
  function the unprefixed call calls: it makes the function reachable, and
  closes a recursive cycle, as the unprefixed call does.

The rules for type names apply unchanged: the prefix takes no part in finding
the function, and the problems a prefix on a call reports are its own
(`P2048`, `P2049`, `P4111`), not those of a prefix on a type name. A prefix on
a global variable is covered below (*A prefix on a global variable*).

A function called as a statement may carry the prefix too (`TcUnit.RUN();`),
as every TcUnit test program does. It is written as a method call statement
is, `instance.Method(args);`, so the parser reads it as one, and the analyzer
decides which it is by the rule for an expression.

- **REQ-CL-analyzer-014** `Lib.F(args);` as a statement is a call of the
  function `F` that discards its result (REQ-CB-analyzer-071) under the
  conditions of `REQ-CL-analyzer-010`, and otherwise a method call statement.
  Its prefix is checked, and makes the function reachable, as in an expression
  (`REQ-CL-analyzer-011` to `REQ-CL-analyzer-013`).
- **REQ-CL-analyzer-015** Such a statement is both a function call statement
  and a prefix on a call: without `--allow-function-call-statement` it is
  reported as the one (`P4113`), and without `--allow-qualified-names` as the
  other (`P4111`), both when neither flag is set.

Decided by Garret Fick:

- A program that writes `Lib.F(args);`, where `Lib` is not in scope and `F` is
  a function, reports the prefix and the statement (`P2048`, `P2049`, `P4111`,
  `P4113`) instead of `P4012`, as the expression form does.
- With neither flag set, both `P4111` and `P4113` are reported, so that each
  problem names the flag the program needs.

Decided by Garret Fick:

- Type names and function calls share one flag, `--allow-qualified-names`,
  which replaces `--allow-qualified-type-names`: they are one vendor feature,
  the library namespace operator.
- Each problem a prefix on a call has gets a problem code of its own, rather
  than widening the codes for type names.
- A program that writes `Lib.F(args)`, where `Lib` is not in scope and `F` is a
  function, reports the prefix (`P4111` without the flag) instead of
  `P4012`.

#### A prefix on a global variable

A global variable, a constant among them, may carry the library it comes from
too (`Tc2_System.PI`, `STRING(Tc2_System.MAX_STRING_LENGTH)`), behind the same
flag, `--allow-qualified-names`. The parser reads `Lib.C` as the field `C` of a
variable `Lib`, as it reads `GVL.C` and `instance.field`; the analyzer decides
which it is by the order a call's prefix follows (`REQ-CL-analyzer-010`), so a
name in scope keeps its meaning.

- **REQ-CL-analyzer-019** `Lib.C` is the global variable `C` with a library
  prefix when nothing in scope declares the name `Lib` (no variable, function
  block instance, global variable list, type, function block or program) and
  `C` names a global variable that code may write by its name alone. Wherever
  such a name may be written, it is: in an expression, as the target of an
  assignment, in an initializer, in the length of a string and in a bound.
  Otherwise `Lib.C` keeps its meaning as a field or a list's variable.
- **REQ-CL-analyzer-020** A name written with a library prefix is the variable
  the unprefixed name is: a constant has its value wherever the unprefixed
  constant has it, so a prefixed constant as the length of a string is a
  constant, not an expression, and needs `--allow-constant-type-params` alone.
- **REQ-CL-analyzer-021** A library prefix on a global variable is accepted
  only when it names, ignoring case, the library whose source files declare
  the variable, as for a type name (`REQ-CL-analyzer-008`). Any other prefix is
  reported (`P2055`), including one before a variable no library declares.
- **REQ-CL-analyzer-022** A library prefix on a global variable that names the
  library the file writing it belongs to is reported (`P2056`), as for a type
  name (`REQ-CL-analyzer-009`).
- **REQ-CL-analyzer-023** A library prefix on a global variable without
  `--allow-qualified-names` is reported (`P4146`).

The prefix takes no part in finding the variable, and the problems it reports
are its own, as a prefix on a call has its own. A prefix of more than one level
before a variable (`SysDir.CmpErrors.Errors.ERR_OK`) is not covered (#2764).

Decided by Garret Fick:

- A prefix is accepted before a global variable wherever the variable may be
  written, not only in a type parameter. It is a vendor feature, which TwinCAT
  has and CODESYS likely has, not part of IEC 61131-3, so it shares the flag
  of the other prefixes.
- When `Lib` is both the name of a library and a name in scope, the name in
  scope wins: `Lib.C` keeps the meaning it has without the library.

### What a library is on disk

The on-disk package layout (a directory named for the library, a `library.toml`
manifest, and per-version subdirectories of `.st` declarations) and the manifest
schema are specified in
[Compatibility Library Format](compatibility-library-format.md). Libraries are
installed on disk and read at runtime, not embedded in the compiler. The
behavioral requirements the loader enforces are:

- **REQ-CL-sources-002** A library's manifest declares its identity — `name`,
  `vendor`, `default_version` — and the loader rejects a manifest missing any
  required field.
- **REQ-CL-sources-007** The manifest records the **public references** the
  library was authored from (a non-empty `references` list). This is a factual
  record of inputs, not a legal classification; the reviewer and the clean-room
  spec are recorded by git history (see the
  [authoring policy](../steering/compatibility-library-authoring.md)).

A library is activated explicitly, never by dialect (see *Dialect and vendor are
different concepts*). Defining libraries as data (manifest + ST) rather than Rust
code is what lets a library be added without a compiler change and lets the
playground serve them as plain-text files.

### Licensing, provenance, and clean-room authoring

Distributing these libraries — including AI-generated shims — must not create
copyright or license problems. Because much of the code is AI-generated, we
cannot prove a model "never saw" an original in training, so clean provenance is
demonstrated by a **factual, durable record** rather than an unprovable claim:

- The manifest lists the **public references** the library was authored from
  (REQ-CL-sources-007) — inputs, not a legal judgment.
- The clean-room spec authored from those references is committed and **merged as
  its own non-squashed git entry**, and the reviewer is recorded by git history.

The risk tiers (Tier A facts/math-dictated; Tier B clean-room interface shim) and
the allowed/forbidden inputs are a **human policy** in the
[authoring policy](../steering/compatibility-library-authoring.md), not fields in
the manifest. **Tier C — vendored third-party source** (e.g. OSCAT) is *not*
distributed through this mechanism; it is a separate distribution mechanism (see
*Non-Goals*). The machine-checkable part — the manifest is well-formed and
records its references — is a conformance test; whether the references are honest
and complete is confirmed at review. The test checks the record's *shape*; the
reviewer checks its *truth*.

### Bodies (first increment) and the future bindings mechanism

The first increment ships only fully-defined ST — for `Tc2_System`, `PI` as a
`VAR_GLOBAL CONSTANT`. There is no partial/declare-only state and no non-ST
implementation.

A later increment adds **bindings** (a per-version manifest table; see
[Compatibility Library Format §Future](compatibility-library-format.md)) so a POU
can map to a **VM intrinsic** — for native functions like `Tc2_Math` numerics,
where we *desire* the same numeric behavior as the vendor (feasibility TBD) — or
be **declare-only**. Per *Safety first*, once that exists a *call* to a
declare-only POU is a **compile error** (a dedicated problem code, not a runtime
trap), so a large library's surface can land ahead of its bodies without letting
an unimplemented function reach execution.

### Referenced-but-unshipped libraries

- **REQ-CL-sources-004** If a project references a library IronPLC does not
  bundle, the compiler emits a diagnostic that names the missing library (rather
  than failing silently), so the resulting `undefined symbol` errors are
  explained.

### Reference matching

- **REQ-CL-sources-003** Resolution from a project's library reference to a
  bundled library is by strict, case-sensitive **name** match — better too strict
  than to silently bind the wrong library.

Version policy: a `*` version in the reference (the common `PlaceholderReference`
case) matches the single bundled version. A pinned version that differs from the
bundled one still resolves but emits a warning, since IronPLC ships one version
per library — mismatched behavior, if any, is surfaced rather than silently
accepted or hard-failed.

### References to sibling projects

A TwinCAT project can reference another *project* (a user library) rather than a
bundled library, with the same `<PlaceholderReference Include="Name">` element.
The `.plcproj` names no path to it, so IronPLC cannot locate its source itself,
and guessing a location would break "never sniff, never guess". The user names
the sibling project explicitly, as another path on the command line (e.g.
`ironplcc check app lib`), the same way they name any other source.

- **REQ-CL-sources-009** A library reference whose name equals the name of a
  project loaded alongside it (case-sensitive, from the project's `<Name>`, else
  its file stem) is satisfied by that project's sources: it activates no bundled
  library and yields no missing-library diagnostic. A reference that no loaded
  project satisfies is diagnosed as before (REQ-CL-sources-004).

If a bundled library and a loaded project share a name, the loaded project wins,
because activating both would declare every symbol twice.

### Round-trip fidelity

- **REQ-CL-plc2plc-001** `plc2plc` emits the user's source unchanged; declarations
  injected by an activated library are never rendered as user source.

### Dialect and vendor are different concepts

A **dialect** governs which *syntax and language rules* the compiler accepts
(permissive-parse / reject-by-policy,
[ADR-0040](../adrs/0040-dialect-violations-diagnosed-in-policy-phase.md)). A
**library** governs which *declarations* are in scope. They are independent axes,
selected independently: a dialect **never** activates a library, and a library
never changes the accepted syntax.

- **REQ-CL-analyzer-006** Selecting a dialect does not activate any compatibility
  library; library activation comes only from the channels in *Activation
  channels*.

The reverse-direction portability guarantee is a property of the **dialect**
alone: if code compiles under a vendor's dialect (its language subset), it uses
nothing that vendor's language would reject. Libraries ride alongside but do not
provide that guarantee.

## Worked Examples

### `PI` in a TwinCAT project

`d2r : LREAL := PI/180.0;` in a `.plcproj`-rooted project. The project references
`Tc2_System` (the TwinCAT library whose global constants include `PI`); IronPLC
activates it, injecting `VAR_GLOBAL CONSTANT PI : LREAL := 3.1415926535897932384626433832795;`
into the composition. `PI`
resolves as a constant symbol, folds at compile time, and the initializer
compiles. No flag, no keyword, no source edit. `plc2plc` renders the user's
`d2r` declaration unchanged; the injected `PI` is not user source and is not
emitted.

### `FLOOR` with the TwinCAT signature

TwinCAT's `Tc2_Math.FLOOR` takes an `LREAL` parameter. Serving the TwinCAT
signature under its exact name is the goal. IronPLC declares no `FLOOR` of its
own, so a `FLOOR` in `Tc2_Math` collides with nothing: it is an ordinary
library function. The case that does collide with the standard surface is
`Tc2_Standard`, which declares standard names such as `LEN` with its own input
names; [Base Sets and Library Definitions](base-sets-and-library-definitions.md) proposes
how a compilation gets those declarations.

### OSCAT (Tier C — via a separate mechanism)

OSCAT is a **Tier C** library: its source is license-encumbered, so it is **not**
bundled through this mechanism (see *Licensing, provenance, and clean-room
authoring*). It is retained here only to illustrate the body model — an
OSCAT-style library's functions would carry real ST bodies, with any
not-yet-supported POU marked `declare-only` so unrelated code type-checks while a
*call* to it is a compile error. Delivering OSCAT itself is a separate
distribution mechanism, out of scope here.

## Future Goals

- **Collision resolution / precedence.** When two activated libraries define
  the same flat name, decide resolution (e.g. reference-order precedence with
  source-written qualifiers pinning, and a diagnostic on genuine ambiguity),
  faithfully reproducing the host's behavior. A library and the standard
  surface are not part of this:
  [ADR-0074](../adrs/0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md)
  proposes that a library never replaces a standard name, and that a vendor
  library of standard operations, such as `Tc2_Standard`, is a bundled
  definition whose names the profile's base set does not declare.
- **Cross-library / cross-vendor mixing** as a supported configuration.
- **Bindings** — a per-version manifest table (see
  [Compatibility Library Format §Future](compatibility-library-format.md)) mapping
  a POU to a **VM intrinsic** or **declare-only**, plus the fail-if-unimplemented
  rule (a call to a declare-only POU is a compile error). Omitted from the first
  increment, which ships only fully-defined ST.
- **Accept source-written namespace qualifiers beyond type names and function
  calls.** A prefix on a type name, on a function call and on a global
  variable is accepted (*A prefix on a type name*, *A prefix on a function
  call*, *A prefix on a global variable*). Still deferred: a project's
  `<Namespace>` when it differs from the library's name. A `Tc2_Standard` prefix is proposed in
  [Base Sets and Library Definitions](base-sets-and-library-definitions.md): with
  `Tc2_Standard` activated, `Tc2_Standard.TON` names its `TON` and
  `Tc2_Standard.LEN(STR := s)` calls its `LEN`.
- **In-source pragmas** to express flag/library intent, if ever needed.

## Alternatives Considered

- **Per-symbol feature flag (`--allow-math-constants`).** The earlier PI
  proposal. Rejected: does not scale (a flag per constant/function), carries no
  provenance, and cannot be restricted by target.
- **Name prefixing / forced qualification (`Tc2_Math.FLOOR`).** Rejected: breaks
  the portability invariant — the representation diverges from vendor source and
  `plc2plc` would emit qualifiers the source never had.
- **Required in-source directive (`{library 'Tc2_Math'}`).** Rejected as a
  *required* channel: vendor POU files do not carry it, so requiring it is a
  source edit. May survive only as an optional IronPLC-native convenience that is
  never required for vendor code.
- **Capability groups in Rust (generalize the `SIZEOF` seeding).** Viable for
  constants and native intrinsics, but libraries would be *code* not *data*, and
  it does not scale to source libraries like OSCAT (hundreds of ST bodies would
  have to be hand-ported to Rust). Retained only as the implementation substrate
  for intrinsic-backed native functions.

## Open Questions

Prior open questions are now decided:

- **Manifest format** and installation — specified in
  [Compatibility Library Format](compatibility-library-format.md). The
  **fail-if-unimplemented rule** — *Bodies and the fail-if-unimplemented rule*.
- **Provenance** — the manifest records the public references used; the reviewer
  and clean-room spec are recorded by git history, not manifest fields
  (*Licensing, provenance, and clean-room authoring*).
- **Tier C** (vendored third-party, e.g. OSCAT) is **not** shipped through this
  mechanism — it is a separate distribution mechanism (see *Non-Goals*).
- **Dialects never auto-activate libraries** — dialect and vendor are independent
  axes (REQ-CL-analyzer-006).
- **Qualified access** — names inject **flat**. A prefix the source writes on a
  type name, a function call or a global variable is accepted when it names
  the library that declares it (*A prefix on a type name*, *A prefix on a
  function call*, *A prefix on a global variable*); prefixes elsewhere are
  deferred (see *Future Goals*).
- **Version matching** and the **`.plcproj` shape** — *Reference matching* and the
  *Appendix*.

No open questions remain for the first increment.

## Implementation

The on-disk package format and installation/discovery are specified separately in
[Compatibility Library Format](compatibility-library-format.md) (`REQ-LF-*`).
`.plcproj` library-list reading and the bundled libraries have shipped, and each
`REQ-CL-*` / `REQ-LF-*` marker is wired to a `#[spec_test]` in its owning crate.

## Appendix: `.plcproj` library-reference shapes

Grounded in real TwinCAT projects (see *References*). A `.plcproj` is an MSBuild
project (`xmlns="http://schemas.microsoft.com/developer/msbuild/2003"` — the same
namespace the existing discovery already reads `<Compile Include>` from). Library
references live in `<ItemGroup>` as one of two element types.

**`PlaceholderReference`** — the common, version-flexible form. `Include` is the
placeholder name; `DefaultResolution` is `"<Name>, <Version> (<Vendor>)"` where
the version is usually the `*` wildcard; `Namespace` is the qualifier the source
may write (`Tc2_Math.FLOOR`):

```xml
<PlaceholderReference Include="Tc2_Math">
  <DefaultResolution>Tc2_Math, * (Beckhoff Automation GmbH)</DefaultResolution>
  <Namespace>Tc2_Math</Namespace>
</PlaceholderReference>
```

**`LibraryReference`** — a concrete, pinned reference. `Include` is
`"<Name>,<Version>,<Vendor>"`:

```xml
<LibraryReference Include="Tc2_Utilities,3.3.7.0,Beckhoff Automation GmbH">
  <Namespace>Tc2_Utilities</Namespace>
</LibraryReference>
```

Implications for this design:

- The **`<Namespace>`** element *is* the qualifier→library map, supplied by the
  project. That grounds Open Question 1: for project-driven activation we do not
  have to infer the namespace — the project states it.
- A `<SystemLibrary>true</SystemLibrary>` child marks CODESYS/visualization
  system libraries (e.g. `Recipe Management`, `VisuElems`). These are not
  vendor-authored ST we would bundle; the first increment skips them.
- The version is commonly `*`, so REQ-CL-sources-003 name matching is the
  load-bearing rule; version matching is the residual open question above.

## References

- [Real `.plcproj` referencing `Tc2_Math`](https://github.com/evanmj/StructuredTextVideoSeries/blob/master/EP2-/Untitled1/Untitled1.plcproj)
  and [one with a pinned `LibraryReference`](https://github.com/hiroMTB/n5TC/blob/master/sample/PTP/PTP/TwinCAT_NC_Sample_PTP_Move/TwinCAT_NC_Sample_PTP_Move.plcproj)
  — grounding for the appendix.
- [Beckhoff InfoSys: PLC libraries and placeholders](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/41891384434359666059.html)
- [ADR-0024: Function-local re-init via bytecode prologue](../adrs/0024-function-local-reinit-via-bytecode-prologue.md)
  — initializers must constant-fold; `PI`-as-constant complies.
- [ADR-0036: No IronPLC dialect](../adrs/0036-no-ironplc-dialect.md)
- [ADR-0038: No restrictions on flag combinations](../adrs/0038-no-restrictions-on-flag-combinations.md)
  — bounds the portability promise.
- [ADR-0040: Dialect violations diagnosed in policy phase](../adrs/0040-dialect-violations-diagnosed-in-policy-phase.md)
  — the reverse-direction guarantee.
- [IEC 61131-3 Compliance steering](../steering/iec-61131-3-compliance.md)
  — permissive parsing, configurable validation; vendor extensions are additive.
- [Syntax Support Guide](../steering/syntax-support-guide.md)
  — `--allow-*` flag and dialect machinery.
