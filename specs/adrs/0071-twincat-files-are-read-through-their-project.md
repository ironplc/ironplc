# TwinCAT Files Are Read Through Their Project

status: accepted
date: 2026-12-12

## Context and Problem Statement

A TwinCAT PLC project is defined by its `.plcproj`: the `<Compile Include>`
items name the files that belong to the project, and the project's library
references say which libraries it uses (see
[TwinCAT Project Discovery](../design/twincat-project-discovery.md)). TwinCAT
compiles a file only because a `.plcproj` names it. A `.TcPOU` that no project
lists — one excluded from the project, or left behind by a rename — is not
compiled, and a single `.TcPOU` cannot be compiled on its own.

IronPLC read TwinCAT files three other ways:

* **Named directly.** `ironplcc check MAIN.TcPOU` read the file alone.
* **Folder fallback.** A folder with no single manifest (no `.sln` or
  `.plcproj`, or more than one) was enumerated, and every `.TcPOU`, `.TcGVL`,
  `.TcDUT` and `.TcIO` under it was read, whether or not a project listed it.
* **Language server.** Every document the editor opened or changed was added
  to the project, so a TwinCAT file outside the project was analyzed with it.

Each produces a compilation unit no TwinCAT installation builds: files without
their project's library references, or files the project does not list. The
question became concrete with task files (`.TcTTO`), which say what runs and
when: a task file read outside its project would decide what a program runs.

The question this ADR settles: **how may IronPLC read a TwinCAT file?**

## Decision Drivers

* **The same behaviour as the real tool** —
  [ADR-0036](0036-no-ironplc-dialect.md): IronPLC behaves as a real target
  does, and TwinCAT builds a file only as part of the project that lists it.
* **The manifest is authoritative** — discovery already treats a manifest as
  the record of which files belong to a project (P6012), and a file found
  beside a manifest is not one of its files unless the manifest says so.
* **Errors say what to do** — a user who names a TwinCAT file should learn how
  to check it, not see the file silently skipped.

## Considered Options

* **A** — Read a TwinCAT file only when a `.plcproj` names it.
* **B** — Keep every way of reading TwinCAT files (today).
* **C** — Read only through a project, but keep naming a single file as a
  convenience.

## Decision Outcome

Chosen option: **A — a TwinCAT file is read only when a `.plcproj` names it**,
because that is the only way TwinCAT itself builds one.

* A folder that names no single project is still enumerated, but TwinCAT files
  under it are not read.
* A TwinCAT file named directly is not read, and is reported with P6013, which
  tells the user to name the project's `.plcproj` or `.sln` instead.
* The language server does not read a TwinCAT file that the project it opened
  does not list, and reports nothing for it.
* The playground and the MCP server take source text with no project, by
  design, and are out of scope. They read TwinCAT text as before.

The project owner made this decision while designing support for TwinCAT task
files (`.TcTTO`).

### Consequences

* Good, because every TwinCAT compilation unit IronPLC builds is one TwinCAT
  builds: the files a project lists, with that project's libraries.
* Good, because a stale or excluded file is never analyzed with the project,
  even when it sits in the project's folder.
* Bad, because a quick check of one file is no longer possible from the
  command line; the user names the project instead. P6013 says so.
* Bad, because a user who opens a single TwinCAT file in the editor, with no
  project folder open, sees no diagnostics for it.

### Confirmation

* `REQ-TPD-sources-005`, `REQ-TPD-sources-006` and `REQ-TPD-cli-001` in
  [TwinCAT Project Discovery](../design/twincat-project-discovery.md) each
  have a conformance test in their owning crate.

## Pros and Cons of the Options

### A — Only through a `.plcproj`

See *Decision Outcome*.

### B — Keep every way of reading TwinCAT files

* Good, because nothing changes for existing users.
* Bad, because a single file, or a folder of files, is checked without the
  project's library references and with files the project does not list,
  which TwinCAT never does.

### C — Only through a project, except a file named directly

* Good, because a quick look at one file stays possible.
* Bad, because the file is still checked without its project's library
  references and without the declarations of the other files, so the result
  is not TwinCAT's. The documentation already advised against it for that
  reason.
