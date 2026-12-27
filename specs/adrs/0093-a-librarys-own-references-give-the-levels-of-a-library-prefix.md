# A Library's Own References Give the Levels of a Library Prefix

status: accepted
date: 2026-12-27

## Context and Problem Statement

A type name may carry the library it comes from (`BROTLib.E_Blink`), and the
prefix must name the library that declares the type (`REQ-CL-analyzer-008`).
The design recorded that a prefix is one name: `A.B.T` is not a library
prefix.

TcUnit 1.3.1, a released TwinCAT library, writes prefixes of two levels:
`SysFile.SysTypes.RTS_IEC_HANDLE` as a variable's type and as a method's
return type, and `SysFile.SysTypes.RTS_IEC_RESULT`. TcUnit's project references
`SysFile` and `SysDir`, and nothing named `SysTypes`.

The CODESYS library pages say where the second level comes from. A library
lists the libraries it references, and each reference has a namespace:

| Library | Reference | Its namespace |
|---|---|---|
| [SysFile](https://content.helpme-codesys.com/en/libs/SysFile/Current/libraries.html) | SysTypes2 Interfaces | `SysTypes` |
| [SysDir](https://content.helpme-codesys.com/en/libs/SysDir/Current/libraries.html) | CmpErrors2 Interfaces | `CmpErrors` |
| [SysDir](https://content.helpme-codesys.com/en/libs/SysDir/Current/libraries.html) | SysTypes2 Interfaces | `SysTypes` |

[SysTypes2 Interfaces](https://content.helpme-codesys.com/en/libs/SysTypes2%20Interfaces/Current/index.html)
declares `RTS_IEC_HANDLE` and `RTS_IEC_RESULT`. So `SysFile.SysTypes.X` is
SysFile's namespace, then the namespace of a library SysFile references, then
the name. A namespace need not be the library's name: `SysTypes` names
SysTypes2 Interfaces. A `.library` file records the same thing, a reference
with its own `Namespace`
([CODESYS V3 `.library` Format](../design/codesys-library-file-format.md)).

IronPLC's library manifest records no references, so it cannot tell which
names may follow `SysFile.`.

How does IronPLC check a prefix of more than one level?

## Decision Drivers

* **IronPLC accepts what a real target accepts, and nothing else**
  ([ADR-0036](0036-no-ironplc-dialect.md)).
* **Programs written for the vendors compile unchanged**: a released library
  writes these prefixes.
* **Names stay flat** ([Compatibility Libraries](../design/compatibility-libraries.md)):
  the prefix takes no part in finding the type.
* **Tightening a check later breaks programs that compile**; relaxing it
  does not.

## Considered Options

* **A** -- Check every level: each names a library the level before it
  references, and the last names the library that declares the type
* **B** -- Check only the last level, as a one-level prefix is checked; the
  others need only name a library the build knows
* **C** -- Keep reporting every prefix of more than one level

## Decision Outcome

Chosen option: **A**, by the maintainer on 2026-12-27.

* **A library records its own references.** A bundled library's
  `library.toml` lists them as `[[library_references]]`, each with the
  referenced library's `name` and, when it differs from the name, its
  `namespace`. A project loaded alongside references what its `.plcproj`
  references, with each reference's `<Namespace>`.
* **The first level** names a library or project of the build by its name, as
  a one-level prefix does today.
* **Each further level** names, ignoring case, the namespace of a reference
  that the library of the level before it records; a reference with no
  namespace is named by its library's name. That reference's library is the
  library of the level.
* **The library of the last level must declare the type**, as for a one-level
  prefix: otherwise it is P2046.
* **A level that names no such library is P2054**: a first level that names
  no library or project of the build, or a further level that names no
  reference of the library before it.
* **A first level that names the file's own library is P2047**, as a
  one-level prefix is.
* **The flag is `--allow-qualified-names`**, which `codesys` and `twincat`
  already enable: a longer prefix is the same vendor feature.

A one-level prefix is checked as before: it is P2046 unless it names the
library that declares the type.

### Consequences

* Good, because TcUnit's two prefixed types parse, and each level is checked
  against what the vendor records.
* Good, because `Nonsense.SysTypes.X` and `SysFile.CmpErrors.X` are reported:
  SysFile references nothing with the namespace `CmpErrors`.
* Good, because if TwinCAT turns out to accept a level that is not a
  reference, relaxing the check breaks no program that compiles.
* Bad, because a bundled library that is reached through another must list
  its references, and the manifest grows a field.
* Bad, because if TwinCAT does accept a level that is not a reference, a
  program it compiles is reported until the check is relaxed. Whether it does
  was not tried on TwinCAT.
* Neutral, because no program that compiles today changes: a prefix of more
  than one level was a syntax error (P0002).

### Not decided here

* **Activating a library's references.** Activating `SysFile` does not
  activate SysTypes2 Interfaces. Doing so would make `RTS_IEC_HANDLE`
  resolvable without a prefix as well, and whether TwinCAT allows that was
  not established. It is decided when a library with references is bundled.
* **A prefix of more than one level before a value, a constant or a call**
  (`SysDir.CmpErrors.Errors.ERR_OK`, `SysFile.SysTypes.RTS_INVALID_HANDLE`),
  and a library prefix before a bare enumerated value (`SysFile.AM_READ`).
  These follow in their own change (#2764).
* **A project's `<Namespace>` that differs from the library's name** for the
  first level, which stays deferred
  ([Compatibility Libraries §Future Goals](../design/compatibility-libraries.md)).

## Pros and Cons of the Options

### A -- Check every level

* Good and bad for the reasons under *Consequences*.

### B -- Check only the last level

* Good, because the manifest needs no new field.
* Bad, because it accepts `Nonsense.SysTypes.X` whenever `Nonsense` names any
  library, which no target is known to accept.
* Bad, because moving to A later reports programs that compiled.

### C -- Keep reporting it

* Good, because nothing changes.
* Bad, because TcUnit cannot compile without editing its source.

## More Information

The vendor pages examined, and what they leave open, are recorded in
[Compatibility Libraries §A prefix on a type name](../design/compatibility-libraries.md).
TwinCAT was not asked whether it accepts `SysTypes.X` without `SysFile.`,
whether it rejects a level that is not a reference, or whether a referenced
library's names are visible without a prefix.
