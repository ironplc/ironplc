# Only Bundled Definitions Name the Compiler's Standard Operations

status: proposed
date: 2026-12-16

## Context and Problem Statement

TcUnit 1.3.1 calls TwinCAT's string functions with named arguments. It uses
the input names Beckhoff's `Tc2_Standard` library declares:

```
LEN(STR := s)
CONCAT(STR1 := a, STR2 := b)
LEFT(STR := s, SIZE := n)
RIGHT(STR := s, SIZE := n)
DELETE(STR := s, LEN := n, POS := p)
FIND(STR1 := s, STR2 := '.')
```

IronPLC declares these functions itself, under the input names IEC 61131-3
gives them: `IN`, `IN1`, `IN2`, `L` and `P`
(`analyzer/src/intermediates/stdlib_function.rs`). So
`ironplcc check --dialect twincat` reports 37 P4023 on TcUnit
(REQ-CB-analyzer-034). A positional call binds either way.

TcUnit's `.plcproj` references `Tc2_Standard`
([tcunit-support.md](../design/tcunit-support.md)). IronPLC bundles no library
of that name, so the reference is P6011 (REQ-CL-sources-004).
[ADR-0070](0070-the-caller-names-the-library-references-to-ignore.md) lets the
caller ignore a reference to a library the project does not need. A TwinCAT
project needs `Tc2_Standard` whenever it uses a string function, a timer or
a counter, so ignoring it is not an answer: each name it would have declared
then resolves to IronPLC's declaration, which ADR-0070 names as its risk.
TcUnit's string calls show that risk: they resolve to IronPLC's declarations
and fail to bind.

In TwinCAT, `Tc2_Standard` holds the string functions above, and the timers,
edge triggers, counters and bistables (`TON`, `F_TRIG`, `CTU`, `RS` and the
rest). Other members of IEC 61131-3's standard surface, such as `ABS` and the
conversions, are TwinCAT operators that need no library
([tc2-builtins.md](../design/library-interfaces/tc2-builtins.md)). In the
maintainer's understanding, a TwinCAT project that does not reference
`Tc2_Standard` has no `LEN` and no `TON`.
[ADR-0075](0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-standard-library.md)
follows that: the `twincat` profile's standard library is TwinCAT's operators,
and a TwinCAT project gets `Tc2_Standard`'s members by referencing it.

So under the `twincat` profile, `LEN` and `TON` come from `Tc2_Standard` and
from nowhere else. Yet the operations they run are the compiler's own, and the
recorded decisions give a library no way to reach them except by a name every
program can use:

* IronPLC's standard functions and function blocks are Rust tables in the
  analyzer, about 2,700 lines in four files with their tests. They name each
  operation with IEC 61131-3's declaration, in every compilation.
* A vendor's names ship in a compatibility library, whose bodies are ST
  ([ADR-0042](0042-library-functions-over-compiler-intrinsics.md) rules 1
  and 2). A body reaches a native operation through a compiler intrinsic in the
  `__` namespace (rule 3), and every program can call that intrinsic too. An
  ST `Tc2_Standard` would need about ten new `__` names, such as `__LEN`, and
  its timers and counters would be ST function blocks beside the compiler's.
* ADR-0042 rejected the alternative, an operation with no name that a
  library's manifest binds ("Rejected: manifest-bound unnamed builtins"): a
  file the compiler does not own would decide what it emits, and nothing would
  hold the library's declaration to the operation's.
* A library's declarations are ordinary source (REQ-CL-analyzer-007). A
  library that declares `LEN` is P4016 today, and one that declares `TON` is
  P4015, as a user's declaration would be.
* A collision between a library and the standard surface is deferred
  ([compatibility-libraries.md](../design/compatibility-libraries.md),
  *Future Goals*).

How does a compilation get the compiler's standard operations under a
vendor's declarations, from the vendor's library and from nowhere else?

## Decision Drivers

* **The real target's declarations** ([ADR-0036](0036-no-ironplc-dialect.md)).
  A TwinCAT program that names `Tc2_Standard`'s inputs compiles. Under the
  `twincat` profile, `LEN` exists when `Tc2_Standard` is referenced, and not
  otherwise, as in TwinCAT.
* **An operation is reached only through what names it.** Under the `twincat`
  profile, no name but `Tc2_Standard`'s `LEN` reaches the `LEN` operation: no
  IEC declaration and no `__` alias (the maintainer, 2026-12-16).
* **Code emission stays compiler-owned** (ADR-0042). Nothing a user supplies
  decides which operation a call runs, and no declaration can disagree with its
  operation.
* **One declaration per name in a compilation.** A name never has two
  declarations that a precedence rule must choose between, and nothing calls
  itself through a wrapper.
* **One implementation of each operation.** TwinCAT's `TON` and IEC 61131-3's
  run the same code, tested once, and a behavior policy such as `F_TRIG`'s
  first call applies to both
  ([ADR-0049](0049-behavior-policies-selected-at-compile-time.md)).
* **One mechanism for every vendor** whose library declares standard
  operations, such as CODESYS's `Standard` library (fact 4), and adding one
  should not need Rust.

## Considered Options

The maintainer put the first four. The others came up while weighing them.

* **A** — A bundled ST `Tc2_Standard` library wins over the built-ins for the
  project that activates it, as the first rule of the deferred precedence
  design.
* **B** — The dialect chooses the declarations. Under `twincat`, the
  built-ins take `Tc2_Standard`'s input names.
* **C** — Accept both sets of input names in every compilation.
* **D** — Design the deferred collision and precedence mechanism in full now,
  with `Tc2_Standard` its first user.
* **E** — A behavior policy selects the declarations.
* **F** — A user-supplied configuration renames the built-ins' inputs, or
  adds names to them.
* **G** — A bundled overlay, activated by a reference to `Tc2_Standard`,
  renames the built-ins' inputs.
* **H** — An explicit option selects a standard library, whose declarations
  replace the IEC declarations of the members it lists, in Rust tables.
* **I** — An explicit option selects a standard library that is a complete
  definition bundled as data, and `Tc2_Standard` is such a standard library.
* **J** — The compiler's standard operations have no names. Bundled
  definitions name them: the profile's standard library is one definition, and
  `Tc2_Standard` is another, in scope when a project references it.
* **K** — `Tc2_Standard` is an ST compatibility library whose bodies call new
  `__` intrinsics, under a `twincat` standard library that lacks its names.

## Decision Outcome

Proposed option: **J — only bundled definitions name the compiler's standard
operations**. It gives a TwinCAT program exactly TwinCAT's names, from the
library TwinCAT has them in, runs each through the compiler's one
implementation, and makes a vendor's declarations a file rather than code. The
maintainer chose it over K (see *Decisions*).

* **Operations have no names of their own.** An *operation* is one of the
  compiler's built-in functions (`LEN`, a conversion) or standard function
  blocks (`TON`). No operation has a name in any scope by itself. A program
  reaches one only through an entry of a definition that names it.
* **A definition names operations.** A *definition* is a file, bundled into
  the compiler when it is built, that lists functions and function blocks:
  each one's name, inputs, outputs or return type, and the operation it runs.
  The names of inputs and outputs are the definition's own, so one operation
  serves `IN` and `STR` alike.
* **There are two kinds of definition.**
  * A *standard library* definition is in scope in every compilation that
    selects it, with no activation. The profile selects exactly one, and
    `--standard-library` overrides it (ADR-0075). `iec61131-3-ed2` and
    `iec61131-3-ed3` declare IEC 61131-3's names. `twincat` declares what
    TwinCAT has with no library reference.
  * A *library* definition is in scope only when its library is activated, as
    a compatibility library is: by a project's reference or by `--library`
    (REQ-CL-sources-005). `Tc2_Standard` is one.
* **Under the `twincat` profile, `Tc2_Standard` is the only route.** The
  `twincat` standard library does not declare `LEN`, `CONCAT`, `TON` or any
  other member of `Tc2_Standard`. With the reference, they have
  `Tc2_Standard`'s declarations. Without it, they are undeclared, as in
  TwinCAT. No `__` alias of their operations exists.
* **A definition is complete.** A standard library definition lists every
  function and function block a compilation has with no library reference. A
  library definition lists every member of its library. An entry IronPLC has no
  operation for is declared without one, and using it is an error, P9001 for a
  function block and a new P9004 for a function, rather than a name that
  silently does not exist.
* **Each entry is checked against its operation.** Loading a definition checks
  every entry: the number of inputs, their order, the types the operation
  accepts, its return type, and a function block's fields. A definition that
  fails the check does not load, and a test loads every bundled definition.
* **No entry has a condition.** An entry never depends on a compiler option
  (ADR-0075).
* **Definitions are bundled, never supplied.** A definition is a file in the
  analyzer's source tree, embedded in the compiler when it is built. The user
  cannot supply one, because each is a real target's (ADR-0036).
* **What stays in code.** The `__` intrinsics that ST compatibility libraries
  call (ADR-0042 rule 3), the function-like operators of the dialect (`SIZEOF`,
  rule 4) and the elementary types.
* **Libraries are additive.** A library, ST or definition, never replaces a
  name of the selected standard library. One that declares such a name is a
  duplicate, as REQ-CL-analyzer-007 already makes it. Under the `twincat`
  profile, `Tc2_Standard` collides with nothing. A collision between two
  libraries stays deferred.
* **The reference is satisfied.** IronPLC bundles `Tc2_Standard`, so a
  reference to it activates its definition, and is no longer P6011.
* **The prefix resolves.** With `Tc2_Standard` activated, `Tc2_Standard.TON`
  names its `TON` (REQ-CL-analyzer-008) and `Tc2_Standard.LEN(STR := s)` calls
  its `LEN`, as for any library.
* **A vendor definition records its provenance.** Like a library manifest
  (REQ-CL-sources-007), a definition lists the public references it was
  authored from. `Tc2_Standard`'s is authored clean-room under Tier B, from a
  committed interface spec, `specs/design/library-interfaces/tc2-standard.md`.

[standard-library-definitions.md](../design/standard-library-definitions.md)
specifies the definitions, their format, the requirements and the problem
code.

### Consequences

* Good, because TcUnit's 37 P4023, and its P6011 for `Tc2_Standard`, go away
  under the `twincat` profile. TcUnit's source does not change.
* Good, because a TwinCAT program has exactly TwinCAT's names. `LEN` without
  the reference is undeclared, as in TwinCAT.
* Good, because each name has one declaration per compilation. There is no
  wrapper body, no precedence rule and no `__` alias per member.
* Good, because each operation has one implementation. TwinCAT's `TON` is the
  compiler's `TON`, and the `F_TRIG` policy applies under every definition.
* Good, because emission stays safe: every operation is the compiler's, every
  entry is checked against its operation before it is used, and no user can
  supply a definition.
* Good, because a vendor's declarations are a data file with its references,
  reviewable without compiler expertise, where ADR-0042 noted that compiler
  tables carry no provenance. CODESYS's `Standard` library, if fact 4 shows it
  needs one, is one more file.
* Neutral, because the existing `__` intrinsics stay callable from any
  program. Only the standard operations lose their names.
* Bad, because moving the tables into definitions is a large change. The
  format has to express everything the tables do: `ANY_*` inputs and results,
  extensible inputs and function blocks' fields. The Rust type checker no
  longer checks the declarations; the load-time check and its test do.
* Bad, because a library can now be one of two kinds: ST source, or a
  definition. A vendor's library is a definition when its members are the
  compiler's standard operations, and ST otherwise.
* Bad, because `Tc2_Standard` and the `twincat` standard library have to be
  specified whole before the `twincat` profile uses them. Facts 2 and 3 are
  prerequisites, and authoring them clean-room is a large task.
* Bad, because activating `Tc2_Standard` under an IEC profile reports each of
  its standard names as a duplicate. A TwinCAT project is compiled with the
  `twincat` profile.
* Bad, because writing the documentation will be hard. A standard name no
  longer has one declaration: `LEN` takes `IN` under an IEC profile, takes
  `STR` under `twincat` with `Tc2_Standard`, and does not exist under
  `twincat` without it. Each of the 88 pages under
  `docs/reference/standard-library/` shows one signature, one declaration and
  one inputs table, and 86 of them run a playground example; each has to say
  which definitions declare the name, show each declaration, and run its
  example under a profile, with `Tc2_Standard` where the profile needs it. A
  reader also has to learn profiles, standard libraries and two kinds of
  library before they can tell why `LEN` is undeclared. The pages are written
  by hand rather than generated from the definitions, so that a page can show
  a special case. The docs build checks each page's declarations against the
  definitions, so a page that falls out of step fails the build rather than
  misleading a reader.

### Confirmation

* `standard-library-definitions.md`'s requirements are wired to conformance
  tests in their owning crates. The change that does it flips this ADR to
  `accepted`.
* The change that introduces the IEC definitions leaves every existing
  analyzer, codegen and end-to-end test unchanged.
* A test loads every bundled definition, so a definition that does not fit
  its operations fails the build's tests.
* `ironplcc check --profile twincat` on TcUnit 1.3.1 reports no P4023 and no
  P6011 for `Tc2_Standard`.
* Under the `twincat` profile, a program that calls `LEN` and does not
  reference `Tc2_Standard` reports `LEN` as undeclared, and no other name
  reaches the `LEN` operation.
* Review confirms that no compatibility library under
  `compiler/sources/resources/libs/` declares a name of a standard library,
  and that no definition is read from outside the compiler at run time.

## Pros and Cons of the Options

### A — A bundled ST library wins for the project that activates it

* Good, because it uses the library mechanism as it stands: the project's own
  reference activates `Tc2_Standard`.
* Bad, because a library becomes special: its declaration replaces the
  compiler's, where REQ-CL-analyzer-007 makes it a duplicate.
* Bad, because the library's bodies cannot call the built-in by its name. Each
  member needs a `__` alias of its operation, which every program can then
  call.
* Bad, because the timers and counters would become library function blocks,
  with bodies of their own, beside the standard blocks lowering knows.
* Bad, because a reference changes what a standard name means, and activation
  is compilation-wide.

### B — The dialect chooses the declarations

* Good, because a TwinCAT user passes nothing new. REQ-CB-analyzer-056 is a
  precedent.
* Bad, because a dialect is the language (the glossary), and these
  declarations are the vendor's library. REQ-CL-analyzer-006 keeps the two
  apart.

### C — Accept both sets of names

* Good, because nothing new is passed.
* Bad, because it accepts combinations no target declares, such as
  `CONCAT(IN1 := a, STR2 := b)`, which ADR-0036 forbids, unless fact 1 shows
  that TwinCAT accepts both sets.

### D — The full collision and precedence mechanism now

* Good, because it settles the deferred question for every library at once.
* Bad, because its first rule is A, with A's problems. The rest is design that
  no current program needs.
* Bad, because it delays TcUnit for that design.

### E — A behavior policy selects the declarations

* Good, because policies already compose with presets, and each has a flag.
* Bad, because a policy is "one semantic of a standard operation", encoded in
  the bytecode (ADR-0049, rules 1 and 3). Input names are not a semantic and
  never reach the bytecode.

### F — A user-supplied configuration renames or adds input names

* Good, because it serves any vendor with no compiler change.
* Bad, because a user could configure names no target declares, which ADR-0036
  forbids.
* Bad, because a user-supplied file would decide which operation a call runs,
  which ADR-0042 rejected.

### G — A bundled overlay activated by the reference

* Good, because the project's own reference turns it on.
* Bad, because a reference changes what a standard name means, as in A: the
  IEC declarations exist first, and the overlay renames them.

### H — An explicit option overlays some declarations, in Rust tables

* Good, because it is a small change.
* Bad, because the vendor's declarations are specified only in part, and a
  name TwinCAT lacks still exists.
* Bad, because each vendor's declarations are Rust, with no provenance record.

### I — An explicit option selects `Tc2_Standard` as the standard library

* Good, because it gives TwinCAT's declarations with one checked declaration
  per name.
* Bad, because in TwinCAT, `Tc2_Standard` is a library a project references,
  not a standard library: a TwinCAT program that does not reference it would
  still have `LEN`.
* Bad, because a TwinCAT user would pass a second option beside the profile.

### J — Only bundled definitions name the standard operations

* Good, for the reasons in the decision outcome.
* Bad, for the costs in *Consequences*.

### K — An ST `Tc2_Standard` over new `__` intrinsics

* Good, because it follows ADR-0042 as written, and its bodies are reviewable
  ST.
* Bad, because each new intrinsic, such as `__LEN`, is callable from every
  program under every profile, so the operations are reachable other than
  through `Tc2_Standard`.
* Bad, because the timers, counters, edge triggers and bistables become ST
  function blocks, a second implementation of each beside the compiler's, and
  the `F_TRIG` policy no longer applies under `twincat`.
* Bad, because the timers need a clock, which is one more intrinsic.

## More Information

### Decisions

Answered by the maintainer on 2026-12-15, when this ADR proposed I:

1. **Only an explicit option selects a standard library.** Without it, a
   compilation uses IEC 61131-3's. ADR-0075 makes the profile that option; a
   reference still never selects one.
2. **Selecting a standard library selects all of its items, and a definition
   specifies all of them.** The code builds the declarations from whatever the
   selected definition specifies. This holds for library definitions too.
3. **`CONCAT`'s input count and `F_TRIG`'s first call stay on the dialect
   axis** for now. ADR-0075 replaces this for `CONCAT`: its input count is
   part of each standard library. `F_TRIG`'s first call stays a behavior
   policy.
4. **Selecting a standard library is independent of a project's reference to
   that library.** It still is: no reference selects a standard library.

Answered by the maintainer on 2026-12-16:

5. **What a program gets today may change.** This decision need not keep
   compiling, or keep the behavior of, a program that compiles today.
6. **The `twincat` profile does not select `Tc2_Standard`** (ADR-0075).
   TwinCAT's standard library is small, and a project gets `Tc2_Standard`'s
   members by referencing it.
7. **IronPLC bundles `Tc2_Standard`, and the standard operations are visible
   only through it.** "We need to bundle something for `Tc2_Standard`, but we
   then need to make standard functions invisible other than through that
   library." This is J, not K.

The maintainer also expects, in the distant future, overloads that combine
different names, such as a member that takes both an IEC and a vendor name
for one input. This decision does not provide them.

### Facts to establish before accepting

The session that drafted this ADR could not open Beckhoff's or CODESYS's
pages, because its network policy blocks both hosts. The input names above
come from TcUnit's source, not from Beckhoff. Each fact is to be checked
against the vendor's documentation, or against the toolchain, before this ADR
moves to `accepted`.

1. **Does TwinCAT accept the IEC names**, as in `LEN(IN := s)`, when
   `Tc2_Standard` is referenced? This decides whether the `Tc2_Standard`
   definition rejects them. If TwinCAT accepts both, a definition needs one
   input with two names, which is the overloads the maintainer places in the
   distant future. Sources: a two-line test in TwinCAT XAE; Beckhoff's
   `Tc2_Standard` pages, which IronPLC's documentation already links (for
   `LEN`, `tcplclib_tc2_standard/74418699.html` on infosys.beckhoff.com).
2. **`Tc2_Standard`'s members and declarations**: every member, its input
   names, input types, return type and fixed `STRING` lengths; which members
   have names that are not IEC names; and whether it declares data types.
   Source: the same pages. This is the content of `tc2-standard.md`.
3. **What TwinCAT has with no library reference**: which IEC names TwinCAT
   provides as operators, with which declarations, and that `LEN`, `CONCAT`
   and `TON` are not available without `Tc2_Standard`. Sources: the Operators
   section of Beckhoff's TwinCAT 3 PLC introduction; a TwinCAT XAE project
   with the reference removed. This sets the entries of the `twincat` standard
   library (ADR-0075 fact 1).
4. **CODESYS.** What CODESYS has with no library reference, and what its
   `Standard` library declares. This decides whether the `codesys` profile
   needs its own standard library and a `Standard` library definition.

### Delivery

Per the [development process](../steering/development-standards.md#development-process),
an issue lists the pull requests:

1. The interface specs, `tc2-standard.md` and one for TwinCAT's operators,
   authored from facts 2 and 3 and merged as their own non-squashed commits
   before any definition cites them
   ([authoring policy](../steering/compatibility-library-authoring.md)).
2. A prefactor: the definition format, its loader and check, and the
   `iec61131-3-ed2` and `iec61131-3-ed3` definitions, from which the analyzer
   builds its standard functions and function blocks in place of the tables.
   Until ADR-0075 removes the four library flags, the analyzer applies them to
   the loaded definition as it applies them to the tables today.
   Behavior-preserving.
3. The profile (ADR-0075).
4. Library definitions activated by a reference, the `Tc2_Standard`
   definition, the `twincat` standard library and the `twincat` profile's
   selection of it, the prefix, and P9004.

### Relationship to other records

* **ADR-0036** is why C and F are out, and why a user cannot supply a
  definition.
* **ADR-0038** stands. The options that select definitions compose freely with
  the others.
* **ADR-0042** stands, with its "Rejected: manifest-bound unnamed builtins"
  revisited for the standard operations. The shape it rejected, an operation
  with no name that a library binds, is what this decision adopts, with both of
  its objections met: no file outside the compiler decides what it emits,
  because definitions are bundled into the compiler, and no declaration can
  disagree with its operation, because each entry is checked against it before
  use. Rule 1 holds: a vendor's names ship in a library, activated as one,
  which is a definition rather than ST when its members are standard
  operations. Rules 2 and 3 hold for ST compatibility libraries, and the `__`
  intrinsics stay. Its rejection of "Library functions for everything" was of
  an ST library for the standard surface; a standard library definition is
  neither ST nor activated.
* **ADR-0049** stands. A policy applies to an operation whichever definition
  names it.
* **ADR-0070** stands. It is for references a project does not need. A
  reference to `Tc2_Standard` is satisfied by IronPLC's bundled definition.
* **ADR-0075** selects the standard library by profile, and is why entries
  have no conditions.
* **compatibility-libraries.md**: this decision settles the half of
  *Collision resolution / precedence* that concerns a library and the
  standard surface. Its `FLOOR` worked example was never a collision with a
  built-in, because IronPLC declares no `FLOOR`.
* **tcunit-support.md** lists `Tc2_Standard` among TcUnit's references, which
  this decision satisfies.
