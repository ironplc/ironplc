# A Vendor Library of Standard Operations Is a Bundled Definition

status: proposed
date: 2026-12-18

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
([tc2-builtins.md](../design/library-interfaces/tc2-builtins.md)). A TwinCAT
project has to reference `Tc2_Standard` to use its functions and function
blocks (the maintainer, 2026-12-18): one that does not reference it has no
`LEN` and no `TON`.
[ADR-0075](0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md)
follows that: the `twincat` profile's base set is TwinCAT's operators,
and a TwinCAT project gets `Tc2_Standard`'s members by referencing it.

So under the `twincat` profile, `LEN` and `TON` come from `Tc2_Standard` and
from nowhere else. Yet the operations they run are the compiler's own, and the
recorded decisions give a library no way to reach them except by a name every
program can use:

* IronPLC's standard functions and function blocks are Rust tables in the
  analyzer, about 2,700 lines in four files with their tests. They declare
  each operation with IEC 61131-3's declaration.
* A vendor's names ship in a compatibility library, whose bodies are ST
  ([ADR-0042](0042-library-functions-over-compiler-intrinsics.md) rules 1
  and 2). A body reaches a native operation through a compiler intrinsic in the
  `__` namespace (rule 3), and every program can call that intrinsic too. An
  ST `Tc2_Standard` would need about ten new `__` names, such as `__LEN`, and
  its timers and counters would be ST function blocks beside the compiler's.
* ADR-0042 rejected the alternative, an operation that a library's manifest
  binds ("Rejected: manifest-bound unnamed builtins"): a file the compiler
  does not own would decide what it emits, and nothing would hold the
  library's declaration to the operation's.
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
* **One mechanism for every vendor library of standard operations**, such as
  CODESYS's `Standard` library (fact 4), and adding one should not need Rust.
* **Deliver TcUnit early.** The change that makes TcUnit's calls bind should
  not wait for a rewrite of the IEC standard surface.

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
* **H** — An explicit option selects a base set, whose declarations
  replace the IEC declarations of the members it lists, in Rust tables.
* **I** — An explicit option selects a base set that is a complete
  definition bundled as data, and `Tc2_Standard` is such a base set.
* **J** — The compiler's standard operations have no names. Bundled
  definitions name them: the profile's base set is one definition, and
  `Tc2_Standard` is another, in scope when a project references it.
* **K** — `Tc2_Standard` is an ST compatibility library whose bodies call new
  `__` intrinsics, under a `twincat` base set that lacks its names.
* **L** — The IEC declarations stay in the Rust tables, and a base set
  is a bundled file that lists which of their names it keeps. A vendor library of
  standard operations, such as `Tc2_Standard`, is a bundled definition whose
  entries name the compiler's operations.

## Decision Outcome

Proposed option: **L — a vendor library of standard operations is a bundled
definition, over IEC declarations that stay in Rust**. It gives a TwinCAT
program exactly TwinCAT's names, from the library TwinCAT has them in, and runs
each through the compiler's one implementation. Unlike J, it leaves the IEC
standard surface where it is, so TcUnit does not wait for that surface to move
into data. The maintainer chose L over J on 2026-12-18 (see *Decisions*).

* **The IEC declarations stay in Rust.** The analyzer's tables keep declaring
  the standard functions and function blocks under IEC 61131-3's names, and
  keep being the list of the compiler's operations.
* **A base set is a bundled file that lists what it keeps.** The
  profile selects exactly one, and `--base-set` overrides it
  (ADR-0075). A base set is a TOML file, bundled into the compiler,
  that says which edition's tables it starts from, whether `CONCAT` and the
  comparisons are extensible, and which of the tables' names it keeps, each
  written out, with ST sources for the vendor functions and data types the
  target has with no reference. It never renames an input or changes a
  declaration of the tables.
  `iec61131-3-ed2` and `iec61131-3-ed3` keep every name of their edition.
  `twincat` keeps only the names TwinCAT has with no library reference, and
  its ST sources replace the `Tc2_BuiltIns` compatibility library (ADR-0075).
* **Keeping and bringing into visibility are separate.** Selecting a profile
  reads its base set's file and no library definition: the `twincat`
  file's list is its own, not derived from `Tc2_Standard`. Activating a
  library reads its definition, which brings its names into visibility. A test
  checks that the `twincat` file keeps none of `Tc2_Standard`'s names, so
  activating it is never a duplicate.
* **A library definition names operations under a vendor's declarations.** A
  *library definition* is a file, bundled into the compiler when it is built,
  that lists functions and function blocks: each one's name, inputs, outputs or
  return type, and the operation it runs. Its names, input names and types are
  the vendor's own, so one operation serves `IN` and `STR` alike, and the
  vendor's `STRING(255)` is the input's type. A library definition is in scope
  only when its library is activated, as a compatibility library is: by a
  project's reference or by `--library` (REQ-CL-sources-005). `Tc2_Standard`
  is one.
* **Under the `twincat` profile, `Tc2_Standard` is the only route.** The
  `twincat` base set does not keep `LEN`, `CONCAT`, `TON` or any
  other member of `Tc2_Standard`. With the reference, they have
  `Tc2_Standard`'s declarations. Without it, they are undeclared, as in
  TwinCAT. No `__` alias of their operations exists.
* **Nothing activates `Tc2_Standard` but a reference.** Neither the profile
  nor the absence of a project file activates it. A single TwinCAT file
  checked with no project needs `--library Tc2_Standard`.
* **A library definition is complete.** It lists every member of its library,
  except those the maintainer has left out for now (decisions 17 and 19).
  An entry IronPLC has no operation for is declared without one, and using it
  is an error, P9001 for a function block and a new P9004 for a function,
  rather than a name that silently does not exist.
* **Each entry is checked against its operation.** Loading a definition checks
  every entry: that its inputs are the operation's operands, the types the
  operation accepts, its return type, and a function block's fields. An entry
  may list its inputs in a different order from the operation's operands, and
  says which operand each input is. A definition that fails the check does not
  load, and a test loads every bundled definition.
* **A call converts to the entry's declared types.** An argument is converted
  to the entry's input type as an assignment to it would be, and the
  operation's result to the entry's return type. Under `Tc2_Standard`, whose
  string inputs and results are `STRING(255)`, a longer string is truncated as
  it would be by an assignment to a `STRING(255)`.
* **Behavior stays on the policy axis.** A definition changes declarations
  only. Where a vendor's operation behaves differently from IEC 61131-3's, the
  difference is a behavior policy (ADR-0049) that applies whichever
  declaration names the operation, not a second implementation.
* **No entry has a condition.** An entry never depends on a compiler option
  (ADR-0075).
* **Definitions are bundled, never supplied.** A definition is a file in the
  analyzer's source tree, embedded in the compiler when it is built. The user
  cannot supply one, because each is a real target's (ADR-0036).
* **Libraries are additive.** A library, ST or definition, never replaces a
  name of the selected base set. One that declares such a name is a
  duplicate, as REQ-CL-analyzer-007 already makes it. Under the `twincat`
  profile, `Tc2_Standard` collides with nothing. A collision between two
  libraries, and a project's own declaration of a name a library declares,
  stay deferred.
* **The reference is satisfied.** IronPLC bundles `Tc2_Standard`, so a
  reference to it activates its definition, and is no longer P6011.
* **The prefix resolves.** With `Tc2_Standard` activated, `Tc2_Standard.TON`
  names its `TON` (REQ-CL-analyzer-008) and `Tc2_Standard.LEN(STR := s)` calls
  its `LEN`, as for any library.
* **A vendor definition records its provenance.** Like a library manifest
  (REQ-CL-sources-007), a definition lists the public references it was
  authored from. `Tc2_Standard`'s is authored clean-room under Tier B, from a
  committed interface spec, `specs/design/library-interfaces/tc2-standard.md`.

[base-sets-and-library-definitions.md](../design/base-sets-and-library-definitions.md)
specifies the base sets, the library definitions, their format, the
requirements and the problem code.

### Consequences

* Good, because TcUnit's 37 P4023, and its P6011 for `Tc2_Standard`, go away
  under the `twincat` profile. TcUnit's source does not change.
* Good, because a TwinCAT program has exactly TwinCAT's names. `LEN` without
  the reference is undeclared, as in TwinCAT.
* Good, because each name has one declaration per compilation. There is no
  wrapper body, no precedence rule and no `__` alias per member.
* Good, because each operation has one implementation. TwinCAT's `TON` is the
  compiler's `TON`, and the `F_TRIG` policy applies under every declaration.
* Good, because emission stays safe: every operation is the compiler's, every
  entry is checked against its operation before it is used, and no user can
  supply a definition.
* Good, because a vendor library's declarations are a data file with its
  references, reviewable without compiler expertise. CODESYS's `Standard`
  library, if fact 4 shows it needs one, is one more file.
* Good, because the IEC tables, their tests and the standard library pages of
  the documentation stay as they are. TcUnit's fix does not wait for them.
* Neutral, because the existing `__` intrinsics stay callable from any
  program. Only the members of `Tc2_Standard` lose their IEC names under the
  `twincat` profile.
* Bad, because declarations come from two places: the IEC declarations from
  Rust tables, a vendor library's from a data file. The tables carry no
  provenance record, as ADR-0042 noted.
* Bad, because the `twincat` base set's `keep` list and
  `Tc2_Standard`'s definition must not overlap, which a test checks rather
  than construction.
* Bad, because each IEC base set's file writes out every name of its
  tables, mostly the type conversions, so the names are listed twice, held in
  step by a test.
* Bad, because a base set can only keep or leave out the tables'
  names. If TwinCAT declares an operator it has with no reference differently
  from IEC 61131-3 (fact 3), a filter cannot express it, and that name needs
  a declaration of its own.
* Bad, because a library can now be one of two kinds: ST source, or a
  definition. A vendor's library is a definition when its members are the
  compiler's standard operations, and ST otherwise.
* Bad, because a call through a definition may need a conversion at each
  input and at the result, such as the truncation to `STRING(255)`, which
  lowering does not insert for the IEC declarations.
* Bad, because `Tc2_Standard` has to be specified whole before the `twincat`
  profile uses it. Fact 2 is a prerequisite, and authoring it clean-room is a
  large task.
* Bad, because activating `Tc2_Standard` under an IEC profile reports each of
  its standard names as a duplicate. A TwinCAT project is compiled with the
  `twincat` profile.
* Bad, because the documentation shows less. A standard function's page keeps
  IEC 61131-3's declaration and links to the pages that say how a profile and
  a vendor library change it, so a reader of the `LEN` page does not see
  `Tc2_Standard`'s `STR` without following the link.

### Confirmation

* `base-sets-and-library-definitions.md`'s requirements are wired to conformance
  tests in their owning crates. The change that does it flips this ADR to
  `accepted`.
* A test loads every bundled definition, so a definition that does not fit
  its operations fails the build's tests.
* `ironplcc check --profile twincat` on TcUnit 1.3.1 reports no P4023 and no
  P6011 for `Tc2_Standard`.
* Under the `twincat` profile, a program that calls `LEN` and does not
  reference `Tc2_Standard` reports `LEN` as undeclared, and no other name
  reaches the `LEN` operation.
* Review confirms that no compatibility library under
  `compiler/sources/resources/libs/` declares a name of a base set,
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

### I — An explicit option selects `Tc2_Standard` as the base set

* Good, because it gives TwinCAT's declarations with one checked declaration
  per name.
* Bad, because in TwinCAT, `Tc2_Standard` is a library a project references,
  not a base set: a TwinCAT program that does not reference it would
  still have `LEN`.
* Bad, because a TwinCAT user would pass a second option beside the profile.

### J — Only bundled definitions name the standard operations

The IEC base sets would be definitions too, generated from the
tables and replacing them, and the compiler's operations would have no names
of their own.

* Good, because every declaration, IEC or vendor, would be one kind of thing:
  a data file with its references.
* Good, because a base set could declare a name differently from IEC
  61131-3, where L can only keep or leave it out.
* Bad, because moving the tables into definitions is a large change. The
  format would have to express everything the tables do: `ANY_*` inputs and
  results, extensible inputs and function blocks' fields. The Rust type checker
  would no longer check the declarations.
* Bad, because TcUnit's fix would wait for that move.
* Bad, because each of the 88 pages under `docs/reference/standard-library/`
  would have to show every definition's declaration of its name, checked
  against the definitions by the docs build.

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

### L — Vendor libraries are definitions over IEC declarations in Rust

* Good, for the reasons in the decision outcome.
* Bad, for the costs in *Consequences*.

## More Information

### Decisions

Answered by the maintainer on 2026-12-15, when this ADR proposed I:

1. **Only an explicit option selects a base set.** Without it, a
   compilation uses IEC 61131-3's. ADR-0075 makes the profile that option; a
   reference still never selects one.
2. **Selecting a base set selects all of its items, and a definition
   specifies all of them.** This holds for library definitions. Under L, a
   base set specifies its items by writing out which of the tables'
   names it keeps.
3. **`CONCAT`'s input count and `F_TRIG`'s first call stay on the dialect
   axis** for now. ADR-0075 replaces this for `CONCAT`: its input count is
   part of each base set. `F_TRIG`'s first call stays a behavior
   policy.
4. **Selecting a base set is independent of a project's reference to
   that library.** It still is: no reference selects a base set.

Answered by the maintainer on 2026-12-16:

5. **What a program gets today may change.** This decision need not keep
   compiling, or keep the behavior of, a program that compiles today.
6. **The `twincat` profile does not select `Tc2_Standard`** (ADR-0075).
   TwinCAT's base set is small, and a project gets `Tc2_Standard`'s
   members by referencing it.
7. **IronPLC bundles `Tc2_Standard`, and the standard operations are visible
   only through it.** "We need to bundle something for `Tc2_Standard`, but we
   then need to make standard functions invisible other than through that
   library." This rules out K.

Answered by the maintainer on 2026-12-18, in review of J:

8. **The IEC declarations stay in Rust, and the profile acts as a filter.**
   This is L, not J. The filter is a bundled TOML file of its own, which
   writes out the names it keeps (the maintainer preferred a keep list to a
   hide list); selecting a profile does not read `Tc2_Standard`'s definition,
   and activating `Tc2_Standard` brings its names into visibility.
9. **No default reference.** The `twincat` profile does not treat
   `Tc2_Standard` as referenced when no project file is discovered. TwinCAT's
   rules for which libraries a project has are complex, and adding a default
   would break the promise that a profile activates no library. The
   playground is not a TwinCAT use case.
10. **A definition may reorder inputs**, and behavioral differences belong on
    the policy axis.
11. **A project's own declaration of a library's name is deferred.** TwinCAT
    lets a project declare its own `TON` or `DELETE`, which shadows the
    library's; IronPLC keeps reporting a duplicate for now.
12. **The documentation shows less on each page.** A standard function's page
    links to the pages that say how a profile changes the functions, rather
    than showing each declaration; an overlay on the docs pages may come
    later.
13. **The filter is named "base set"** (ADR-0075, decision 7), and the
    `twincat` base set replaces `Tc2_BuiltIns` (ADR-0075, decision 8).

Answered by the maintainer on 2026-12-20, in review of the implementation
plan:

14. **Base sets get a crate of their own**, `ironplc-base-sets`, which the
    analyzer depends on, so that the analyzer can check each base set's keep
    list against its tables.
15. **The `codesys` base set exists before CODESYS is researched.** It holds
    what the `codesys` dialect preset gives today (every Edition 2 name, with
    `CONCAT` and the comparisons not extensible) until fact 4 is established.
16. **`Tc2_Standard` lands before the `twincat` base set leaves out its
    members**, so that TwinCAT programs that reference it keep compiling.
17. **`stLibVersion_Tc2_Standard` is left out of the definition for now.** It
    is a global constant, which a definition cannot declare.
18. **Breaking a program to match TwinCAT is acceptable.** A member whose
    declaration matches no operation is declared with none, and using it is
    P9001, even where IronPLC compiles the program today.
19. **The `LTIME` timers are left out for now.** The definition does not
    declare `LTOF`, `LTON` or `LTP`, which count `LTIME` and for which IronPLC
    has no operation.

Answered by the maintainer on 2026-12-20, once the interface spec showed that
`Tc2_Standard`'s counters count in `WORD`:

20. **IronPLC gets a counter that counts in `WORD`**, so that `Tc2_Standard`'s
    `CTU`, `CTD` and `CTUD` run an operation rather than being declared with
    none. No name of the analyzer's tables counts in it
    ([counter-widths.md](../design/counter-widths.md)).

The maintainer also expects, in the distant future, overloads that combine
different names, such as a member that takes both an IEC and a vendor name
for one input. This decision does not provide them.

### Facts

Established by the maintainer on 2026-12-18:

* **What TwinCAT has with no library reference** (fact 3, in part). A
  project must reference a library to use its functions and function blocks:
  without `Tc2_Standard`, it has no `LEN`, `CONCAT` or `TON`.
* **A project can shadow a library's names.** Its own declaration of a name a
  library declares overrides the library's (decision 11 defers this).
* **The visibility of a nested library's items depends on configuration
  settings**: whether a project sees the items of a library that another of
  its libraries references depends on how that reference is configured.
  IronPLC activates a library definition only by a project's own reference or
  by `--library`, as it does any compatibility library.
* **`Tc2_Standard`'s strings are `STRING(255)`** (fact 2, in part).

Established by the maintainer on 2026-12-20:

* **`Tc2_Standard`'s members** (fact 2, in part). Its function blocks are
  `RS`, `SR`, `CTU`, `CTD`, `CTUD`, `TOF`, `TON`, `TP`, `LTOF`, `LTON`, `LTP`,
  `F_TRIG` and `R_TRIG`. Its functions are `CONCAT`, `DELETE`, `FIND`,
  `INSERT`, `LEFT`, `LEN`, `MID`, `REPLACE` and `RIGHT`, and their `WSTRING`
  forms `WCONCAT`, `WDELETE`, `WFIND`, `WINSERT`, `WLEFT`, `WLEN`, `WMID`,
  `WREPLACE` and `WRIGHT`. It also declares the constant
  `stLibVersion_Tc2_Standard`.

Still to establish before accepting. The session that drafted this ADR could
not open Beckhoff's or CODESYS's pages, because its network policy blocks both
hosts. The input names above come from TcUnit's source, not from Beckhoff.

1. **Does TwinCAT accept the IEC names**, as in `LEN(IN := s)`, when
   `Tc2_Standard` is referenced? This decides whether the `Tc2_Standard`
   definition rejects them. If TwinCAT accepts both, a definition needs one
   input with two names, which is the overloads the maintainer places in the
   distant future. Sources: a two-line test in TwinCAT XAE; Beckhoff's
   `Tc2_Standard` pages, which IronPLC's documentation already links (for
   `LEN`, `tcplclib_tc2_standard/74418699.html` on infosys.beckhoff.com).
2. **`Tc2_Standard`'s declarations**: for every member, its input names and
   their order, input types and return type, or its inputs and outputs.
   Source: the same pages. This is the content of `tc2-standard.md`.
3. **The rest of what TwinCAT has with no library reference**: which IEC
   names TwinCAT provides as operators, and whether it declares any of them
   differently from IEC 61131-3. Sources: the Operators section of Beckhoff's
   TwinCAT 3 PLC introduction; a TwinCAT XAE project with no references. This
   sets which names the `twincat` base set keeps (ADR-0075 fact 1).
4. **CODESYS.** What CODESYS has with no library reference, and what its
   `Standard` library declares. This decides whether the `codesys` profile
   needs its own base set and a `Standard` library definition.

### Relationship to other records

* **ADR-0036** is why C and F are out, and why a user cannot supply a
  definition.
* **ADR-0038** stands. The options that select base sets compose
  freely with the others.
* **ADR-0042** stands, with its "Rejected: manifest-bound unnamed builtins"
  revisited for vendor libraries of standard operations. The shape it
  rejected, an operation that a library's file binds, is what this decision
  adopts, with both of its objections met: no file outside the compiler
  decides what it emits, because definitions are bundled into the compiler,
  and no declaration can disagree with its operation, because each entry is
  checked against it before use. Rule 1 holds for names a vendor has in a
  library: they ship in a library, activated as one, which is a definition
  rather than ST when its members are standard operations. Names a vendor has
  with no library reference, such as TwinCAT's `BOOL_TO_STRING`, ship in that
  vendor's base set as ST, under rules 2 and 3, rather than in an implicitly
  activated library. Rules 2 and 3 hold for ST compatibility
  libraries, and the `__` intrinsics stay.
* **ADR-0049** stands. A policy applies to an operation whichever declaration
  names it, and a vendor's behavioral difference is a policy.
* **ADR-0070** stands. It is for references a project does not need. A
  reference to `Tc2_Standard` is satisfied by IronPLC's bundled definition.
* **ADR-0075** selects the base set by profile, and is why entries
  have no conditions.
* **compatibility-libraries.md**: this decision settles the half of
  *Collision resolution / precedence* that concerns a library and the
  standard surface. Its `FLOOR` worked example was never a collision with a
  built-in, because IronPLC declares no `FLOOR`.
* **tcunit-support.md** lists `Tc2_Standard` among TcUnit's references, which
  this decision satisfies.

### Postscript (2026-12-25)

Fact 3 found that TwinCAT declares `TRUNC` and `EXPT` differently from IEC
61131-3, the case the *Bad* point under the decision's consequences
anticipated. [ADR-0078](0078-a-base-set-declares-a-kept-name-its-target-declares-differently-with-an-entry.md)
decides how a base set declares such a name: a function entry in a library
definition's format, in the base set's file. The rest of this decision holds.
