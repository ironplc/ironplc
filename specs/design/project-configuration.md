# Design: Project Configuration

status: implemented
date: 2027-01-01

## Overview

A vendor's program compiles with no change when IronPLC is given the right
options. This document specifies `ironplc.toml`, the file that holds those
options for a project, so that checking a project in an editor, building it,
debugging it and compiling it in a pipeline all use the same ones.

[ADR-0095](../adrs/0095-a-projects-options-are-in-a-file-every-tool-reads.md)
records why the options are in a file of IronPLC's own, and why an editor writes
it. [TwinCAT Project Discovery](twincat-project-discovery.md#selecting-the-profile)
specifies the profile a project gets when nothing names one.

> **Requirement markers.** This document carries `REQ-PC-*` requirement markers
> (area `PC` = project configuration), owned by the `sources` and CLI crates.

## The File

```toml
profile = "twincat"
ignore-library = ["Tc3_Module"]
```

- **REQ-PC-sources-001** The configuration file of a path is the nearest
  `ironplc.toml`: in the folder the path names, or that holds the file it names,
  or in the closest folder above it. So a single file compiled for debugging
  gets the options of the project that holds it.
- **REQ-PC-sources-002** Each key is the name of a command-line option without
  its leading dashes: `profile`, `dialect`, `base-set`, every `allow-*` flag and
  every `policy-*` selection, and `ignore-library`, an array of names. Each
  means what the option means.
- **REQ-PC-sources-003** A file that cannot be read, is not valid TOML, has a
  key that is not one of these, or gives a key a value it does not take, is
  reported as P6014 on the file. An `allow-*` key takes only `true`, because a
  flag enables and never disables.
- **REQ-PC-sources-004** The paths of one compilation share one configuration.
  Paths with no file use the one the others have. Two files that name different
  options are reported as P6014.

`--library` has no key. Explicit activation stays a choice of one command.

## Precedence

- **REQ-PC-cli-001** An option on the `ironplcc` command line replaces the
  file's value of the same option, and leaves the others. Flags and ignored
  libraries add to the file's. A configuration file that is reported stops the
  command.

The profile is, in order: the one the command line names, the one the file
names, the one a discovered project selects, and the default.

## Creating the File

- **REQ-PC-sources-005** A file is created beside the manifest of a TwinCAT
  project that has no configuration file in its folder or above it, and names
  the `twincat` profile. An existing file is never changed. When the file cannot
  be written, the project is read as it would be without one.
- **REQ-PC-cli-002** The language server creates the file when it loads a
  project, before it reads the project's options, unless the client's
  initialization options name a profile. `ironplcc` never creates one.
- **REQ-PC-cli-003** The language server uses the file for the projects it
  loads, and reports a problem with it as a diagnostic on the file.

The MCP server reads the file for a project it is given by path, as
[REQ-ARC-mcp-017](mcp-server.md#projects-on-disk) says.

The file is read when a project is loaded, and not again when it changes, as a
project's manifests are. The user reloads the window after changing it.

## The VS Code Extension

The extension has no settings for these options. A setting in VS Code would be
read by the editor alone. The build task and the debugger run `ironplcc`, which
reads the file. The status bar names the active profile, and selecting it opens
the file.

The language server still takes the same options as initialization options, from
a client that has settings of its own. They act as the command line's do.
