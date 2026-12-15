# A Compilation Selects Its Standard Library Explicitly

status: proposed
date: 2026-12-09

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
of that name, so the reference is P6011 (REQ-CL-sources-004). Every
compilation that references `Tc2_Standard` reports it today.

In TwinCAT, `Tc2_Standard` holds the standard functions and function blocks:
the string functions above, and the timers, edge triggers, counters and
bistables (`TON`, `F_TRIG`, `CTU`, `RS` and the rest). Other members of IEC
61131-3's standard surface, such as `ABS` and the conversions, are TwinCAT
operators that need no library
([tc2-builtins.md](../design/library-interfaces/tc2-builtins.md)). So a
TwinCAT program gets a vendor library's declarations of some standard names,
with the vendor's input names. Fact 5 below is the exact split.

The recorded decisions leave no place for that:

* The standard surface belongs to the compiler. It exists in every
  compilation with no activation step, and IronPLC does not ship it as a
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
  would let `Tc2_Standard.TON` resolve (REQ-CL-analyzer-008).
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
and function blocks, when the vendor provides them in a library under its own
names?

## Decision Drivers

* **The real target's declarations**
  ([ADR-0036](0036-no-ironplc-dialect.md)). A TwinCAT program that names
  `Tc2_Standard`'s inputs compiles. IronPLC accepts no mixture of names that
  no target declares.
* **The standard surface is always there** (ADR-0042). Whatever declares
  `LEN`, some declaration of it exists in every compilation with no
  activation step.
* **Code emission stays compiler-owned** (ADR-0042, "Rejected:
  manifest-bound unnamed builtins"). No data file decides which built-in
  operation a call runs.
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
  IEC's, such as CODESYS's `Standard` library (fact 3).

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
* **H** — An explicit option selects the compilation's standard library.

## Decision Outcome

Proposed option: **H — an explicit option selects the compilation's standard
library**. It is the only option that gives TwinCAT's declarations to the
programs whose user asks for them, keeps one compiler-owned declaration per
name, and leaves every program that compiles today unchanged.

* **Every compilation selects a standard library.** A *standard library* is
  the set of standard functions and function blocks a compilation declares
  without activating anything. `--standard-library` selects one by name:
  `iec61131-3`, the default, or `Tc2_Standard`. Exactly one is selected, so
  ADR-0042's premise holds: each standard name has a declaration with no
  activation step.
* **Only the user selects it.** No dialect preset sets it, and discovering a
  project file does not set it. The CLI, the language server, the MCP server
  and the playground each take it as they take the dialect.
* **It selects declarations, not operations.** With `Tc2_Standard` selected,
  each member `Tc2_Standard` declares has `Tc2_Standard`'s declaration: its
  input names, input types and return type. The member runs the same built-in
  operation as its IEC counterpart, so lowering, the bytecode and the VM do
  not change. If the existing operation cannot implement a member's
  declaration, that member is designed before the selection ships. No member
  falls back to its IEC declaration under `Tc2_Standard`.
* **The declarations are compiler-owned.** They are tables in the analyzer,
  beside the IEC ones. They replace the IEC declarations in the function and
  function block environments, as `get_two_input_concat_function` already
  replaces `CONCAT`'s (REQ-CB-analyzer-056). Their content is authored
  clean-room, under Tier B, from a committed interface spec,
  `specs/design/library-interfaces/tc2-standard.md`. That spec carries the
  provenance a compiler table otherwise lacks.
* **Names outside `Tc2_Standard` keep their IEC declarations.** `ABS`, the
  conversions and the other names TwinCAT provides as operators are not
  affected. Removing names TwinCAT lacks is not part of this decision.
* **Libraries are additive.** A compatibility library never replaces a member
  of the selected standard library. A library that declares one is a
  duplicate, as REQ-CL-analyzer-007 already makes it. This settles the half of
  the deferred precedence question that is about a library and the standard
  surface. A collision between two libraries stays deferred.
* **A reference to the standard library is a check.** With `Tc2_Standard`
  selected, a reference to `Tc2_Standard`, from a project file or from
  `--library`, is satisfied and activates nothing. With another standard
  library selected, it is a new error, P6013, in place of P6011. Its help
  names the option.
* **The prefix resolves.** With `Tc2_Standard` selected, `Tc2_Standard.TON`
  names `TON` (REQ-CL-analyzer-008).
* **The dialect and the policies stay where they are.**
  `--allow-extensible-concat` and `--policy-f-trig-first-call` keep their
  dialect presets. Under `Tc2_Standard`, `CONCAT` has `Tc2_Standard`'s
  declaration whatever `--allow-extensible-concat` says, because an
  extensible `CONCAT` is IEC's declaration. A TwinCAT program is compiled
  with `--dialect twincat --standard-library Tc2_Standard`.

[standard-library-selection.md](../design/standard-library-selection.md)
specifies the option, its requirements and the problem code.

### Consequences

* Good, because TcUnit's 37 P4023, and its P6011 for `Tc2_Standard`, go away
  once its user selects `Tc2_Standard`. TcUnit's source does not change.
* Good, because nothing that compiles today changes. No surface passes the
  option today, and the default is `iec61131-3` under every dialect. The only
  programs whose result changes are those that reference `Tc2_Standard`:
  their P6011 becomes P6013, which says how to fix it. Both are errors.
* Good, because each standard name has one declaration per compilation.
  There is no wrapper body, no `__` alias per member, and no precedence rule.
* Good, because code emission stays compiler-owned. A selected declaration
  names its operation in a compiler table, as the IEC declaration does, and a
  conformance test holds it to that operation's inputs.
* Good, because CODESYS's `Standard` library, if fact 3 shows its
  declarations differ from IEC's too, is one more value of the same option.
* Neutral, because a compatibility library still cannot redeclare a standard
  name. That was already true (REQ-CL-analyzer-007). This decision makes it
  the rule rather than a deferred question.
* Bad, because a TwinCAT project no longer compiles with only
  `--dialect twincat`. Its user also passes `--standard-library
  Tc2_Standard`. This departs from the compatibility-libraries goal that a
  genuine TwinCAT project "drops in unchanged" and its libraries "light up"
  from its own references. P6013 names the option, which limits the cost.
* Bad, because the compiler gains a second, vendor-specific declaration of
  standard names. ADR-0042's consequence that the out-of-the-box surface
  "stays exactly the IEC 61131-3 standard" holds for the default only.
* Bad, because a TwinCAT user sets two options that both concern TwinCAT's
  runtime: the dialect, for `CONCAT`'s input count and the policies, and the
  standard library. Moving the first under the second would change what
  `--dialect twincat` alone gives today, so this decision does not.
* Bad, because every surface that takes compiler options takes one more.

### Confirmation

* `standard-library-selection.md`'s requirements are wired to conformance
  tests in their owning crates. The change that does it flips this ADR to
  `accepted`.
* A test over the `Tc2_Standard` tables shows that each declaration names the
  operation of the IEC declaration it replaces, with the same number of
  inputs, in the same order, of types that operation accepts.
* `ironplcc check --dialect twincat --standard-library Tc2_Standard` on
  TcUnit 1.3.1 reports no P4023 and no P6011 for `Tc2_Standard`.
* Review confirms that no library under `compiler/sources/resources/libs/`
  declares a name of a standard library.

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
* Bad, because a bare file under `--dialect twincat` gets `Tc2_Standard`'s
  names whether or not TwinCAT gives them without a reference (fact 1b).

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
  change to existing programs. Without a preset, it is H under another name.

### F — A user-supplied configuration renames or adds input names

* Good, because it serves any vendor with no compiler change.
* Bad, because a user could configure names no target declares, which
  ADR-0036 forbids. The program would then compile only with that
  configuration.

### G — A bundled overlay activated by the reference

* Good, because the project's own reference turns it on, as the
  compatibility-libraries goal wants.
* Good, because the check keeps emission as safe as a compiler table.
* Bad, because a reference changes what a standard name means, implicitly and
  compilation-wide, as in A.
* Bad, because keying on the reference is right only if TwinCAT rejects
  `Tc2_Standard`'s names without it (fact 1b).
* Bad, because a data file that changes the declarations of standard names
  is a new kind of library, with rules of its own.

### H — An explicit option selects the standard library

* Good, for the reasons in the decision outcome.
* Bad, for the costs in *Consequences*: TwinCAT users pass one more option,
  and the compiler holds a second declaration of some standard names.

## More Information

### Questions for the person who decides

This draft takes the recommendation on each question. Each stays open until a
person confirms it.

1. **Explicit only.** Neither a dialect preset nor project discovery selects a
   standard library. Recommended, because the dialect is already explicit:
   discovering a `.plcproj` does not select `twincat`, so a TwinCAT user
   already passes one option.
2. **Scope.** The `Tc2_Standard` selection replaces only the declarations of
   the members `Tc2_Standard` declares. It does not remove IEC names TwinCAT
   lacks, or model differences in TwinCAT's operators. Recommended, because
   TcUnit needs only the members, and the rest needs fact 5 first.
3. **`CONCAT`'s input count and `F_TRIG`'s first call stay on the dialect
   axis.** Moving REQ-CB-analyzer-056 and the `F_TRIG` policy under the
   selection would change what `--dialect twincat` alone gives today.
   Recommended to leave them, and to record here that both are properties of
   `Tc2_Standard`.
4. **Selected but not referenced is allowed.** `--standard-library
   Tc2_Standard` with no reference to `Tc2_Standard` gives `Tc2_Standard`'s
   declarations. Recommended, because the explicit choice wins. Revisit if
   fact 1b shows that TwinCAT rejects `Tc2_Standard`'s names without the
   reference.

### Facts to establish before accepting

The session that drafted this ADR could not open Beckhoff's or CODESYS's
pages, because its network policy blocks both hosts. The input names above
come from TcUnit's source, not from Beckhoff. Each fact is to be checked
against the vendor's documentation, or against the toolchain, before this ADR
moves to `accepted`.

1. **a.** Does TwinCAT accept the IEC names, as in `LEN(IN := s)`, when
   `Tc2_Standard` is referenced? This decides whether the selection rejects
   them (REQ-SLS-analyzer-003). **b.** Does TwinCAT resolve `LEN` when nothing
   references `Tc2_Standard`, and with which input names? This decides
   question 4. Sources: a two-line test in TwinCAT XAE; Beckhoff's
   `Tc2_Standard` pages, which IronPLC's documentation already links (for
   `LEN`, `tcplclib_tc2_standard/74418699.html` on infosys.beckhoff.com).
2. **`Tc2_Standard`'s declarations**: input names, input types, return types
   and fixed `STRING` lengths, for every member. Source: the same pages. This
   is the content of `tc2-standard.md`.
3. **CODESYS's `Standard` library.** Does it declare the same names? Source:
   CODESYS's `Standard` library pages, which IronPLC's documentation also
   links. This decides whether `--dialect codesys` needs a `Standard` value.
4. **The function blocks.** The maintainer asked whether bundling
   `Tc2_Standard` forces the clash question for `TON` and the other blocks.
   This decision answers it: they are members of the selection, and fact 2
   gives their declarations.
5. **The members.** Which names of IEC 61131-3's standard surface
   `Tc2_Standard` declares, which TwinCAT provides as operators, and which it
   has neither way. Also, whether `Tc2_Standard` declares names that are not
   IEC names. Sources: the contents of Beckhoff's `Tc2_Standard` manual; the
   Operators section of Beckhoff's TwinCAT 3 PLC introduction. This sets the
   members of the selection. A member that is not an IEC name is a vendor
   name, which ADR-0042 rule 1 governs. How such a member ships beside the
   selection is decided when a program needs one.

### Delivery

Per the [development process](../steering/development-standards.md#development-process),
an issue lists the pull requests:

1. The interface spec, `tc2-standard.md`, authored from facts 2 and 5 and
   merged as its own non-squashed commit before any table cites it
   ([authoring policy](../steering/compatibility-library-authoring.md)).
2. A prefactor that builds the function and function block environments'
   standard declarations from one place, keyed on the standard library, with
   `iec61131-3` the only one.
3. The option on every surface, the `Tc2_Standard` declarations, the check on
   references, and P6013.

### Relationship to other records

* **ADR-0036** is why C and F are out, and why P6013 carries help.
* **ADR-0038** stands. The option composes freely with dialects, flags and
  policies.
* **ADR-0042** stands. Its rules govern names; this decision adds a second
  compiler-owned declaration of some standard names. Its rejection of
  "Library functions for everything" is why a standard library is selected
  rather than activated.
* **ADR-0049** stands. A standard library is not a behavior policy (E), and
  the policies keep their presets.
* **compatibility-libraries.md**: this decision settles the half of
  *Collision resolution / precedence* that concerns a library and the
  standard surface. Its `FLOOR` worked example was never a collision with a
  built-in, because IronPLC declares no `FLOOR`.
* **call-binding.md**: REQ-CB-analyzer-056 stays. Under `Tc2_Standard`,
  `CONCAT` has `Tc2_Standard`'s declaration instead.
* **tcunit-support.md** lists `Tc2_Standard` as a new compatibility library.
  Under this decision it is a standard library instead.
