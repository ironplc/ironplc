# Design: TwinCAT Project Discovery

status: implemented
date: 2026-12-10

## Overview

A TwinCAT project is a chain of manifests, each naming the next by a relative,
Windows-style path:

- a `.sln` names its `.tsproj` files, or its `.tspproj` files (a *standalone
  PLC project*, whose content has the same shape);
- a `.tsproj` names its `.plcproj` files through `PrjFilePath`, or names an
  `.xti` file that does (a PLC project saved as an *independent project file*);
- a `.plcproj` names its source files through `<Compile Include>`.

This document covers how IronPLC resolves those declared paths to files on disk,
that a TwinCAT file is read only through a `.plcproj` that names it, and that a
TwinCAT project selects the `twincat` profile when the user names none.
It does not cover which manifest a directory names, or the library references a
`.plcproj` declares (see [Compatibility Libraries](compatibility-libraries.md)).

> **Requirement markers.** This document carries `REQ-TPD-*` requirement markers
> (area `TPD` = TwinCAT project discovery). The `sources` crate owns most of
> them and the CLI crate, which holds the language server, owns
> `REQ-TPD-cli-*`. Each lists this document in its `build.rs` and carries the
> matching `#[spec_test]` conformance tests.

## Problem

TwinCAT runs only on Windows, where the filesystem ignores case. A manifest
whose declared path differs from the file on disk only by case works there, and
nothing in TwinCAT reports it. The same project fails on a case-sensitive
filesystem, the default on Linux:

```text
AstroBROT.plcproj:  <Compile Include="POUs\FUNCTION_BLOCKS\FB_EQ2HOR.TcPOU">
on disk:            POUs/FUNCTION_BLOCKS/FB_Eq2Hor.TcPOU
```

Strictly, the manifest is wrong and the fix belongs upstream. But every TwinCAT
project can drift this way without its authors ever seeing it, so refusing such
projects means refusing projects that work for every TwinCAT user.

## Design

A declared path is resolved the way the filesystem TwinCAT runs on resolves it:
ignoring case. The rule applies to TwinCAT manifests only, because it is a
property of where those manifests are written. It does not depend on `--dialect`,
which selects language behaviour, not a project format. Source files that are not
named by a manifest are unaffected.

- **REQ-TPD-sources-001** A path declared in a TwinCAT manifest is first resolved
  exactly as written, after normalizing `\` separators to `/`. When that path
  exists, it is used.
- **REQ-TPD-sources-002** When the exact path does not exist, each component of
  the declared path, directories included, is matched against the directory
  entries on disk ignoring case. A component that exists exactly as written is
  used as written; otherwise the single entry that matches ignoring case is
  used, under its on-disk name.
- **REQ-TPD-sources-003** When a component matches more than one entry ignoring
  case and none exactly, the declared path is ambiguous and is reported as an
  error naming the candidates: P6004 for a `<Compile Include>`, P6012 for a
  `.sln` or `.tsproj` reference. Two such entries cannot exist side by side on
  Windows, so TwinCAT itself never sees this layout and IronPLC does not guess.
- **REQ-TPD-sources-004** The same resolution applies to every declared path in
  the chain: a `.sln`'s `.tsproj` references, a `.tsproj`'s `PrjFilePath`
  references, and a `.plcproj`'s `<Compile Include>` references.
- **REQ-TPD-sources-007** A `<Project File="Name.xti"/>` element directly under
  a `.tsproj`'s `<Plc>` element names a PLC project saved as an independent
  project file. The `.xti` is resolved in the `_Config/PLC/` folder beside the
  `.tsproj`, and the `.plcproj` its `PrjFilePath` names is resolved against the
  `.xti`'s own folder, by the same resolution as every other declared path. An
  `.xti` that cannot be read is reported as P6012.
- **REQ-TPD-sources-008** A `..` component in a declared path is resolved
  against the component before it, from the text of the path, as Windows
  resolves it, rather than by following the filesystem. The path IronPLC reads
  and reports holds no `..` that an earlier component absorbs, so a file an
  `.xti` names through `..\..\` is reported at the path it has beside the
  `.tsproj`.
- **REQ-TPD-sources-009** A `.sln` entry that names a `.tspproj` file, a
  standalone PLC project, is followed as an entry that names a `.tsproj` file
  is. The two hold the same `<TcSmProject>` content, so everything this
  document says of a `.tsproj` applies to a `.tspproj`.
- **REQ-TPD-sources-010** A project file that a `.sln`, `.tsproj` or `.xti`
  names and that does not exist is reported on the manifest that names it, not
  at the path that does not exist, so that an editor can open the file the
  problem is on.
- **REQ-TPD-sources-013** A problem with a path that one project file names is
  reported on the text that names it, in the file that holds it.

A declared path that matches nothing, exactly or ignoring case, is reported as
before (P6004 for a `<Compile Include>`, P6012 for a `.sln`, `.tsproj` or
`.xti` reference).

No warning is reported for a path resolved ignoring case: the compiler does not
produce warnings ([ADR-0039](../adrs/0039-compiler-does-not-produce-warnings.md)),
and a path TwinCAT resolves is not a problem in the project.

Case is compared by Unicode lowercase. NTFS uses its own upper-case table, which
differs from Unicode lowercase only for rare characters. Every case mismatch seen
in real projects so far is ASCII.

## Reading TwinCAT Files Only Through a Project

TwinCAT builds a file only because a `.plcproj` names it, so IronPLC reads a
TwinCAT file (`.TcPOU`, `.TcGVL`, `.TcDUT`, `.TcIO` or `.TcTTO`) only that way
([ADR-0071](../adrs/0071-twincat-files-are-read-through-their-project.md)).
The project files themselves (`.sln`, `.tsproj`, `.plcproj`) are manifests, not
TwinCAT files in this sense.

- **REQ-TPD-sources-005** A path that names no project and is a directory is
  enumerated for source files, and the TwinCAT files under it are not among
  them.
- **REQ-TPD-sources-006** A path that names a TwinCAT file directly is not read.
  It is reported as P6013, labelled at the file.
- **REQ-TPD-cli-001** The language server does not read a TwinCAT file that the
  project it opened does not list, when the editor opens or changes it, and
  reports no diagnostics for it.
- **REQ-TPD-cli-002** The language server answers the `ironplc/fileStatus`
  request with whether it checks the file, so that an editor can show that a
  TwinCAT file is not part of the loaded project.

The playground and the MCP server take source text with no project, so they
read TwinCAT text as before.

[TwinCAT Task Files](twincat-task-files.md) covers what IronPLC reads from a
task file (`.TcTTO`).

## Loading a Project in an Editor

The language server loads the project of each folder the editor opened when it
starts. It looks for a manifest in the opened folder itself and not in the
folders below it, as the command line does. An editor user has no command
output to read, so a project that does not load, or loads with problems, must
show that in the editor.

- **REQ-TPD-cli-003** The language server reports a problem found while loading
  a project as a diagnostic on the file the problem concerns, which can be a
  manifest, and keeps reporting it until a project is loaded again.
- **REQ-TPD-cli-004** The language server publishes the problems of the project
  it loaded when it starts, without waiting for a document to be opened.
- **REQ-TPD-cli-005** When no source file is loaded, opening a `.sln` or
  `.plcproj` in the editor loads the project it names, in place of the folders
  the editor opened. When a source file is loaded, opening a manifest changes
  nothing: the project the user is working on is not replaced by looking at
  another project's manifest.
- **REQ-TPD-cli-009** The language server answers the `ironplc/compilePaths`
  request with the paths to compile to run the code of the file it names. For a
  file of the loaded project that is read only through a manifest, they are the
  paths the project was loaded from. For such a file that the project does not
  list, there are none. For any other file, the file itself.

An editor debugs a TwinCAT file by compiling what `ironplc/compilePaths`
answers, because `ironplcc` does not read the file on its own (P6013). So it
runs the same files that it checks. When there is nothing to compile, it
reports that the file is not part of the open project (E0008).

A manifest is read from disk, not from the editor's text, and it is not read
again when it changes. The user reloads the window after changing one.

The VS Code extension starts the language server when an opened folder holds a
`.plcproj`, `.tsproj` or `.tspproj` at any depth, and when a `.sln` or
`.plcproj` is opened. A `.sln` alone does not start it, because most `.sln`
files belong to other Visual Studio projects, whose users would otherwise be
told that their solution is not a TwinCAT project.

The extension shows that a TwinCAT file is not part of the loaded project as a
status bar item while the file is the active editor. It is not a diagnostic:
the file has no problem, and TwinCAT does not report one either.

## Selecting the Profile

A TwinCAT manifest says which product a project is written for, so a compilation
that reads one uses the `twincat` profile when the user names none
([ADR-0095](../adrs/0095-a-projects-options-are-in-a-file-every-tool-reads.md)).

- **REQ-TPD-sources-011** A compilation that no one named a profile for uses the `twincat`
  profile when at least one path it reads is a TwinCAT project: a `.sln` or
  `.plcproj` that resolves, or a folder holding exactly one. With no such path
  it uses the default profile. A `.sln` that names no TwinCAT project is not
  one.
- **REQ-TPD-sources-012** A profile that the user names, or else the project's
  [configuration file](project-configuration.md), is used whatever the paths
  are, the default profile included.
- **REQ-TPD-cli-006** The language server applies this to the workspace folders
  together, and again when it loads the project of an opened manifest
  (REQ-TPD-cli-005). Its `profile` initialization option names the user's profile. A
  missing, empty or unknown one names none.
- **REQ-TPD-cli-007** The language server's `ironplc/profile` request answers
  with the profile's name (`profile`), its human-readable name (`displayName`)
  and what chose it (`source`): `given`, `configuration`,
  `project` or `default`. It also answers with the URI of the configuration file
  (`configurationFile`), or null when there is none.
- **REQ-TPD-cli-008** `ironplcc` applies this to the paths of every command that
  takes `--profile`. A `--dialect`, `--allow-*`, `--policy-*` or `--base-set`
  option names no profile: it changes its own part of the one selected.

## Alternatives Considered

- **Report a TwinCAT file outside the project as a diagnostic.** Harder to miss
  than a status bar item, but reports a problem in a file that TwinCAT ignores
  without comment, and departs from
  [ADR-0071](../adrs/0071-twincat-files-are-read-through-their-project.md).
- **Keep exact matching and report the mismatch as an error.** This was the
  earlier position: the manifest is wrong, and the fix is upstream. It rejects
  projects that work for every TwinCAT user, and the mismatch recurs in any
  project authored on Windows. Rejected in favour of matching the filesystem
  TwinCAT runs on.
- **Exact matching with an error that names the case-differing file.** Makes the
  error actionable, but still rejects a working project. Rejected for the same
  reason.
- **Pick one candidate when the match is ambiguous.** Accepts a layout no
  TwinCAT installation can hold, and the choice would be arbitrary. Rejected.
