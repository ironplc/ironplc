# Glossary

This file is the **single authoritative definition** of IronPLC's core
vocabulary — the words the project uses to talk about *what code it accepts*
and *what platforms it is compatible with*. It exists so that these terms mean
exactly one thing across code, docs, ADRs, diagnostics, and CLI help.

Treat it as load-bearing:

- If a term below contradicts how a piece of code, doc, or PR uses the word,
  the glossary wins — fix the usage, or change the glossary deliberately (not
  casually) if the definition is wrong.
- Before introducing a new noun for an existing concept, check whether one of
  these terms already covers it. Do not coin a synonym.
- When a genuinely new concept appears, add it here **first**, then use it.

Keep this file about *meaning*, not implementation. It names concepts and their
relationships; it does not track types, line numbers, or specifics that belong
in code or design docs.

---

## The core distinction: dialect vs. vendor

These two words are the reason this file exists. They are **not synonyms**, and
history shows they drift together unless pinned down.

> A **dialect** is something you *parse against*.
> A **vendor** is something you *emulate the runtime of*.
>
> A vendor has both a dialect **and** a library.
> A dialect has neither source files nor a runtime of its own.

Everything else follows from that split. A [profile](#profile) selects a
vendor's dialect, its behavior and its base set together.

---

## Terms

### Dialect

A named set of **language elements** that IronPLC accepts — an
[edition](#edition) baseline plus a bundle of [extensions](#extension): syntax,
the type rules that go with it, and function-like operators such as `SIZEOF`.
A dialect describes *the language a file is written in*; it says nothing about
runtime behavior ([behavior policies](#behavior-policy)) or about which
functions and function blocks exist (the [base set](#base-set)).
A [profile](#profile) selects all three.

Each dialect corresponds to something real — a published IEC edition, or the
syntax a real toolchain accepts (see [ADR-0036](../adrs/0036-no-ironplc-dialect.md):
IronPLC never invents a dialect of its own). A file belongs to exactly one
dialect (see [ADR-0012](../adrs/0012-accept-vendor-dialect-files-as-is.md)).

*Canonical uses:* "the CODESYS dialect", "select a dialect", "per-file dialect
selection", "the `--dialect` flag".

*Do not say:* "vendor dialect" (redundant — a dialect is already the language
a target accepts; just say "dialect", or name the dialect); "grammar" for a
dialect (a grammar is only syntax, a dialect also holds type rules such as
`--allow-cross-family-widening`, and in IronPLC "grammar" means the parser's
grammar or an editor's syntax-highlighting grammar).

### Edition

A published version of the IEC 61131-3 standard — **Edition 2** (2003) or
**Edition 3** (2013). Editions are additive: a later edition includes the
earlier one's features. An edition is the strict-standard baseline a dialect
builds on; it is not vendor-specific.

### Extension

A single **non-standard syntax feature** — something beyond strict IEC 61131-3
that a dialect may enable, gated by an `--allow-*` [flag](#flag). "Extension"
always refers to *syntax the parser recognizes*, never to a runtime library.

The default word is just **"extension"**. When the bare word would be ambiguous
(see the overload note below), qualify it as a **"language extension"** — *not*
a "dialect extension". Do not attach the "dialect" qualifier to an extension:
an extension is a syntax feature; a dialect is a bundle of them.

*Canonical uses:* "extension", "language extension" (when disambiguation is
needed), "the `--allow-sizeof` extension", "this extension is not part of the
standard".

*Do not say:* "vendor extension" or "dialect extension" — an extension is
defined by the *syntax* it adds, not by a company or a dialect. Say
"extension" (or "language extension" when generic), and put the "which vendors
accept it" mapping in the dialect table.

> **Beware the overload.** "Extension" is used in three unrelated senses in this
> project: (1) a syntax feature, as defined here; (2) the **Extension Library**
> (runtime functions/function blocks/variables such as `SIZEOF`); and (3) the
> **VS Code extension**. When ambiguous, qualify it: *language extension*,
> *extension library*, *editor extension*.

### Flag

An `--allow-*` command-line (and LSP/MCP) option that enables one
[extension](#extension) on top of the selected dialect. A dialect preset is
exactly a named bundle of flags. Flags only ever *enable* features; they never
disable what a dialect includes. A flag never adds, removes or redeclares a
function or function block: that is the [base set](#base-set)'s.

*Do not say:* "vendor flag" / "vendor-extension flag" — say "dialect flag",
"extension flag", or just "`--allow-*` flag".

### Vendor

A real PLC **product or company** whose platform a program targets — e.g.
CODESYS, Beckhoff TwinCAT, Siemens, RuSTy, the Open Industry Project (OIP).
A vendor is a concrete thing in the
world with its own toolchain, its own accepted syntax (its dialect), and its own
runtime library.

"Vendor" is the correct word whenever the subject is the *product/company or its
runtime*: `vendor toolchain`, `vendor files` (files authored for a vendor's
tool), `vendor platform`, `vendor-compatible` (a dialect compatible with a
vendor), `the vendor's library`.

*Do not* stretch "vendor" to mean syntax. If the sentence is about what the
parser accepts, the word is [dialect](#dialect) or [extension](#extension).

### Vendor compatibility library (vendor shim)

A library of IEC 61131-3 POUs (functions, function blocks) that **emulates a
vendor's runtime library** so that code written for that vendor compiles and
behaves correctly under IronPLC — for example, a `TIME()` function that returns
system uptime the way CODESYS's does. Most are ST source. One whose members are
the compiler's standard operations under the vendor's names, such as
`Tc2_Standard`, is a bundled *definition* instead
([ADR-0074](../adrs/0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md)
proposes this); it is activated in the same way.

This is a **vendor** concept, not a dialect one: it is about *runtime behavior
and libraries*, not syntax. There is deliberately no such thing as a "dialect
compatibility library" — a dialect has no runtime to emulate.

### Behavior policy

A named choice among enumerated, deterministic alternatives, each what a
real target documents or is observed to do, for **one semantic of a standard
operation** that IEC 61131-3 leaves to the implementer — for example, what
`STRING_TO_INT('12abc')` returns. One policy instead selects a property of
a type that the standard leaves to the implementer: the default string
length, the most characters a `STRING` or `WSTRING` declared without one
holds, whose value is a length rather than a named alternative (see
[ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md)
rule 7). A policy is
selected at compile time (by a [profile](#profile), or a `--policy-*` flag that
replaces the profile's selection) and encoded in the bytecode; the runtime has
no policy setting (see
[ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md)). A
dialect preset does not select one
([ADR-0075](../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md)).

A policy is a **vendor** concept, not a dialect one: it is about what an
operation *does*, which is the runtime a vendor is emulated by, not the shape
of the text the parser accepts. It is therefore not an
[extension](#extension), and its flag is not an `--allow-*` [flag](#flag): a
flag enables syntax and only ever enables; a policy always has exactly one
alternative selected, and selecting another replaces it. The strict default
is the standard's result, or a runtime error where the standard says "error";
a vendor's profile selects the alternative that vendor documents or, where it
documents nothing, is observed to do, and IronPLC offers no alternative that
no real target documents or exhibits (see
[ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md) rule 5).

*Canonical uses:* "behavior policy", "the `--policy-string-to-num-failure`
policy", "the policy's alternatives", "the `codesys` profile selects
`ignore-trailing`".

*Do not say:* "policy flag" for the selection itself (a flag enables; a
policy selects — say "policy" or "`--policy-*` selection"), "extension" for a
policy, or "runtime setting" / "VM option" for a policy (it is fixed at
compile time).

### Extension Library

IronPLC's own set of runtime functions, function blocks, and variables that go
beyond the standard (e.g. `SIZEOF`, `__SYSTEM_UP_TIME`). Distinct from a
[vendor compatibility library](#vendor-compatibility-library-vendor-shim): the
Extension Library is IronPLC's, and some of its members (e.g. the
`__SYSTEM_UP_TIME` globals) are IronPLC runtime conventions rather than any
vendor's feature — so they are *not* "vendor extensions" and must not be
described as such.

### Standard (IEC 61131-3)

The published IEC 61131-3 language, in a given [edition](#edition). "Standard"
syntax is what strict `iec61131-3-ed2` / `iec61131-3-ed3` accept with no
extensions. Anything an `--allow-*` flag enables is, by definition,
*non-standard*.

### Base set

The complete set of functions, function blocks and data types (`LEN`, `ABS`,
`TON`, ...) that a compilation has with no library reference, and their
declarations. The [profile](#profile) selects it, and `--base-set` replaces
the profile's selection. Each is a real target's: IEC 61131-3's, in an
[edition](#edition), or what a vendor's toolchain has with no library
reference, such as TwinCAT's operators. A vendor may put names IEC 61131-3
has in an ordinary library instead: in TwinCAT, `LEN` (with the input `STR`,
where IEC 61131-3 has `IN`) and `TON` come from Beckhoff's `Tc2_Standard`
library, so they are that library's, not part of TwinCAT's base set.
[ADR-0074](../adrs/0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md)
proposes that a base set is a bundled file that lists which of the compiler's
own declarations it keeps, with any vendor functions and types the target has
with no reference, and that a vendor library of standard operations such as
`Tc2_Standard` is a bundled *definition*: a file that declares each of its
members under the vendor's names and says which of the compiler's operations
it runs.

A base set is a **vendor** concept: it is what a runtime provides, not syntax.
It is not a library: a
[vendor compatibility library](#vendor-compatibility-library-vendor-shim) is
dormant until a reference activates it, while a base set is always there, and
a library adds to it without replacing any of its names.

*Canonical uses:* "the base set", "the `twincat` base set", "the profile's
base set", "the `Tc2_Standard` definition", "an entry of the definition".

*Do not say:* "standard library" for a base set (`Tc2_Standard` is a library,
and TwinCAT's base set leaves its names out; the documentation's standard
library pages describe IEC 61131-3's functions); "built-ins" for a base set
(the `__` intrinsics are the compiler's built-ins); "library set" for the base
set (the libraries a project's references activate are a set of libraries
too).

### Profile

A named selection, for one real target, of one [dialect](#dialect), one
alternative of every [behavior policy](#behavior-policy) and one
[base set](#base-set): what a program written for that target
needs to parse, behave and find its functions as it does there.
`--profile twincat` selects the `twincat` dialect, the policies TwinCAT
documents or is observed to follow, and the functions and function blocks
TwinCAT has with no library reference. Every profile is a real target's (an
IEC edition or a vendor's toolchain, see
[ADR-0036](../adrs/0036-no-ironplc-dialect.md)) and has its dialect's name.
[ADR-0075](../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md)
proposes it.

The profile is applied first. Each axis's own options then replace what it
selected, one axis at a time: `--dialect` and the `--allow-*` flags the
language, `--policy-*` a policy, `--base-set` the base set. A
profile covers a whole compilation, and it activates no
[compatibility library](#vendor-compatibility-library-vendor-shim): those still
come from a project's references.

The command line names the profile, or the project's `ironplc.toml` does. With
none named, a compilation that reads a TwinCAT project uses the `twincat`
profile, and any other uses `iec61131-3-ed2`
([ADR-0095](../adrs/0095-a-projects-options-are-in-a-file-every-tool-reads.md)).

A profile is how IronPLC emulates a [vendor](#vendor) or an edition; the vendor
is the real product. A profile is not a dialect: a dialect is only the
language.

*Canonical uses:* "the `twincat` profile", "select a profile", "the
`--profile` option", "the profile's base set".

Two things are named `oip`. The `oip` *profile* emulates the Open Industry
Project's own Structured Text engine: it is about the language a program is
written in. The `oip` *output format* (`--output-format oip`) writes a module
that OIP loads, from a program of any profile. Neither selects the other.

*Do not say:* "configuration" for a profile (`CONFIGURATION` is an IEC 61131-3
language element), "target" (a backend's target is what code generation
emits), or "dialect" for what a profile selects as a whole.

---

## How the terms compose

- A **vendor** (Beckhoff TwinCAT) is compatible with IronPLC through a
  **profile** (its dialect, its behavior policies and its base set)
  and, optionally, the **vendor compatibility libraries** (POUs emulating its
  runtime) that a project references.
- A **profile** = one **dialect** + one alternative of every **behavior
  policy** + one **base set**. Each of the three has options of its
  own that override the profile's choice.
- A **dialect** = an **edition** baseline + a set of **extensions**, each turned
  on by a **flag**. A dialect selects no policy and declares no function.
- A **compatibility library** adds names to the **base set**; it never
  replaces one.
- A **standard** program uses no extensions; it loads in any conformant tool.
  A program that uses extensions loads in the vendor(s) whose dialect includes
  them — never in a hypothetical "IronPLC dialect" ([ADR-0036](../adrs/0036-no-ironplc-dialect.md)).
- A program compiled under the `twincat` profile *parses* like TwinCAT,
  *behaves* like TwinCAT where the standard is silent, and has the functions
  and function blocks TwinCAT has with no library reference.

---

## Naming rules (quick reference)

| Say this | Not this | Because |
|---|---|---|
| dialect | vendor dialect | "dialect" already means the accepted syntax |
| extension / language extension | vendor extension, dialect extension | an extension is a syntax feature, not a company or a dialect |
| dialect flag / `--allow-*` flag | vendor flag, vendor-extension flag | the flag gates syntax |
| behavior policy / `--policy-*` selection | policy flag, runtime setting, VM option | a policy selects an operation's documented behavior at compile time; it does not gate syntax and is not a runtime setting |
| profile | configuration, target, dialect (for the whole selection) | a dialect is only the language; `CONFIGURATION` is an IEC 61131-3 language element; a target is what a backend emits |
| non-standard syntax | vendor syntax | it's about the standard, not a vendor |
| vendor toolchain / vendor files / vendor library | *(keep — correct)* | these really are about the product/runtime |
| vendor compatibility library / vendor shim | dialect compatibility library | a dialect has no runtime to emulate |

**Preserved verbatim (external, do not rename):** names defined by the PLCopen /
IEC TC6 XML schema — `vendor`, `vendorElement`, "Vendor specific" — in
`compiler/resources/schemas/tc6_xml_v201.xsd` and the grammar that mirrors it.
These are externally-defined identifiers, not IronPLC vocabulary.

---

## Maintaining this file

- **Add a term the moment it crystallizes.** If a session or PR coins a new
  concept, define it here before it spreads.
- **Challenge conflicts on sight.** When wording in code or docs contradicts a
  definition here, that is a bug to fix, not a variation to tolerate.
- **New syntax feature?** It is an *extension* (a *language extension* when the
  bare word is ambiguous); describe it by the syntax it adds and record which
  dialects enable it in the dialect table. See
  [Syntax Support Guide](syntax-support-guide.md).
