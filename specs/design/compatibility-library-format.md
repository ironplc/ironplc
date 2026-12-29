# Design: Compatibility Library Format

## Overview

This document specifies the **on-disk format** of a compatibility library: the
package layout, the manifest, and how versions are organized. It is the format
counterpart to the behavioral design in
[Compatibility Libraries](compatibility-libraries.md).

## Non-affiliation

A compatibility library reproduces a vendor's *interface* (names, signatures) for
interoperability, and its manifest may name that vendor as a fact. This implies
no relationship with the vendor:

> IronPLC is an independent open-source project. It is not affiliated with,
> endorsed by, or sponsored by any third party.

The `vendor` field is nominative — it records whose interface the library mirrors
— not a claim of endorsement.

## Design Goals

1. **Self-describing package** — a library is a directory that carries everything
   the compiler needs to load it; no external index or registry.
2. **One format, two consumers** — the same on-disk files are read by the CLI
   compiler and served as plain text to the browser playground.
3. **Portable** — the package is a plain filesystem directory.

## Package Layout

**REQ-LF-sources-001** A compatibility library is a directory named for the
library, containing a `library.toml` manifest and one subdirectory per version,
each named by the version and holding that version's `.st` declaration files:

```
Tc2_System/
├── library.toml
└── 1.0.0/
    └── Tc2_System.st        # one or more .st files
```

The directory name is the library's identity — what a project reference or
`--library` names, matched exactly and case-sensitively (see
[Compatibility Libraries §Reference matching](compatibility-libraries.md)).

## Manifest

The manifest is `library.toml` with these fields:

| Requirement | Field | Type | Required | Meaning |
|-------------|-------|------|----------|---------|
| **REQ-LF-sources-002** | `name` | string | yes | Library identity; equals the directory name and the vendor library name (e.g. `Tc2_System`). |
| | `vendor` | string | yes | Whose interface the library mirrors (e.g. `Beckhoff Automation GmbH`), or `IronPLC` for own libraries. Nominative — see *Non-affiliation*. |
| | `default_version` | string | yes | The version used when a reference does not pin one; names one of the version subdirectories. |
| **REQ-LF-sources-004** | `references` | array of string | yes | The **public references** the library was authored from — documentation URLs/citations. Facts, not a legal judgment. Non-empty. |
| **REQ-LF-sources-009** | `library_references` | array of tables | no | The libraries this library itself references, as the vendor's library records them. Each has a `name`, the referenced library's identity, and an optional `namespace`, the name a library prefix writes for it when that differs from `name`. Absent for none. See [ADR-0093](../adrs/0093-a-librarys-own-references-give-the-levels-of-a-library-prefix.md). |

Example:

```toml
name = "Tc2_System"
vendor = "Beckhoff Automation GmbH"
default_version = "1.0.0"
references = [
  "https://infosys.beckhoff.com/english.php?content=../content/1033/tcplclib_tc2_system/31084171.html&id= — PI global constant",
]
```

A library that references others lists them, for example:

```toml
[[library_references]]
name = "SysTypes2 Interfaces"
namespace = "SysTypes"
```

A library prefix reads these references to check its levels
(`REQ-CL-analyzer-016`). Listing a reference does not activate the library it
names.

## Declarations

Declarations are IEC 61131-3 Structured Text in the `.st` files under a version's
subdirectory. In the first increment every declaration is fully defined ST — for
`Tc2_System`, `PI` is a `VAR_GLOBAL CONSTANT`.

## Versioning

Each version of a library is a subdirectory named by the version.
`default_version` in the manifest selects the one used when a reference does not
pin a version. Reference version handling (the common `*` wildcard, pinned
mismatches) is specified in
[Compatibility Libraries §Reference matching](compatibility-libraries.md).

## Installation

Libraries are **installed on disk** as directories in this format and read by the
compiler at runtime — they are *not* embedded into the compiler binary. The same
files are served as plain text to the playground.

The install location is `resources/libs/` **beside the compiler executable**
(i.e. `<bindir>/resources/libs/<LibraryName>/…`); the loader
(`installed_libraries_root`) reads from there and falls back to the crate source
tree only for development and test builds. Every installer therefore ships
`resources/libs/` next to the binaries: the Linux/macOS tarball carries it, the
Windows NSIS installer writes it under `bin\resources\libs`, and the Homebrew
formula keeps the binaries and `resources/libs` together in `libexec` and
symlinks the executables onto the `PATH` (`current_exe()` resolves the symlink
back to `libexec`, so the loader finds the libraries beside the real binary).
The discovery/search mechanism beyond this fixed location is **not part of this
format** and is defined separately when needed.

## Future

- **Bindings.** A per-version table keyed by the version — e.g.
  `[1.0.0.bindings]` — marking a POU as declare-only. The fail-if-unimplemented
  rule (a call to a declare-only POU is a compile error) arrives with bindings;
  see [Compatibility Libraries](compatibility-libraries.md).

  Binding a POU to a **VM builtin** is *not* part of this future: it was
  rejected on security grounds, because it makes an on-disk data file an input
  to code emission with nothing guaranteeing the declared signature matches the
  builtin's stack behaviour. A library body reaches native behaviour by calling
  a `__`-prefixed compiler intrinsic instead — see
  [ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md).
- **An `implicit` manifest marker.** Implicit (vendor built-in) libraries are
  currently a hard-coded list in the discovery module (see
  [Compatibility Libraries §Activation channels](compatibility-libraries.md)).
  A manifest-driven marker would need to express *which vendor's project
  format* implies the library — per-vendor implicit sets — and is deferred
  until a second vendor project discovery exists to shape it.

## References

- [Compatibility Libraries](compatibility-libraries.md) — the behavioral design
  this format serves.
- [Compatibility Library Authoring policy](../steering/compatibility-library-authoring.md)
  — how libraries are authored and how provenance is recorded.
