# Library Interface Spec: Tc2_Standard

Clean-room interface spec for IronPLC's `Tc2_Standard` library definition,
authored per the
[Compatibility Library Authoring policy](../../steering/compatibility-library-authoring.md)
from the public Beckhoff documentation listed under *Allowed inputs used*.
This commit is the durable record of *what was authored from what*: it is
merged as its own non-squashed git entry before the definition that cites it,
and the definition is written from this document alone.

`Tc2_Standard` is a library definition, not an ST library
([ADR-0074](../../adrs/0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md),
[design](../base-sets-and-library-definitions.md)): every member it declares
runs one of IronPLC's own operations, so this spec records interfaces only,
and the behavior each member has is the operation's.

## What this library models

Beckhoff's TwinCAT 3 PLC library `Tc2_Standard` declares the IEC 61131-3
standard function blocks and string functions under Beckhoff's own
declarations. A TwinCAT project has these names only when it references the
library (the maintainer, 2026-12-18). Its declarations differ from IEC
61131-3's:

- the string functions take and return `STRING(255)` (`WSTRING(255)` for the
  `W` forms) where IEC 61131-3 declares them over `ANY_STRING`;
- their inputs have Beckhoff's names (`STR`, `STR1`, `SIZE`, `POS`), not IEC
  61131-3's (`IN`, `IN1`, `L`, `P`);
- `CONCAT` takes exactly two inputs, where IEC 61131-3 declares it extensible;
- the bistables' inputs are `SET`/`RESET1` and `SET1`/`RESET`, not `S`/`R1`
  and `S1`/`R`;
- the counters count in `WORD`, where IEC 61131-3's `CTU`, `CTD` and `CTUD`
  count in `INT`.

The manual describes version 1.3.4 of the library (2026-04-08).

## Allowed inputs used

Public Beckhoff Information System pages only (names, declarations and the
described behavior; no vendor implementation source, no exported `.library`
files, no IEC standard text). Each page was fetched from
`https://infosys.beckhoff.com/content/1033/tcplclib_tc2_standard/` on
2026-12-20:

| Member | Page |
|---|---|
| Manual title page | `index.html` |
| `RS` | `74394507.html` |
| `SR` | `74396043.html` |
| `CTD` | `74398987.html` |
| `CTU` | `74400523.html` |
| `CTUD` | `74402059.html` |
| `TOF` | `74405003.html` |
| `TON` | `74406539.html` |
| `TP` | `74408075.html` |
| `LTOF`, `LTON`, `LTP` (listed only) | `2260728203.html` |
| `F_TRIG` | `74390027.html` |
| `R_TRIG` | `74391563.html` |
| `CONCAT` | `74411019.html` |
| `DELETE` | `74412555.html` |
| `FIND` | `74414091.html` |
| `INSERT` | `74415627.html` |
| `LEFT` | `74417163.html` |
| `LEN` | `74418699.html` |
| `MID` | `74420235.html` |
| `REPLACE` | `74421771.html` |
| `RIGHT` | `74423307.html` |
| `WCONCAT` | `2260750603.html` |
| `WDELETE` | `2260752907.html` |
| `WFIND` | `2260754827.html` |
| `WINSERT` | `2260756747.html` |
| `WLEFT` | `2260771467.html` |
| `WLEN` | `2260773387.html` |
| `WMID` | `2260775307.html` |
| `WREPLACE` | `2260777227.html` |
| `WRIGHT` | `2260779147.html` |
| Library version constant | `74426251.html` |

The manual's table of contents groups the members as: function blocks
(bistable, counter, timer, timer (`LTIME`), trigger), string functions, string
functions (`WSTRING`), and global constants. The members above are all of
them; it declares no data types.

## Interface

Each declaration below gives the documented names, their order and their
types, which a definition entry matches exactly. The documentation writes a
string's length in parentheses, `STRING(255)`; this spec does too. It is the
same type as IEC 61131-3's `STRING[255]`: a string of at most 255
characters.

### Function blocks

| Block | Inputs, in order | Outputs, in order |
|---|---|---|
| `RS` | `SET : BOOL`, `RESET1 : BOOL` | `Q1 : BOOL` |
| `SR` | `SET1 : BOOL`, `RESET : BOOL` | `Q1 : BOOL` |
| `CTU` | `CU : BOOL`, `RESET : BOOL`, `PV : WORD` | `Q : BOOL`, `CV : WORD` |
| `CTD` | `CD : BOOL`, `LOAD : BOOL`, `PV : WORD` | `Q : BOOL`, `CV : WORD` |
| `CTUD` | `CU : BOOL`, `CD : BOOL`, `RESET : BOOL`, `LOAD : BOOL`, `PV : WORD` | `QU : BOOL`, `QD : BOOL`, `CV : WORD` |
| `TON` | `IN : BOOL`, `PT : TIME` | `Q : BOOL`, `ET : TIME` |
| `TOF` | `IN : BOOL`, `PT : TIME` | `Q : BOOL`, `ET : TIME` |
| `TP` | `IN : BOOL`, `PT : TIME` | `Q : BOOL`, `ET : TIME` |
| `R_TRIG` | `CLK : BOOL` | `Q : BOOL` |
| `F_TRIG` | `CLK : BOOL` | `Q : BOOL` |

What each does, in this spec's words:

- `RS`: `Q1` becomes `NOT RESET1 AND (Q1 OR SET)`, so reset wins.
- `SR`: `Q1` becomes `(NOT RESET AND Q1) OR SET1`, so set wins.
- `CTU`: `RESET` sets `CV` to 0. Each rising edge of `CU` adds one to `CV`.
  `Q` is `TRUE` while `CV` is at least `PV`.
- `CTD`: `LOAD` sets `CV` to `PV`. Each rising edge of `CD` subtracts one
  from `CV` while `CV` is above 0. `Q` is `TRUE` while `CV` is 0.
- `CTUD`: `RESET` sets `CV` to 0 and `LOAD` sets it to `PV`. A rising edge of
  `CU` adds one, and a rising edge of `CD` subtracts one while `CV` is above
  0. `QU` is `TRUE` while `CV` is at least `PV`, and `QD` while `CV` is 0.
- `TON`: `Q` turns `TRUE` once `IN` has been `TRUE` for `PT`. `ET` counts the
  time since `IN` rose, up to `PT`, and is 0 while `IN` is `FALSE`.
- `TOF`: `Q` is `TRUE` while `IN` is `TRUE`, and turns `FALSE` once `IN` has
  been `FALSE` for `PT`. `ET` counts the time since `IN` fell, up to `PT`.
- `TP`: a rising edge of `IN` starts a pulse. `Q` is `TRUE` for `PT` whatever
  `IN` does meanwhile, and `ET` counts the time since the pulse started.
- `R_TRIG` and `F_TRIG`: `Q` is `TRUE` for one call after `CLK` rises (for
  `R_TRIG`) or falls (for `F_TRIG`), and `FALSE` otherwise.

That is IEC 61131-3's behavior for each block, so the definition's entries run
IronPLC's operations for them. The documentation does not say what `F_TRIG`
reports on its first call when `CLK` is `FALSE`. IronPLC's
`--policy-f-trig-first-call` decides that, whichever declaration names the
block ([behavior-policies.md](../behavior-policies.md)).

### String functions

| Function | Inputs, in order | Returns |
|---|---|---|
| `CONCAT` | `STR1 : STRING(255)`, `STR2 : STRING(255)` | `STRING(255)` |
| `DELETE` | `STR : STRING(255)`, `LEN : INT`, `POS : INT` | `STRING(255)` |
| `FIND` | `STR1 : STRING(255)`, `STR2 : STRING(255)` | `INT` |
| `INSERT` | `STR1 : STRING(255)`, `STR2 : STRING(255)`, `POS : INT` | `STRING(255)` |
| `LEFT` | `STR : STRING(255)`, `SIZE : INT` | `STRING(255)` |
| `LEN` | `STR : STRING(255)` | `INT` |
| `MID` | `STR : STRING(255)`, `LEN : INT`, `POS : INT` | `STRING(255)` |
| `REPLACE` | `STR1 : STRING(255)`, `STR2 : STRING(255)`, `L : INT`, `P : INT` | `STRING(255)` |
| `RIGHT` | `STR : STRING(255)`, `SIZE : INT` | `STRING(255)` |

Every input order is IEC 61131-3's order for the same function, so no entry
needs an operand number.

What each does, in this spec's words (positions count from 1):

- `CONCAT`: `STR2` appended to `STR1`.
- `DELETE`: `STR` with `LEN` characters removed, starting at position `POS`.
- `FIND`: the position at which `STR2` first occurs in `STR1`, or 0 when it
  does not occur.
- `INSERT`: `STR2` inserted into `STR1` after position `POS`.
- `LEFT`: the first `SIZE` characters of `STR`.
- `LEN`: the number of characters in `STR`.
- `MID`: `LEN` characters of `STR`, starting at position `POS`.
- `REPLACE`: `STR1` with `L` characters, starting at position `P`, replaced
  by `STR2`.
- `RIGHT`: the last `SIZE` characters of `STR`.

That is IEC 61131-3's behavior for each function. The documentation does not
say what happens at the edges, such as a position past the end of the string.
Where TwinCAT's result differs from IronPLC's there, the difference is a
behavior policy (ADR-0049), not part of this spec.

### String functions (`WSTRING`)

Each `W` function is the function of the same name without the `W`, over
`WSTRING(255)` instead of `STRING(255)`. The `INT` inputs and results are the
same.

| Function | Inputs, in order | Returns |
|---|---|---|
| `WCONCAT` | `STR1 : WSTRING(255)`, `STR2 : WSTRING(255)` | `WSTRING(255)` |
| `WDELETE` | `STR1 : WSTRING(255)`, `LEN : INT`, `POS : INT` | `WSTRING(255)` |
| `WFIND` | `STR1 : WSTRING(255)`, `STR2 : WSTRING(255)` | `INT` |
| `WINSERT` | `STR1 : WSTRING(255)`, `STR2 : WSTRING(255)`, `POS : INT` | `WSTRING(255)` |
| `WLEFT` | `STR : WSTRING(255)`, `SIZE : INT` | `WSTRING(255)` |
| `WLEN` | `STR : WSTRING(255)` | `INT` |
| `WMID` | `STR : WSTRING(255)`, `LEN : INT`, `POS : INT` | `WSTRING(255)` |
| `WREPLACE` | `STR1 : WSTRING(255)`, `STR2 : WSTRING(255)`, `L : INT`, `P : INT` | `WSTRING(255)` |
| `WRIGHT` | `STR : WSTRING(255)`, `SIZE : INT` | `WSTRING(255)` |

`WDELETE`'s first input is `STR1` in its declaration, though its description
calls it `STR` (see *Inconsistencies in the documentation*).

### Global constants

| Name | Type |
|---|---|
| `stLibVersion_Tc2_Standard` | `ST_LibVersion` |

A `VAR_GLOBAL CONSTANT` holding the library's version. `ST_LibVersion` is
specified in [tc2-builtins.md](tc2-builtins.md).

## Members left out for now

The maintainer decided on 2026-12-20 that the first definition leaves out:

- `stLibVersion_Tc2_Standard`: a library definition cannot declare a
  constant (ADR-0074, decision 17).
- `LTON`, `LTOF` and `LTP`, the timers over `LTIME`: IronPLC has no
  operation for them (ADR-0074, decision 19). The manual lists them under
  *Timer (`LTIME`)*. Their declarations were not read for this spec, and are
  to be specified when they are added.

Both stay undeclared with `Tc2_Standard` activated until a later change adds
them.

## Inconsistencies in the documentation

Where a page contradicts itself, this spec follows the declaration, which is
what a compiler checks a call against:

- **`WDELETE`'s first input** is `STR1` in the declaration and `STR` in the
  description. This spec uses `STR1`. Every other one-string function
  (`DELETE`, `WLEFT`, `WLEN`, `WMID`, `WRIGHT`) names it `STR`, so this is the
  most likely to be a documentation error; see *Open questions*.
- **`TOF`'s `ET`** is `TIME` in the declaration and `BOOL` in the table of
  outputs. This spec uses `TIME`, as `TON` and `TP` have it.
- **`TON`'s `PT`** appears twice in the table of inputs; the declaration has it
  once.
- Some of the examples on the `W` pages do not match their own results
  (`WINSERT`, `WREPLACE`, `WCONCAT`). The examples are not part of the
  interface; the test vectors below use the non-`W` pages' examples, whose
  results agree with the described behavior.

## Notes for the definition

Not part of the vendor interface; recorded so the definition PR does not have
to rederive them.

| Members | IronPLC operation |
|---|---|
| `RS`, `SR`, `TON`, `TOF`, `TP`, `R_TRIG`, `F_TRIG` | the standard block of the same name; the bistables' fields map by position (`SET` to `S`, `RESET1` to `R1`; `SET1` to `S1`, `RESET` to `R`) |
| `CTU`, `CTD`, `CTUD` | the standard block of the same name, counting in `WORD` (ADR-0074 decision 20); the fields map by position (`RESET` to `R`, `LOAD` to `LD`) |
| the nine string functions | the string operation of the same name, at `STRING(255)` |
| the nine `W` functions | the string operation of the name without `W`, at `WSTRING(255)` |

## Test vectors

With `Tc2_Standard` activated, from the documentation's examples:

| Call | Result |
|---|---|
| `LEN('SUSI')` | `4` |
| `CONCAT('SUSI', 'WILLI')` | `'SUSIWILLI'` |
| `DELETE('SUXYSI', 2, 3)` | `'SUSI'` |
| `FIND('SUXYSI', 'XY')` | `3` |
| `INSERT('SUSI', 'XY', 2)` | `'SUXYSI'` |
| `LEFT('SUSI', 3)` | `'SUS'` |
| `MID('SUSI', 2, 2)` | `'US'` |
| `REPLACE('SUXYSI', 'K', 2, 2)` | `'SKYSI'` |
| `RIGHT('SUSI', 3)` | `'USI'` |
| `WLEN("SUSI")` | `4` |
| `WMID("SUSI", 2, 2)` | `"US"` |

And from the declarations:

| Program | Result |
|---|---|
| `LEN(STR := s)` | binds |
| `CONCAT(STR1 := a, STR2 := b)` | binds |
| `CONCAT(a, b, c)` | P4018: `CONCAT` takes two inputs |
| `LEFT(STR := s, SIZE := 3)` | binds |
| `x : RS; x(SET := a, RESET1 := b);` | binds; `x.Q1` is `NOT b AND (x.Q1 OR a)` |
| `LEN(s)`, where `s` holds 300 characters | `255`: the argument is converted to `STRING(255)` first |
| `c : CTD; c(CD := TRUE, LOAD := TRUE, PV := 50000);` | `c.CV` is `50000`: the counter counts in `WORD` |

## Open questions

- **Does TwinCAT accept the IEC 61131-3 input names**, as in `LEN(IN := s)`,
  when `Tc2_Standard` is referenced? The documentation does not say. ADR-0074
  fact 1; a two-line test in TwinCAT XAE settles it. Until then, IronPLC
  assumes TwinCAT rejects them (the maintainer, 2026-12-21).
- **`WDELETE`'s first input**: `STR1`, as declared, or `STR`, as described?
  The same test settles it.

## Non-affiliation

IronPLC is an independent open-source project. It is not affiliated with,
endorsed by, or sponsored by any third party. The name `Tc2_Standard` is used
nominatively: it records whose interface the definition mirrors.

## Clearance

No licensed copy of a vendor implementation was available or consulted. The
declarations above come only from the public documentation listed under
*Allowed inputs used*.
