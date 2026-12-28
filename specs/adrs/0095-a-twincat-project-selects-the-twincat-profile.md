# A TwinCAT Project Selects the TwinCAT Profile

status: accepted
date: 2026-12-28

## Context and Problem Statement

A [profile](../steering/glossary.md#profile) selects the dialect, the behavior
policies and the base set of a compilation
([ADR-0075](0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md)).
With none chosen, the profile was `iec61131-3-ed2`, whatever the compilation
read. A TwinCAT project opened in VS Code with no settings was therefore checked
as strict IEC 61131-3. AstroBROT, a public TwinCAT library, reported 22 problems
in 22 files, nearly all for comments TwinCAT accepts, and none of them was a
problem in the project.

A `.plcproj` names its product as surely as the user could: only TwinCAT reads
one, and IronPLC reads TwinCAT files only through one
([ADR-0071](0071-twincat-files-are-read-through-their-project.md)). ADR-0075 left
open whether discovering a vendor's project file selects its profile.

The question this ADR settles: **does a TwinCAT project select the `twincat`
profile, and what overrides it?**

## Decision Drivers

* **The same behaviour as the real tool**
  ([ADR-0036](0036-no-ironplc-dialect.md)): no TwinCAT installation reads a
  `.plcproj` as strict IEC 61131-3.
* **What the user chose wins**, and it is clear what was chosen for them.
* **The editor and the command line agree** about one project.
* **A project that is not TwinCAT behaves as before.**

## Considered Options

* **A** — A TwinCAT project selects `twincat` when the user names no profile.
* **B** — The editor asks whether to set the profile for the workspace.
* **C** — The default stays, and the documentation says which profile to set.

## Decision Outcome

Chosen option: **A — a TwinCAT project selects `twincat` when the user names no
profile**, because the manifest already says what the project is written for.

* **Everywhere a project is discovered.** The language server and every
  `ironplcc` command that takes `--profile` use one rule. The MCP server and the
  playground take source text with no project, so nothing changes there.
* **A profile the user names always wins**, `iec61131-3-ed2` included. So the
  `ironplc.profile` setting defaults to empty, which means automatic, as empty
  means "the profile's" for `ironplc.dialect` and `ironplc.baseSet`. A setting
  whose default was `iec61131-3-ed2` could not say that the user chose it.
* **Only a profile counts as naming a profile.** A dialect, a base set, an
  `--allow-*` flag or a policy replaces its own part of the profile selected,
  automatic or not, as ADR-0075 has it for any profile.
* **One TwinCAT project is enough.** Workspace folders, or paths on one command
  line, make one compilation with one profile. When any of them is a TwinCAT
  project, the profile is `twincat`.
* **Only a manifest that resolves counts.** A `.sln` that names no TwinCAT
  project is another product's.
* **The editor shows it.** The status bar names the active profile, and says
  when a project chose it.

The maintainer made these decisions on 2026-12-28.

### Consequences

* Good, because a TwinCAT project is checked as TwinCAT with no settings.
* Good, because the editor and a pipeline that runs `ironplcc check` with no
  profile report the same problems.
* Bad, because a TwinCAT project compiled with no `--profile` changes: its
  behavior policies and base set become TwinCAT's too. A project that uses `TON`
  without referencing `Tc2_Standard` no longer compiles, as in TwinCAT. Naming
  `--profile iec61131-3-ed2` gives the earlier result.
* Bad, because plain Structured Text files in a workspace that also holds a
  TwinCAT project are checked as TwinCAT.

### Confirmation

`REQ-TPD-sources-009`, `REQ-TPD-sources-010` and `REQ-TPD-cli-002` to
`REQ-TPD-cli-004` in
[TwinCAT Project Discovery](../design/twincat-project-discovery.md) each have a
conformance test in their owning crate.

## Pros and Cons of the Options

### A — Selected automatically

See *Decision Outcome*.

### B — Ask in the editor

* Good, because nothing changes without the user agreeing.
* Bad, because a user who dismisses the question still gets the false errors.
* Bad, because the command line has no one to ask, so it would differ.

### C — Document the setting

* Good, because nothing changes for anyone.
* Bad, because the first thing a TwinCAT user sees is errors in code that is
  correct.
