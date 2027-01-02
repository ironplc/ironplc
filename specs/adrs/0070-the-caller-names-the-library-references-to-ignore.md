# The Caller Names the Library References to Ignore

status: proposed
date: 2026-12-11
amended: 2027-01-02 (a project file\'s reference reports P6016)

> **Amended 2027-01-02.** A library that a project file references and IronPLC
> does not bundle is now P6016, a code of its own, because what the user does
> about it differs from a mistyped `--library`. Read P6011 below as P6016 where
> it speaks of a reference.

## Context and Problem Statement

A TwinCAT `.plcproj` lists the libraries the project references. IronPLC
activates the bundled compatibility library for each one, and reports P6011
for a reference it does not bundle (`REQ-CL-sources-004`). P6011 is an error:
the check fails and `compile` writes no container.

Real projects reference libraries they use nothing from, or use only names that
IronPLC already provides. [AstroBROT](https://github.com/BROTLib/AstroBROT)
references `Tc3_Module`, which it does not use, and `Tc2_Standard`, whose
function blocks it uses (such as `TON`) are ones IronPLC already provides. Each
reference fails the check, so a project that compiles in TwinCAT cannot be
checked in IronPLC at all.

When a library is not loaded, a name it would have declared does one of two
things in the program that uses it. It is reported as undeclared, which the
user sees. Or it resolves to a declaration IronPLC already has, which the user
does not see, and which may not behave as the real library's would. Whether a
reference is safe to drop therefore depends on the project, and the project
file does not say.

The question this ADR settles: **how does a project that references a library
IronPLC does not bundle get checked, when it does not need that library?**

## Decision Drivers

* **No silent change of meaning** — IronPLC should not, on its own, start
  resolving names a real library would have provided to something else.
* **Projects that compile in TwinCAT can be checked** — a reference alone should
  not make a project uncheckable when the person checking it knows the library
  is not needed.
* **Cost per library** — the answer should not need new work for every library
  some project happens to reference.
* **P6011 keeps its meaning** — problem codes keep their meaning across releases
  ([problem-code-management.md](../steering/problem-code-management.md#version-compatibility)).
* **No IronPLC dialect** — [ADR-0036](0036-no-ironplc-dialect.md): no option may
  make IronPLC accept source that no real target accepts.

## Considered Options

* **A** — Bundle an empty stub library for each library projects reference
  without using.
* **B** — Report P6011 for unbundled references only when analysis reports an
  undeclared name.
* **C** — One option that ignores every unbundled reference.
* **D** — The caller names, library by library, the references to ignore.
* **E** — Report P6011 as a warning.
* **F** — Keep P6011 an error for every unbundled reference (today).

## Decision Outcome

Proposed option: **D — the caller names the references to ignore, library by
library**, because the person checking a project is the only one who can know
whether its references are needed, and naming each library keeps the risk
visible for that library while leaving every other reference as it is today.

* `check` and `compile` take a repeatable `--ignore-library <name>`. The
  language server and the VS Code extension take the same list as a setting.
* A project-file reference to an ignored name activates nothing and reports
  nothing. Names match exactly, as library names do everywhere
  (`REQ-CL-sources-003`).
* A reference that is not ignored behaves as today, including P6011.
* A name the ignored library would have declared is reported as undeclared
  where it is used; IronPLC does not guess where it came from.
* `--library` and the implicit `Tc2_BuiltIns` are unaffected.

The behaviour is specified in
[Ignored Library References](../design/ignored-library-references.md).

The project owner first chose option A for `Tc3_Module`, and then chose D
instead once it was clear that a stub declares no names either, so it carries
the same risk as dropping the reference, and that it would decide for every
caller.

### Consequences

* Good, because a project that references libraries it does not need can be
  checked and compiled, without IronPLC bundling anything new.
* Good, because nothing changes for anyone who does not use the option: every
  unbundled reference still reports P6011.
* Good, because the caller states, per library, that the project does not need
  it, so a library they did not consider still stops the check.
* Good, because P6011 keeps its meaning: it is reported for exactly the
  references it was reported for before, less the ones the caller named.
* Neutral, because a user who ignores a library the program does need sees
  undeclared-name errors with no P6011 to explain them; the option they passed
  is the explanation.
* Bad, because a name the ignored library would have declared can still
  resolve silently to a declaration IronPLC has. The option moves that risk to
  the caller rather than removing it, and the documentation has to say so.
* Bad, because projects that need the option must be told about it: the P6011
  page and the TwinCAT how-to guide carry the instructions.

### Confirmation

* Each requirement in
  [Ignored Library References](../design/ignored-library-references.md)
  (`REQ-CL-sources-010` to `-014`, `REQ-CL-cli-001`, `REQ-CL-cli-002`) has a
  conformance test in its owning crate.
* AstroBROT checked with `--ignore-library Tc3_Module --ignore-library
  Tc2_Standard` reports no P6011, and checked without the option reports both
  P6011s as today.

## Pros and Cons of the Options

### A — Empty stub libraries

* Good, because nothing changes in the compiler: a reference resolves to a
  bundled library that declares nothing.
* Bad, because each stub needs a clean-room spec, references, documentation
  and tests under the
  [authoring policy](../steering/compatibility-library-authoring.md), for every
  library any project might reference.
* Bad, because a stub declares no names, so it has the same silent-resolution
  risk as ignoring the reference, and it takes that decision for every caller.

### B — Report P6011 only when undeclared names remain

* Good, because no option is needed, and an unbundled library that explains an
  undeclared name is still reported.
* Bad, because IronPLC cannot tell which library an undeclared name was meant
  to come from, so every unbundled reference is reported whenever any name is
  undeclared.
* Bad, because it never reports the silent case: a name that resolves to
  something IronPLC already has passes with no hint that a library was missing.
* Bad, because it depends on a list of "undeclared" problem codes that has to
  be kept complete as new ones are added.

### C — One option that ignores every unbundled reference

* Good, because it is the simplest for the user to apply.
* Bad, because it also silences libraries the program does need, which the
  caller never considered, and leaves their undeclared names unexplained.

### D — The caller names the references to ignore

See *Decision Outcome*.

### E — P6011 as a warning

* Good, because the check would continue for every project.
* Bad, because it changes P6011 for every project, including those that need
  the library.
* Bad, because IronPLC reports every diagnostic as an error and has no
  severities to express a warning.

### F — P6011 stays an error for every unbundled reference

* Good, because IronPLC never runs a project without a library it references.
* Bad, because a project that compiles in TwinCAT cannot be checked at all while
  it references a library IronPLC does not bundle, even when it uses nothing
  from it.

## More Information

### Relationship to ADR-0036 (IronPLC Does Not Define Its Own Dialect)

ADR-0036 forbids configurations that make IronPLC accept source that no real
target accepts. `--ignore-library` does not change what IronPLC accepts in a
program's source: no construct, name or rule becomes valid that was invalid. It
changes which libraries IronPLC tries to load. The project it lets through is
one TwinCAT compiles with the library installed, and a program that needs a
name from the ignored library is still rejected. So the option is consistent
with ADR-0036 and does not depart from it.
