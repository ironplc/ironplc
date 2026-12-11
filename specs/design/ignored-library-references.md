# Design: Ignored Library References

status: approved
date: 2026-12-11

## Overview

A TwinCAT `.plcproj` can reference a library that IronPLC does not bundle even
though the project's source uses nothing from it. Today that reference alone
fails the check with P6011
([Compatibility Libraries §Referenced-but-unshipped libraries](compatibility-libraries.md#referenced-but-unshipped-libraries),
`REQ-CL-sources-004`), and `compile` writes no container.

This design lets the person running the compiler name, library by library, the
references IronPLC should ignore. An ignored reference activates nothing and
reports nothing. Every other reference behaves exactly as it does today.

The motivating case is [AstroBROT](https://github.com/BROTLib/AstroBROT), whose
`.plcproj` references `Tc3_Module` and `Tc2_Standard`. It uses nothing from
`Tc3_Module`, and the function blocks it takes from `Tc2_Standard` (such as
`TON`) resolve to the ones IronPLC already provides.

## Why the caller decides

Whether a reference is safe to ignore depends on the project, and IronPLC
cannot tell from the project file. A library that is not loaded declares no
names, so a name the real library would have provided does one of two things:

- it is reported as undeclared where it is used, which is visible; or
- it resolves to a declaration IronPLC already has (a block IronPLC provides
  itself, or one the project declares), which is silent and may not be what
  the real library would have given.

No rule IronPLC could apply by itself avoids the silent case for every project.
The person who knows the project can, so they choose, and they choose for each
library by name rather than for every missing library at once. Libraries they
did not name still stop the check with P6011, as today.

## Design

### Naming the references to ignore

The `check` and `compile` commands take a repeatable option:

```
ironplcc check --dialect twincat --ignore-library Tc3_Module --ignore-library Tc2_Standard AstroBROT/AstroBROT/AstroBROT
```

The language server takes the same list as an `ignoredLibraries` array in its
initialization options, next to `dialect`. The VS Code extension sets it from
an `ironplc.ignoredLibraries` setting (an array of library names).

- **REQ-CL-cli-001** `check` and `compile` accept a repeatable
  `--ignore-library <name>` option, and pass every name given to project
  reference resolution.
- **REQ-CL-cli-002** The language server reads an `ignoredLibraries` array of
  names from its initialization options and applies it to the projects it
  opens, as `--ignore-library` does for the command line.

### What an ignored reference does

- **REQ-CL-sources-010** A project-file library reference whose name equals an
  ignored name activates no library and yields no missing-library diagnostic
  (P6011).
- **REQ-CL-sources-011** Matching an ignored name to a reference is by strict,
  case-sensitive name, as `REQ-CL-sources-003` matches a bundled library: an
  ignored `tc3_module` does not match a reference to `Tc3_Module`.
- **REQ-CL-sources-012** An ignored reference activates nothing even when a
  bundled library or a project loaded alongside (`REQ-CL-sources-009`) has its
  name. The sibling project's own files are still loaded, because they were
  named as sources; only the reference is ignored.
- **REQ-CL-sources-013** Ignoring a name that no project references has no
  effect and reports nothing.
- **REQ-CL-sources-014** A reference whose name is not ignored is resolved as
  today: it activates a bundled library, is satisfied by a sibling project, or
  reports P6011 (`REQ-CL-sources-004`).

The rest of the check is unchanged. A use of a name the ignored library would
have declared is reported where it appears, by the usual undeclared-name
problems. With no other problem, `compile` writes its container.

### What ignoring does not touch

- **Explicit activation.** `--library <name>` (`REQ-CL-sources-006`) still
  activates the named library, and still reports P6011 when it is not bundled.
  `--ignore-library` applies only to references read from project files.
- **Implicit libraries.** `Tc2_BuiltIns` is activated by discovering a TwinCAT
  project, not by a reference (`REQ-CL-sources-008`), so ignoring its name does
  not deactivate it.
- **The playground.** It has no project files, so it has no references to
  ignore.

## Relation to ADR-0036

[ADR-0036](../adrs/0036-no-ironplc-dialect.md) forbids a flag that makes
IronPLC accept a program that no real target accepts. This option does not
change what IronPLC accepts in a program's source. TwinCAT, with the
referenced library installed, compiles the same project; the option only
covers for IronPLC not having that library. A program that needs a name from
the ignored library is still rejected.

## Documentation

- The P6011 problem page lists naming the library with `--ignore-library` as a
  fix when the project uses nothing from it, with the risk described above.
- The `ironplcc` reference page documents the option.
- The "Use Beckhoff Libraries" how-to guide shows ignoring an unused reference.
- The VS Code extension's README documents `ironplc.ignoredLibraries`.

## Alternatives Considered

- **Empty stub libraries.** Bundle an empty compatibility library for each
  library that projects reference without using. Rejected: each stub needs a
  clean-room spec, references, documentation and tests under the
  [authoring policy](../steering/compatibility-library-authoring.md), for every
  library any project might reference. A stub also declares nothing, so it has
  the same silent-resolution risk, and it decides for every caller instead of
  the one who knows the project.
- **Report P6011 only when undeclared names remain.** Keep unbundled
  references silent unless analysis reports an undeclared name, then report
  P6011 for each of them. Rejected: IronPLC cannot tell which library an
  undeclared name was meant to come from, it never reports the silent case, and
  it depends on a list of "undeclared" problem codes that must be kept complete
  as new ones are added.
- **Ignore every unbundled reference with one option.** Rejected: it also
  silences libraries the program does need, which the caller never considered,
  and leaves their undeclared names unexplained.
- **Report P6011 as a warning.** Rejected: it would change P6011 for every
  project, and IronPLC has no diagnostic severities to express it.
- **Leave P6011 as it is.** Rejected: a TwinCAT project that compiles in
  TwinCAT cannot be checked at all while it references a library IronPLC does
  not bundle, even when it uses nothing from it.
