# A Profile Selects the Dialect, the Behavior Policies and the Base Set

status: proposed
date: 2026-12-18
amended: 2026-12-25 (fact 3 is established); 2026-12-27 (the `oip` profile)

## Context and Problem Statement

`--dialect` selects a preset, and the preset decides three different things:

* **The language.** It turns on `--allow-*` flags: syntax such as `POINTER TO`,
  type rules such as `--allow-cross-family-widening`, and function-like
  operators such as `SIZEOF`
  ([ADR-0042](0042-library-functions-over-compiler-intrinsics.md) rule 4).
* **Behavior.** It selects one alternative of each behavior policy, such as what
  `F_TRIG` does on its first call
  ([ADR-0049](0049-behavior-policies-selected-at-compile-time.md)).
* **Which functions and function blocks exist.** Four of its flags are not
  language elements:

  | Flag | What it decides | Presets that set it |
  |---|---|---|
  | `--allow-extensible-concat` | whether `CONCAT` takes more than two inputs | `iec61131-3-ed2`, `iec61131-3-ed3`, `rusty` |
  | `--allow-extensible-compare` | whether `GT`, `GE`, `EQ`, `LE` and `LT` take more than two inputs | `iec61131-3-ed2`, `iec61131-3-ed3`, `rusty` |
  | `--allow-int-counter-names` | whether `CTU_INT`, `CTD_INT` and `CTUD_INT` exist | `iec61131-3-ed3` |
  | `--allow-atan2` | whether `ATAN2` exists | `iec61131-3-ed3` |

The [glossary](../steering/glossary.md) defines a dialect as syntax that "says
nothing about runtime behavior or libraries", and ADR-0042 rule 1 says that
`--allow-*` flags "gate *syntax*, not callable names". The preset does both of
the things these say a dialect does not.

[ADR-0074](0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md)
proposes a third selection, the base set: which of the compiler's
functions and function blocks a compilation has with no library reference. An
earlier draft let an entry depend on a dialect flag (`CTU_INT` only with
`--allow-int-counter-names`), so the base set and the dialect each
decided part of the same thing. The maintainer's review named that the place where the
concepts were most confused.

How does a compilation select the language, the behavior and the functions of
a real target, so that each is decided in one place?

## Decision Drivers

* **Each axis means one thing.** The dialect is the language. A behavior policy
  is what an operation does. The base set is which functions and
  function blocks exist, and how each is declared.
* **No axis depends on another.** No declaration in a base set depends
  on a dialect flag, and no dialect flag changes a declaration.
* **A real target is one choice** ([ADR-0036](0036-no-ironplc-dialect.md)). A
  user compiling for TwinCAT names TwinCAT once, and gets TwinCAT's language,
  behavior and functions.
* **Each axis can still be chosen on its own**
  ([ADR-0038](0038-no-restrictions-on-flag-combinations.md); ADR-0049 rule 2).
* **What a program gets today may change** (the maintainer, 2026-12-16).

## Considered Options

* **A** — The dialect preset stays the one selection, and a base set's
  entries depend on its flags (ADR-0074's draft).
* **B** — "Dialect" is widened to mean the whole target: language, behavior and
  base set.
* **C** — A new selection, the *profile*, selects one dialect, one alternative
  of each policy and one base set. A dialect preset selects only
  language.
* **D** — No combined selection. The user selects the dialect, each policy and
  the base set separately.

## Decision Outcome

Proposed option: **C — a profile selects the dialect, the behavior policies and
the base set**.

* **Three axes.**
  * The **dialect** is the language: syntax, the type rules that go with it, and
    function-like operators. `--dialect` and the `--allow-*` flags select it, as
    today.
  * A **behavior policy** is what a standard operation does where IEC 61131-3
    leaves it to the implementer (ADR-0049). `--policy-*` selects it, as today.
  * The **base set** is the functions, function blocks and data types a
    compilation has with no library reference, and their declarations
    (ADR-0074). `--base-set` selects it. It is not a library: nothing
    activates it, and libraries add to it.
* **A profile selects one of each.** `--profile <name>` selects a dialect, one
  alternative of every behavior policy and a base set, each the real
  target's. The profiles have the dialects' names: `iec61131-3-ed2`, the
  default, `iec61131-3-ed3`, `rusty`, `codesys` and `twincat`.
* **Each axis's own options override the profile.** The profile is applied
  first. `--dialect`, `--allow-*`, `--policy-*` and `--base-set` then
  change what it selected, one axis at a time, and compose freely (ADR-0038).
* **A dialect preset selects only language.** It keeps its name and its
  `--allow-*` flags, and no longer selects behavior policies. `--dialect
  twincat` with no profile gives TwinCAT's language with the default profile's
  policies and base set.
* **The four library flags are removed.** What they decided becomes part of
  each base set. `iec61131-3-ed2`'s `CONCAT` and comparisons are
  extensible. `iec61131-3-ed3`'s are too, and it also declares `CTU_INT`,
  `CTD_INT`, `CTUD_INT` and `ATAN2`. A vendor's base set declares what
  that vendor's does. No base set depends on a dialect option.
* **TwinCAT's base set is what TwinCAT has with no library reference.**
  A TwinCAT project must reference a library to use its functions and function
  blocks, so one with no reference to `Tc2_Standard` has no `LEN`, `CONCAT` or
  `TON` (the maintainer, 2026-12-18). So the `twincat` profile's
  base set is small: the IEC-named functions TwinCAT provides as
  operators, such as `ABS`, `MUX` and the conversions, and the operators and
  data types it has with no reference whose names are not IEC names, such as
  `BOOL_TO_STRING` and `ST_LibVersion`
  ([tc2-builtins.md](../design/library-interfaces/tc2-builtins.md)).
* **The `twincat` base set replaces `Tc2_BuiltIns`.** That compatibility
  library is IronPLC's name for TwinCAT's implicit surface, activated today
  when a `.plcproj` is discovered (REQ-CL-sources-008). Its contents move into
  the `twincat` base set, so they exist under the `twincat` profile with or
  without a project file, and the implicit activation is removed. The
  profile does not select `Tc2_Standard`. A TwinCAT project gets
  `Tc2_Standard`'s functions and function blocks by referencing it, as it does
  in TwinCAT. IronPLC bundles `Tc2_Standard` as a library definition, which
  is then the only route to those operations (ADR-0074). The same holds for
  `codesys` and CODESYS's `Standard` library if fact 2 shows that CODESYS
  works the same way.
* **A profile activates no library.** A compatibility library is activated
  by a project's reference or by `--library` (REQ-CL-sources-005); with
  `Tc2_BuiltIns` gone, discovering a project file activates no implicit
  library. A profile does not treat a
  library as referenced when no project file is discovered: a single TwinCAT
  file that uses `TON` needs `--library Tc2_Standard`.
* **A profile is per compilation.** Selecting a dialect for each file
  ([ADR-0012](0012-accept-vendor-dialect-files-as-is.md)) and a policy for each
  file (ADR-0049) are unchanged.
* **Every surface takes it.** The CLI, the language server, the VS Code
  extension, the MCP server and the playground each take a profile where they
  take a dialect today.

Not decided here:

* Whether discovering a vendor's project file selects its profile.
  [ADR-0095](0095-a-projects-options-are-in-a-file-every-tool-reads.md) decides it
  for TwinCAT.
* `--allow-system-uptime-global` declares variables, so it is neither language
  nor a base set function. It stays a flag.

### Consequences

* Good, because each axis means one thing, and the glossary's definition of a
  dialect, and ADR-0042's statement that flags gate syntax, hold again.
* Good, because no base set has a condition. A base set says
  by itself which functions and function blocks a compilation has, and the
  dialect changes none of it.
* Good, because a TwinCAT user selects TwinCAT once.
* Good, because under the `twincat` profile, a `Tc2_Standard` that declares
  `LEN` or `TON` collides with nothing: the base set does not declare
  them. The precedence question ADR-0074 set out to avoid does not arise.
* Bad, because `--dialect twincat` and `--dialect codesys` change meaning. They
  no longer select TwinCAT's and CODESYS's policies, and with the library flags
  gone they give IEC's `CONCAT` and comparisons. A user moves to `--profile`,
  and a saved setting that names a dialect changes meaning too. There is no
  deprecation period: IronPLC is before version 1.0, and its options may
  change (the maintainer, 2026-12-18).
* Bad, because the four flags go away. `--allow-atan2` over the
  `iec61131-3-ed2` profile becomes `--base-set iec61131-3-ed3`, which
  also brings the `_INT` counters.
* Bad, because under `--profile twincat` a program that uses `LEN` or `TON` and
  does not reference `Tc2_Standard` no longer compiles, as in TwinCAT. A single
  file checked with no project needs `--library Tc2_Standard`. Until IronPLC
  bundles `Tc2_Standard`, the `twincat` profile cannot have its small standard
  library without breaking every TwinCAT program that uses a timer or a string
  function, so `Tc2_Standard` comes first (ADR-0074, decision 16).
* Bad, because every surface that takes compiler options takes one more, and
  its documentation explains three axes and a profile instead of one dialect.

### Confirmation

* The glossary defines the profile, and defines each axis by what it decides.
* A design document specifies the option on every surface, what each profile
  selects and the order in which each axis's options override it. Its
  requirements are wired to conformance tests in their owning crates, and the
  change that does it flips this ADR to `accepted`.
* No `--allow-*` flag changes which functions or function blocks exist, or how
  one is declared.
* `--profile twincat` selects the flags `--dialect twincat` selects, and the
  policies the `twincat` preset selects today.

## Pros and Cons of the Options

### A — The dialect preset stays the one selection

* Good, because nothing new is passed.
* Bad, because the preset keeps deciding three things, and the glossary's
  definition of a dialect stays untrue.
* Bad, because a base set's names depend on dialect flags, so neither
  the base set nor the dialect says by itself what a standard name
  declares.

### B — "Dialect" means the whole target

* Good, because there is still one option, and saved settings keep their
  meaning.
* Bad, because it erases the glossary's core distinction between a dialect,
  which is parsed against, and a vendor, whose runtime is emulated.
* Bad, because a dialect is selected per file (ADR-0012), and a standard
  library per compilation (ADR-0074).
* Bad, because ADR-0042 rule 1 and REQ-CL-analyzer-006 rest on a dialect being
  syntax.

### C — A profile selects one of each

* Good, for the reasons in the decision outcome.
* Bad, for the costs in *Consequences*.

### D — No combined selection

* Good, because it needs no new concept: each axis has its own options.
* Bad, because a TwinCAT user passes a dialect, a selection for each policy and
  a base set. A combination they get wrong matches no real target,
  which is what presets exist to prevent (ADR-0036; ADR-0049, "Strict defaults,
  real presets").

## More Information

### Decisions

Answered by the maintainer on 2026-12-16, in review of ADR-0074:

1. **A selection distinct from the dialect.** "Dialect can mean language
   elements, policy is behavior and we then have a library set." A dialect
   preset no longer selects policies.
2. **The selection is named "profile".** The maintainer's first suggestion was
   "configuration", which IEC 61131-3 uses for `CONFIGURATION`.
3. **The `twincat` profile does not select `Tc2_Standard`.** A TwinCAT
   project that does not reference `Tc2_Standard` lacks its functions and
   function blocks, so TwinCAT's base set is small. The maintainer
   confirmed this on 2026-12-18.
4. **What a program gets today may change.**

Answered by the maintainer on 2026-12-18:

5. **No deprecation period.** `--dialect` changes meaning in one release, and
   the other surfaces' settings with it. IronPLC is before version 1.0.
6. **No default reference.** A profile never activates a library, even when no
   project file is discovered (ADR-0074, decision 9).
7. **The third axis is named "base set"**, not "standard library". It is not a
   library: nothing activates it, `Tc2_Standard` is a library whose names the
   `twincat` base set leaves out, and the documentation's standard library
   pages describe IEC 61131-3's functions.
8. **The `twincat` base set replaces `Tc2_BuiltIns`.** The names TwinCAT has
   with no reference that IEC 61131-3 does not are part of the base set, not
   an implicitly activated library.

Answered by the maintainer on 2026-12-20:

9. **Every profile has its own base set from the start**, `codesys` included
   (ADR-0074, decision 15). Until fact 2 is established, the `codesys` base
   set holds what the `codesys` dialect preset gives today. So no profile's
   base set depends on the four library flags, and they are removed without
   waiting for CODESYS.
10. **`--library Tc2_BuiltIns` is an error** (P6011) once the `twincat` base
    set replaces that library, as for any library IronPLC does not bundle.

Answered by the maintainer on 2026-12-27, for a profile of the Open Industry
Project (OIP), a plant simulator with its own Structured Text engine:

11. **`oip` is a profile with a dialect and a base set of its own**, as
    decision 9 has for every profile. Its base set comes from
    [oip-operators.md](../design/library-interfaces/oip-operators.md).
12. **It describes one version of OIP and is experimental.** OIP's language
    changes quickly, so the profile follows the commit the end-to-end test
    pins (`oip_commit`), and what it accepts may change between releases.
13. **`--profile oip` and `--output-format oip` are independent.** The first
    is the language a program is written in. The second writes a module OIP
    loads, from a program of any profile, such as a TwinCAT project tested
    against an OIP scene. Neither selects the other.
14. **Behavior OIP documents that no policy covers is documented as a
    difference**, not added as a policy with the profile. So is a program's
    own `TON`, which replaces the standard one in OIP and is a duplicate in
    IronPLC.
15. **A form OIP's documentation does not mention is left out** of the
    dialect: `//` comments, and a function called as a statement.

### Facts to establish before accepting

1. **What TwinCAT has with no library reference.** Which IEC names TwinCAT
   provides as operators, and with which declarations (whether `GT` takes more
   than two inputs, for example). That `LEN`, `CONCAT` and `TON` are not
   available without `Tc2_Standard` is established (the maintainer,
   2026-12-18). Sources: the Operators section of
   Beckhoff's TwinCAT 3 PLC introduction, which
   [tc2-builtins.md](../design/library-interfaces/tc2-builtins.md) already
   cites; a TwinCAT XAE project with the reference removed. This is ADR-0074's
   fact 3.
2. **What CODESYS has with no library reference**, and what its `Standard`
   library declares. This is ADR-0074's fact 4.
3. **RuSTy's standard functions.** Whether they are IEC 61131-3's, with
   extensible `CONCAT` and comparisons, as the `rusty` preset assumes today.

   *Established 2026-12-25* by
   [rusty-operators.md](../design/library-interfaces/rusty-operators.md), from
   RuSTy's published manual. `CONCAT` and the comparisons are extensible. The
   manual lists every name Edition 3 adds, `ATAN2` and the `_INT` counters, but
   not every name of the tables, and its `TRUNC` returns `DINT`. So the `rusty`
   profile selects a `rusty` base set of its own. Its dialect stays based on
   Edition 2: the two axes are independent.

### Relationship to other records

* **ADR-0012** stands. A file belongs to one dialect; a profile covers a
  compilation.
* **ADR-0022**'s Edition 3 gate stands for language. Edition 3's functions,
  `ATAN2` and the `_INT` counters, are gated by the `iec61131-3-ed3` standard
  library rather than by flags.
* **ADR-0036** is why every profile is a real target's.
* **ADR-0038** stands. Each axis's options compose freely over a profile.
* **ADR-0042** stands. Rule 1's statement that `--allow-*` flags gate syntax,
  not callable names, becomes true of every flag. Rule 4 stands: function-like
  operators are the dialect's.
* **ADR-0049** stands, except that a profile, not a dialect preset, selects the
  policies.
* **ADR-0074** is the base set axis: a bundled file that lists which
  of the compiler's standard names a compilation keeps, with no conditions on
  dialect flags, and vendor libraries of standard operations as bundled
  definitions.
* **call-binding.md**, **keyword-function-forms.md**, **counter-widths.md** and
  **atan2-edition-3.md** state their requirements in terms of the four flags;
  the change that removes the flags restates them in terms of the base set.
* **compatibility-libraries.md**: REQ-CL-analyzer-006, that a dialect activates
  no library, holds of a profile too.
