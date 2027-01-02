# A Project's Options Are in a File Every Tool Reads

status: accepted
date: 2027-01-01

## Context and Problem Statement

IronPLC compiles a vendor's program with no change to it. The options that make
that work, such as the [profile](../steering/glossary.md#profile), were given in
two places that did not know of each other:

* **`ironplcc`** took them on the command line.
* **The VS Code extension** took them as settings, and passed them to the
  language server only. The build task and the debugger run `ironplcc`, and
  passed it none of them.

So one project could be clean in the editor and fail to build there, or the
reverse. And with no option given anywhere, a TwinCAT project was read as strict
IEC 61131-3. AstroBROT, a public TwinCAT library, reported 22 problems in 22
files that are not problems in the project.

The question this ADR settles: **where are a project's options, and how does a
project get the right ones without the user finding them?**

## Decision Drivers

* **A vendor's program compiles with no change**, and with as little to learn
  first as possible.
* **Checking and compiling a project give the same result**, in the editor, on
  the command line and in a pipeline.
* **The same behaviour as the real tool**
  ([ADR-0036](0036-no-ironplc-dialect.md)): no TwinCAT installation reads a
  `.plcproj` as strict IEC 61131-3.
* **What the user chose wins**, and it is clear what was chosen for them.

## Considered Options

* **A** — A file of IronPLC's own, `ironplc.toml`, that every tool reads. The
  editor writes it when it opens a project of a known type.
* **B** — The same file, written only when the user asks.
* **C** — Write VS Code's own `.vscode/settings.json`.
* **D** — No file. Each tool detects the project type, and the extension passes
  its settings to the build task and the debugger too.

## Decision Outcome

Chosen option: **A — a file every tool reads, which the editor writes when it
opens a project**.

* **The file holds every option that decides what a program means.** The VS Code
  settings `ironplc.profile`, `ironplc.dialect`, `ironplc.baseSet` and
  `ironplc.ignoredLibraries` are removed. Settings that say how the editor runs
  the tools, such as `ironplc.path`, stay.
* **Opening a TwinCAT project writes the file** beside its manifest, with the
  `twincat` profile. An existing file is never changed.
* **Detection stays underneath.** A TwinCAT project with no file still gets the
  `twincat` profile, so a fresh clone, a read-only folder and a pipeline that
  never opened an editor give the same result as the file would.
* **The command line wins over the file, and the file over detection.** Each
  option replaces only its own part, as
  [ADR-0075](0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md)
  has it.
* **One compilation has one configuration.** One TwinCAT project among the
  folders or paths selects `twincat` for all of them. Two files that disagree
  are an error.
* **`ironplcc` writes nothing** but the output it is asked for.

The maintainer made these decisions between 2026-12-28 and 2027-01-01.

### Consequences

* Good, because a project gives one result wherever it is checked or compiled.
* Good, because the choice is visible in the project, and can be committed and
  reviewed.
* Bad, because opening a vendor's project adds a file to it. It changes none of
  the vendor's files, but version control shows it until it is committed or
  ignored.
* Bad, because a user who had the removed settings must write them in the file.
* Bad, because a TwinCAT project compiled with no `--profile` changes: its
  behavior policies and base set become TwinCAT's too. A project that uses `TON`
  without referencing `Tc2_Standard` no longer compiles, as in TwinCAT.

### Confirmation

Each `REQ-PC-*` requirement of
[Project Configuration](../design/project-configuration.md), and each
requirement under *Selecting the Profile* in
[TwinCAT Project Discovery](../design/twincat-project-discovery.md), has a
conformance test in its owning crate.

## Pros and Cons of the Options

### A — A file every tool reads, written on open

See *Decision Outcome*.

### B — The same file, written when the user asks

* Good, because looking at a project leaves it untouched.
* Bad, because the user does not see what was chosen, or where to change it,
  until they know to ask.

### C — VS Code's settings file

* Good, because VS Code users know it.
* Bad, because `ironplcc` in a pipeline would not read it, or would depend on one
  editor's format.

### D — Detection and settings, with no file

* Good, because nothing is written.
* Bad, because a user's setting is the editor's alone, so a pipeline must repeat
  it and can disagree.
