# Library Interface Spec: Tc2_BuiltIns

Clean-room interface/behavior spec for the bundled `Tc2_BuiltIns`
compatibility library, authored per the
[Compatibility Library Authoring policy](../../steering/compatibility-library-authoring.md).
This commit is the durable record of *what was authored from what*: it precedes
the implementation and is merged as its own non-squashed git entry.

> The `twincat` base set now declares what this spec describes, and
> `Tc2_BuiltIns` is no longer a bundled library or activated implicitly. See
> [Base Sets and Library Definitions](../base-sets-and-library-definitions.md).

## What this library models

TwinCAT 3 makes a set of names available to **every** PLC project with no
library reference in the `.plcproj` — the built-in (compiler-operator) surface.
Beckhoff documents these as *operators* in the TwinCAT 3 PLC introduction
(`tc3_plc_intro`), not in any library manual, and states that operators are
implicitly known throughout a project. `Tc2_BuiltIns` is IronPLC's handle for
that implicit surface. It also carries data types that the TwinCAT 3 PLC
introduction documents outside any library manual and that TwinCAT projects use
without a library reference of their own (`ST_LibVersion`, below), so that:

- a TwinCAT project using these names compiles in IronPLC with no edits and no
  stated reference (the library activates implicitly on `.plcproj` discovery),
  and
- code written in IronPLC against this library compiles unchanged in TwinCAT,
  because TwinCAT always provides these names.

The library ships only names that are **not** part of the IEC 61131-3 standard
surface the compiler already seeds (per
[ADR-0042](../../adrs/0042-library-functions-over-compiler-intrinsics.md),
vendor-defined names are always library functions).

## Allowed inputs used

Public Beckhoff InfoSys documentation only (behavior, names, signatures — no
vendor implementation source, no exported `.library` files, no IEC standard
text):

- TwinCAT 3 PLC: Boolean conversion operators —
  `https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529047435.html`
- TwinCAT 3 PLC: Type conversion operators (overview) —
  `https://infosys.beckhoff.com/content/1033/tc3_plc_intro/3998090635.html`
- TwinCAT 3 PLC: Operators (implicitly known throughout the project) —
  `https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528853899.html`
- TwinCAT 3 PLC: `ST_LibVersion` data type —
  `https://infosys.beckhoff.com/english.php?content=../content/1033/tc3_plc_intro/714823819.html&id=`.
  The project owner read this page and supplied its content (the declaration
  and the member descriptions) as the documentation input for the
  `ST_LibVersion` section below; the page was not fetched while writing this
  specification. The page names no library, so the project owner decided that
  the type belongs in this implicitly activated library.

## Interface and behavior

### `BOOL_TO_STRING`

```
FUNCTION BOOL_TO_STRING : STRING
VAR_INPUT
    IN : BOOL;
END_VAR
```

Behavior (dictated by the documented conversion result — the body has
essentially one expression, Tier A/B under the authoring policy):

| Input | Result |
|-------|--------|
| `TRUE` | `'TRUE'` |
| `FALSE` | `'FALSE'` |

Notes:

- The result is the five-character/four-character uppercase word, not `'1'` /
  `'0'` (the numeric forms apply to `BOOL_TO_<number>` conversions, per the
  Boolean-conversion documentation).
- The result type is the default `STRING`; no truncation concerns arise
  (maximum result length 5).
- The body is IronPLC-authored ST (`IF IN THEN … 'TRUE' … ELSE … 'FALSE'`),
  a different medium than a compiler operator, so the output structurally
  cannot copy a vendor source expression.

### `ST_LibVersion` — version record of a PLC library

#### Purpose

The vendor documentation describes `ST_LibVersion` as the structure that
records the version of a PLC library, and says each library holds one global
instance of it. TwinCAT library projects declare such an instance for
themselves, for example a `VAR_GLOBAL CONSTANT` of type `ST_LibVersion`
initialized with the library's own version. IronPLC provides the type so that
those declarations resolve; it declares no instance of its own.

#### Declaration

```iecst
TYPE ST_LibVersion :
STRUCT
    iMajor    : UINT;
    iMinor    : UINT;
    iBuild    : UINT;
    iRevision : UINT;
    nFlags    : DWORD;
    sVersion  : STRING[23];
END_STRUCT
END_TYPE
```

The type name, the six member names, their order and their types are the
documented interface and are matched exactly, so that vendor source declaring
an `ST_LibVersion` variable, reading or writing its members by name, or
initializing it with a structure initializer resolves unchanged. The
documentation writes the length of `sVersion` in parentheses, `STRING(23)`;
this specification writes it in the IEC 61131-3 form `STRING[23]`, which
declares the same type: a string of at most 23 characters.

Meaning of the members, in this specification's words:

| Member | Meaning |
|---|---|
| `iMajor` | major part of the version number |
| `iMinor` | minor part of the version number |
| `iBuild` | build part of the version number |
| `iRevision` | revision part of the version number |
| `nFlags` | whether the library is enabled: `1` when it is, `0` when it is not |
| `sVersion` | the whole version written as text |

#### Behavior (normative)

`ST_LibVersion` is data only. IronPLC defines:

1. **Declaration order.** Members are laid out in the order above.
2. **Default initial value.** Every member takes its type's default: the four
   `UINT` members and `nFlags` are `0`, and `sVersion` is the empty string
   `''`. The declaration gives no member an initial value of its own.
3. **No validation.** Members accept any value of their type. The meaning of
   `nFlags` above is documentation only: IronPLC does not restrict it to `0`
   or `1`, does not relate `sVersion` to the numeric members, and produces no
   diagnostic for any value.
4. **Activation.** The type is part of `Tc2_BuiltIns` and is available exactly
   when that library is: implicitly in every discovered TwinCAT project, or
   with `--library Tc2_BuiltIns`. Without the library the name is undeclared.

#### Test vectors

| Program | Result |
|---|---|
| `VAR v : ST_LibVersion; END_VAR` (no assignment) | `iMajor`, `iMinor`, `iBuild`, `iRevision` and `nFlags` read `0`; `sVersion` reads `''` |
| `v.iMajor := 1; v.iMinor := 2; v.iBuild := 3; v.iRevision := 4; v.nFlags := 1; v.sVersion := '1.2.3.4';` | each member reads back the value assigned to it |
| `VAR_GLOBAL CONSTANT v : ST_LibVersion := (iMajor := 0, iMinor := 5, iBuild := 0, iRevision := 0, nFlags := 1, sVersion := '0.5.0'); END_VAR` | the members read `0`, `5`, `0`, `0`, `1` and `'0.5.0'` |
| source declaring `v : ST_LibVersion` with `Tc2_BuiltIns` **not** activated | fails analysis: the type is undeclared |
| user source declaring and initializing an `ST_LibVersion` variable, through `plc2plc` | round-trips unchanged |

## Non-affiliation

IronPLC is an independent open-source project. It is not affiliated with,
endorsed by, or sponsored by any third party. The `vendor` manifest field is
nominative — it records whose interface this library mirrors.

## Clearance

No licensed copy of a vendor implementation was available or consulted; the
behavior tables and the `ST_LibVersion` declaration above derive solely from
the public documentation listed under *Allowed inputs used*.
