# A Compilation Selects Its Standard Library Explicitly

status: proposed
date: 2026-12-15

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
caller ignore it with `--ignore-library Tc2_Standard`, as AstroBROT does to
use IronPLC's own `TON`. That ADR names the risk: a name the ignored library
would have declared may resolve to a declaration IronPLC has, which may not
behave as the real library's would. TcUnit's string calls are the other half
of that risk: they resolve to IronPLC's declarations and fail to bind.

In TwinCAT, `Tc2_Standard` holds the standard functions and function blocks:
the string functions above, and the timers, edge triggers, counters and
bistables (`TON`, `F_TRIG`, `CTU`, `RS` and the rest). Other members of IEC
61131-3's standard surface, such as `ABS` and the conversions, are TwinCAT
operators that need no library
([tc2-builtins.md](../design/library-interfaces/tc2-builtins.md)). So the
standard names a TwinCAT program sees, and their declarations, are TwinCAT's,
not IEC 61131-3's. Fact 5 below is the exact split.

IronPLC's standard functions and function blocks are Rust tables in the
analyzer, about 2,700 lines in four files with their tests. They declare IEC
61131-3's names, and no other set can be declared. The recorded decisions
leave no place for a vendor's set:

* The standard surface belongs to the compiler. It exists in every
  compilation with no activation step, and IronPLC does not ship it as an ST
  library ([ADR-0042](0042-library-functions-over-compiler-intrinsics.md),
  "Library functions for everything").
* A library's declarations are ordinary source (REQ-CL-analyzer-007). A
  library that declares `LEN` is P4016 today, and one that declares `TON` is
  P4015, as a user's declaration would be. A library body that wraps the
  built-in, `LEN := LEN(STR);`, would call itself once the library's `LEN`
  took the name.
* A collision between a library and the standard surface is deferred
  ([compatibility-libraries.md](../design/compatibility-libraries.md),
  *Future Goals*). So is a name for the POUs IronPLC provides itself, which
  would let `Tc2_Standard.TON` resolve.
* A dialect is syntax, and it never activates a library
  (REQ-CL-analyzer-006; the [glossary](../steering/glossary.md)).

Two TwinCAT properties of `Tc2_Standard`'s members are already modelled, on
other axes:

* The `codesys` and `twincat` dialects leave `--allow-extensible-concat` off,
  so `CONCAT` takes two inputs (REQ-CB-analyzer-056). They are named `IN1`
  and `IN2`, a combination no toolchain declares: TwinCAT names them `STR1`
  and `STR2`.
* What `F_TRIG` does on its first call is a behavior policy, and those
  dialects' presets select it
  ([ADR-0049](0049-behavior-policies-selected-at-compile-time.md)).

How does a compilation get a vendor's declarations of the standard functions
and function blocks, when the vendor provides them under its own names?

## Decision Drivers

* **The real target's declarations**
  ([ADR-0036](0036-no-ironplc-dialect.md)). A TwinCAT program that names
  `Tc2_Standard`'s inputs compiles. IronPLC accepts no mixture of names that
  no target declares.
* **The standard surface is always there** (ADR-0042). Some declaration of
  each standard name exists in every compilation with no activation step.
* **Code emission stays compiler-owned** (ADR-0042, "Rejected:
  manifest-bound unnamed builtins"). Nothing a user supplies decides which
  built-in operation a call runs, and nothing lets a declaration disagree with
  its operation.
* **One declaration per name in a compilation.** A name never has two
  declarations that a precedence rule must choose between, and nothing calls
  itself through a wrapper.
* **A choice that changes what a standard name means is explicit.** The user
  makes it, as they choose the dialect. IronPLC does not infer it from the
  source or from a project file (REQ-CL-sources-005).
* **Existing programs keep what they get** unless their user opts in.
* **Dialect, behavior policies and libraries stay independent axes** (the
  glossary; [ADR-0038](0038-no-restrictions-on-flag-combinations.md)).
* **One mechanism for every vendor** whose standard declarations differ from
  IEC's, such as CODESYS's `Standard` library (fact 3), and adding one should
  not need Rust.

## Considered Options

The maintainer put the first four. The others came up while weighing them.

* **A** — A bundled `Tc2_Standard` library wins over the built-ins for the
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
  renames the built-ins' inputs. A check holds each renamed declaration to
  the built-in it renames.
* **H** — An explicit option selects a standard library, whose declarations
  replace the IEC declarations of the members it lists, in Rust tables.
* **I** — An explicit option selects a standard library, which is a complete
  definition, bundled as data, of every standard function and function block.

## Decision Outcome

Proposed option: **I — an explicit option selects a standard library, which
is a complete definition bundled as data**. It gives TwinCAT's declarations
to the programs whose user asks for them, keeps one compiler-checked
declaration per name, leaves every program that compiles today unchanged, and
makes a vendor's standard library a file rather than code. The maintainer
chose I over H (see *Decisions*).

* **Every compilation selects one standard library.** A *standard library* is
  a definition that specifies every standard function and function block of a
  compilation: each one's name, inputs, outputs or return type, and the
  operation it runs. `--standard-library` selects one by name: `iec61131-3`,
  the default, or `Tc2_Standard`. Exactly one is selected, so ADR-0042's
  premise holds: each standard name has a declaration with no activation step.
* **Only the user selects it.** No dialect preset sets it, and discovering a
  project file does not set it. The CLI, the language server, the MCP server
  and the playground each take it as they take the dialect.
* **A definition is complete.** The analyzer builds the standard functions and
  function blocks from the selected definition alone. Nothing falls back to
  another definition, and a name the definition does not list does not exist
  in that compilation. IEC 61131-3's is a definition too: the Rust tables
  become the `iec61131-3` definition, which declares exactly what they
  declare.
* **A definition specifies all of its library's items.** The `Tc2_Standard`
  definition specifies every standard function and function block a TwinCAT
  program has: `Tc2_Standard`'s members with `Tc2_Standard`'s declarations,
  and the IEC-named functions TwinCAT provides as operators with TwinCAT's
  declarations. An item IronPLC has no operation for is declared without
  one, and using it is an error, P9001 for a function block and a new P9004
  for a function, rather than a name that silently does not exist.
* **What stays in code.** The `__` intrinsics, the function-like operators of
  the dialect axis (`SIZEOF`, ADR-0042 rule 4) and the elementary types are
  the same under every standard library, and stay where they are.
* **Definitions are bundled, never supplied.** A definition is a file in the
  analyzer's source tree, embedded in the compiler when it is built. The user
  chooses among the bundled definitions and cannot supply one, because each
  definition is a real target's (ADR-0036).
* **A definition names operations; the compiler owns them.** Each entry names
  one of the compiler's operations, such as `LEN` or the `TON` block, with its
  parameters, such as a conversion's types. Loading a definition checks every
  entry against its operation: the number of inputs, their order, the types
  the operation accepts, and a function block's fields. A definition that
  fails the check does not load, and a test loads every bundled definition.
  So no entry can disagree with the operation it runs, which is what ADR-0042
  required of a binding.
* **Dialect options still apply.** An entry may depend on a dialect option.
  `CTU_INT` exists only with `--allow-int-counter-names`, and IEC's `CONCAT`
  is extensible only with `--allow-extensible-concat`; the `iec61131-3`
  definition says so. `Tc2_Standard`'s `CONCAT` has two inputs under every
  dialect. `F_TRIG`'s first call stays a behavior policy.
* **Libraries are additive.** A compatibility library never replaces a member
  of the selected standard library. A library that declares one is a
  duplicate, as REQ-CL-analyzer-007 already makes it. This settles the half of
  the deferred precedence question that is about a library and the standard
  surface. A collision between two libraries stays deferred.
* **The selection is independent of references.** A reference never selects a
  standard library. With `Tc2_Standard` selected, a reference to
  `Tc2_Standard`, from a project file or from `--library`, is satisfied and
  activates nothing. With another standard library selected, the reference is
  P6011 as today, and its message names the option that selects it;
  `--ignore-library Tc2_Standard` still ignores it (ADR-0070).
* **The prefix resolves.** With `Tc2_Standard` selected, `Tc2_Standard.TON`
  names `TON` (REQ-CL-analyzer-008) and `Tc2_Standard.LEN(STR := s)` calls
  `LEN` (REQ-CL-analyzer-011).
* **A vendor definition records its provenance.** Like a library manifest
  (REQ-CL-sources-007), a definition lists the public references it was
  authored from. `Tc2_Standard`'s is authored clean-room under Tier B, from a
  committed interface spec, `specs/design/library-interfaces/tc2-standard.md`.

[standard-library-selection.md](../design/standard-library-selection.md)
specifies the option, the definition format, the requirements and the
problem code.

### Consequences

* Good, because TcUnit's 37 P4023, and its P6011 for `Tc2_Standard`, go away
  once its user selects `Tc2_Standard`. TcUnit's source does not change.
* Good, because nothing that compiles today changes. The `iec61131-3`
  definition declares what the tables declare, and it is the default under
  every dialect. A reference to `Tc2_Standard` is P6011 as before unless its
  user selects `Tc2_Standard`.
* Good, because each standard name has one declaration per compilation. There
  is no wrapper body, no `__` alias per member, and no precedence rule.
* Good, because emission stays safe: every operation is the compiler's, every
  entry is checked against its operation before it is used, and no user can
  supply a definition.
* Good, because a vendor's standard library is a data file with its
  references, reviewable without compiler expertise, where ADR-0042 noted that
  compiler tables carry no provenance. CODESYS's `Standard` library, if fact 3
  shows it differs from IEC's, is one more file.
* Good, because the risk ADR-0070 accepts for `Tc2_Standard` (a name resolving
  to IronPLC's declaration where TwinCAT's differs) is gone for a user who
  selects `Tc2_Standard`.
* Neutral, because a compatibility library still cannot redeclare a standard
  name. That was already true (REQ-CL-analyzer-007). This decision makes it
  the rule rather than a deferred question.
* Bad, because moving the tables into a definition is a large change. The
  format has to express everything the tables do: `ANY_*` inputs and results,
  extensible inputs, function blocks' fields, and entries that depend on a
  dialect option. The Rust type checker no longer checks the declarations; the
  load-time check and its test do.
* Bad, because the `Tc2_Standard` definition has to specify TwinCAT's whole
  standard surface, operators included, before it ships. Fact 5 is a
  prerequisite, and authoring it clean-room is a large task.
* Bad, because a TwinCAT project no longer compiles with only
  `--dialect twincat`. Its user also passes `--standard-library
  Tc2_Standard`. This departs from the compatibility-libraries goal that a
  genuine TwinCAT project "drops in unchanged" and its libraries "light up"
  from its own references. P6011's message names the option, which limits the
  cost.
* Bad, because a TwinCAT user sets two options that both concern TwinCAT's
  runtime: the dialect, for `CONCAT`'s input count under IEC's definition and
  for the policies, and the standard library.
* Bad, because a vendor's standard library may declare names IEC 61131-3 does
  not, and those then arrive in a compiler-bundled definition rather than a
  compatibility library. This narrows ADR-0042 rule 1 (see *Relationship to
  other records*).
* Bad, because every surface that takes compiler options takes one more.

### Confirmation

* `standard-library-selection.md`'s requirements are wired to conformance
  tests in their owning crates. The change that does it flips this ADR to
  `accepted`.
* The change that introduces the `iec61131-3` definition leaves every existing
  analyzer, codegen and end-to-end test unchanged.
* A test loads every bundled definition, so a definition that does not fit
  its operations fails the build's tests.
* `ironplcc check --dialect twincat --standard-library Tc2_Standard` on
  TcUnit 1.3.1 reports no P4023 and no P6011 for `Tc2_Standard`.
* Review confirms that no compatibility library under
  `compiler/sources/resources/libs/` declares a name of a standard library,
  and that no definition is read from outside the compiler at run time.

## Pros and Cons of the Options

### A — A bundled library wins for the project that activates it

* Good, because it uses the library mechanism as it stands: the project's own
  reference activates `Tc2_Standard`.
* Good, because nothing that compiles today changes, since every reference to
  `Tc2_Standard` is P6011 now.
* Bad, because a library becomes special: its declaration replaces the
  compiler's, where REQ-CL-analyzer-007 makes it a duplicate.
* Bad, because the library's bodies cannot call the built-in by its name.
  Each member needs a `__` alias of its operation (`LEN := __LEN(STR);`),
  about twenty in all. ADR-0042 rule 3 admits `__` names only for
  capabilities IEC 61131-3 source cannot express.
* Bad, because the timers and counters would become library function blocks,
  with bodies of their own, in place of the standard blocks lowering knows.
* Bad, because a reference changes what a standard name means, implicitly.
  Activation is compilation-wide (a `Project` holds one list of activated
  libraries), so it changes every file in the compilation, not only those of
  the project that references it.

### B — The dialect chooses the declarations

* Good, because a TwinCAT user passes nothing new. REQ-CB-analyzer-056 is a
  precedent.
* Bad, because a dialect is syntax (the glossary), and these declarations are
  the vendor's library. REQ-CL-analyzer-006 keeps the two apart.
* Bad, because it changes what existing `--dialect twincat` programs get. A
  named call with IEC names, such as `LEN(IN := s)`, becomes P4023.

### C — Accept both sets of names

* Good, because nothing that compiles today changes, and nothing new is
  passed.
* Bad, because it accepts combinations no target declares, such as
  `CONCAT(IN1 := a, STR2 := b)`, which ADR-0036 forbids, unless fact 1a shows
  that TwinCAT accepts both sets.

### D — The full collision and precedence mechanism now

* Good, because it settles the deferred question for every library at once.
* Bad, because its first rule is A, with A's problems. The rest (precedence
  by reference order, qualifiers that pin a library, a diagnostic on real
  ambiguity) is design that no current program needs.
* Bad, because it delays TcUnit for that design.

### E — A behavior policy selects the declarations

* Good, because policies already compose with dialect presets, and each has a
  flag.
* Bad, because a policy is "one semantic of a standard operation", encoded in
  the bytecode (ADR-0049, rules 1 and 3). Input names are not a semantic and
  never reach the bytecode, so this would extend ADR-0049.
* Bad, because the `twincat` preset would select it, which is B with B's
  change to existing programs. Without a preset, it is H or I under another
  name.

### F — A user-supplied configuration renames or adds input names

* Good, because it serves any vendor with no compiler change.
* Bad, because a user could configure names no target declares, which
  ADR-0036 forbids. The program would then compile only with that
  configuration.
* Bad, because a user-supplied file would decide which operation a call runs,
  which ADR-0042 rejected.

### G — A bundled overlay activated by the reference

* Good, because the project's own reference turns it on, as the
  compatibility-libraries goal wants.
* Good, because the check keeps emission as safe as a compiler table.
* Bad, because a reference changes what a standard name means, implicitly and
  compilation-wide, as in A.
* Bad, because a data file that changes the declarations of standard names is
  a new kind of library, with rules of its own.

### H — An explicit option overlays some declarations, in Rust tables

* Good, because it is a small change: the tables stay, and the selection
  replaces the declarations of the members `Tc2_Standard` lists, as
  `get_two_input_concat_function` replaces `CONCAT`'s today.
* Bad, because the vendor's standard library is specified only in part.
  Everything it does not list keeps IEC's declaration, so a name TwinCAT lacks
  still exists under `Tc2_Standard`.
* Bad, because each vendor's declarations are Rust, with no provenance record
  and a compiler change per vendor.

### I — An explicit option selects a complete definition, bundled as data

* Good, for the reasons in the decision outcome.
* Bad, for the costs in *Consequences*: the tables move into a format,
  `Tc2_Standard` must be specified whole, and TwinCAT users pass one more
  option.

## More Information

### Decisions

Answered by the maintainer on 2026-12-15:

1. **Only an explicit option selects a standard library.** Without it, a
   compilation uses IEC 61131-3's. No dialect preset and no project discovery
   selects one.
2. **Selecting a standard library selects all of its items, and a definition
   specifies all of them.** The standard library is defined entirely by a
   definition file, and the code builds the standard declarations from
   whatever the selected definition specifies. This is option I rather than
   H.
3. **`CONCAT`'s input count and `F_TRIG`'s first call stay on the dialect
   axis** for now.
4. **Selecting a standard library is independent of a project's reference to
   that library.** `--standard-library Tc2_Standard` with no reference gives
   `Tc2_Standard`'s declarations.

The maintainer also expects, in the distant future, overloads that combine
different names, such as a member that takes both an IEC and a vendor name
for one input. This decision does not provide them.

### Facts to establish before accepting

The session that drafted this ADR could not open Beckhoff's or CODESYS's
pages, because its network policy blocks both hosts. The input names above
come from TcUnit's source, not from Beckhoff. Each fact is to be checked
against the vendor's documentation, or against the toolchain, before this ADR
moves to `accepted`.

1. **a.** Does TwinCAT accept the IEC names, as in `LEN(IN := s)`, when
   `Tc2_Standard` is referenced? This decides whether the `Tc2_Standard`
   definition rejects them (REQ-SLS-analyzer-011). If TwinCAT accepts both, a
   definition needs one input with two names, which is the overloads the
   maintainer places in the distant future. Sources: a two-line test in
   TwinCAT XAE; Beckhoff's `Tc2_Standard` pages, which IronPLC's documentation
   already links (for `LEN`, `tcplclib_tc2_standard/74418699.html` on
   infosys.beckhoff.com).
2. **`Tc2_Standard`'s declarations**: input names, input types, return types
   and fixed `STRING` lengths, for every member. Source: the same pages. This
   is the content of `tc2-standard.md`.
3. **CODESYS's `Standard` library.** Does it declare the same names? Source:
   CODESYS's `Standard` library pages, which IronPLC's documentation also
   links. This decides whether `--dialect codesys` needs a `Standard`
   definition.
4. **The function blocks.** The maintainer asked whether bundling
   `Tc2_Standard` forces the clash question for `TON` and the other blocks.
   This decision answers it: they are entries of the definition, and fact 2
   gives their declarations.
5. **TwinCAT's standard surface.** Every standard function and function block
   a TwinCAT program has: which `Tc2_Standard` declares, which TwinCAT
   provides as operators, which IEC names it has neither way, and which names
   `Tc2_Standard` declares that are not IEC names. Also, whether
   `Tc2_Standard` declares data types. Sources: the contents of Beckhoff's
   `Tc2_Standard` manual; the Operators section of Beckhoff's TwinCAT 3 PLC
   introduction. This sets the entries of the `Tc2_Standard` definition.

### Delivery

Per the [development process](../steering/development-standards.md#development-process),
an issue lists the pull requests:

1. The interface spec, `tc2-standard.md`, authored from facts 2 and 5 and
   merged as its own non-squashed commit before any definition cites it
   ([authoring policy](../steering/compatibility-library-authoring.md)).
2. A prefactor: the definition format, its loader and check, and the
   `iec61131-3` definition, from which the analyzer builds its standard
   functions and function blocks in place of the tables. Behaviour-preserving.
3. The option on every surface, the `Tc2_Standard` definition, the
   satisfied reference and P6011's message, the prefix, and P9004.

### Relationship to other records

* **ADR-0036** is why C and F are out, and why a user cannot supply a
  definition.
* **ADR-0038** stands. The option composes freely with dialects, flags and
  policies.
* **ADR-0042** stands, narrowed in one place. Its rejection of "Library
  functions for everything" was of an ST library, activated like a
  compatibility library. A definition is neither: it is always selected, it is
  not ST, so it can declare `ANY_*` inputs, and its operations are the
  compiler's. Its rejection of manifest-bound builtins is met by bundling
  definitions in the compiler and checking each entry against its operation.
  Its rule 1, that a vendor name is always a compatibility library's, is
  narrowed: a name that a vendor's standard library declares, and IEC 61131-3
  does not, is in that standard library's definition. It is in scope exactly
  when that standard library is selected, which is the activation promise rule
  1 protects.
* **ADR-0049** stands. A standard library is not a behavior policy (E), and
  the policies keep their presets.
* **ADR-0070** stands. A reference to `Tc2_Standard` that the selection does
  not satisfy is P6011, and `--ignore-library` ignores it, as there.
* **compatibility-libraries.md**: this decision settles the half of
  *Collision resolution / precedence* that concerns a library and the
  standard surface. Its `FLOOR` worked example was never a collision with a
  built-in, because IronPLC declares no `FLOOR`.
* **call-binding.md**: REQ-CB-analyzer-056 stays, as a condition in the
  `iec61131-3` definition.
* **tcunit-support.md** lists `Tc2_Standard` as a standard library, not a
  compatibility library.
