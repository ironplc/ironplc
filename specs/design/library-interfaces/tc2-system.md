# Library Interface Spec: Tc2_System

Clean-room interface spec for members of IronPLC's `Tc2_System` library,
authored per the
[Compatibility Library Authoring policy](../../steering/compatibility-library-authoring.md)
from the public Beckhoff documentation listed under *Allowed inputs used*.
This commit is the durable record of *what was authored from what*: it is
merged as its own non-squashed git entry before the library change that cites
it, and that change is written from this document alone.

## What this spec models

Beckhoff's TwinCAT 3 PLC library `Tc2_System` declares the TwinCAT system
functions and function blocks that IEC 61131-3 does not: ADS communication,
file access, the event logger, memory functions, CPU and task information,
and the constants and data types they use. A TwinCAT project has these names
only when it references the library. The manual describes version 1.17.3 of
the library (2026-04-10).

IronPLC's bundled `Tc2_System` declares only the constant `PI` today. This
spec adds the members that [TcUnit](https://github.com/tcunit/TcUnit) 1.3.1
uses, found by searching TcUnit's and the TcUnit-Verifier's source for every
name the manual lists. No other `Tc2_System` name occurs in either. The
library has many more members; each is specified when it is added.

## Allowed inputs used

Public Beckhoff Information System pages only (names, declarations and the
described behavior; no vendor implementation source, no exported `.library`
files, no IEC standard text). Each page was fetched from
`https://infosys.beckhoff.com/content/1033/tcplclib_tc2_system/` on
2026-12-25:

| Member | Page |
|---|---|
| Manual title page | `index.html` |
| Overview (list of function blocks and functions) | `30862219.html` |
| Constants (`ADSLOG_MSGTYPE_*`, `MAX_STRING_LENGTH`, `PI`) | `31084171.html` |
| `T_MaxString` | `31062795.html` |
| `MEMCPY` | `31041163.html` |
| `MEMSET` | `31042699.html` |
| `ADSLOGSTR` | `31033611.html` |
| `GETCPUCOUNTER` | `30963979.html` |
| `GETCURTASKINDEX` | `30957963.html` |

## Interface

The documentation writes a string's length in parentheses, `STRING(255)`;
this spec does too. It is the same type as IEC 61131-3's `STRING[255]`.

### Data types

```
TYPE T_MaxString : STRING(MAX_STRING_LENGTH); END_TYPE
```

A string of the largest length the library's string functions handle. The
page says longer strings are allowed elsewhere, but the string functions are
limited to 255 characters.

The library's source writes the length in brackets,
`STRING[MAX_STRING_LENGTH]`: IronPLC parses a bundled library's files with
no dialect extensions, and the parenthesis form is one.

The page does not give the type's size in bytes. `SIZEOF(T_MaxString)` is
256 by IronPLC's own rule for a `STRING(n)`, `n + 1` bytes
([pointer-memory-model.md](../pointer-memory-model.md)), not by a documented
fact.

### Global constants

| Name | Type | Value |
|---|---|---|
| `MAX_STRING_LENGTH` | `UDINT` | `255` |
| `ADSLOG_MSGTYPE_HINT` | `DWORD` (IronPLC's choice) | `16#01` |
| `ADSLOG_MSGTYPE_WARN` | `DWORD` (IronPLC's choice) | `16#02` |
| `ADSLOG_MSGTYPE_ERROR` | `DWORD` (IronPLC's choice) | `16#04` |
| `ADSLOG_MSGTYPE_LOG` | `DWORD` (IronPLC's choice) | `16#10` |
| `ADSLOG_MSGTYPE_MSGBOX` | `DWORD` (IronPLC's choice) | `16#20` |
| `ADSLOG_MSGTYPE_RESOURCE` | `DWORD` (IronPLC's choice) | `16#40` |
| `ADSLOG_MSGTYPE_STRING` | `DWORD` (IronPLC's choice) | `16#80` |

`MAX_STRING_LENGTH`'s type is given on the `T_MaxString` page. The constants
page gives the `ADSLOG_MSGTYPE_*` values but not their type. They are masks
that a program ORs together and passes as `ADSLOGSTR`'s `msgCtrlMask`, which
is a `DWORD`. IronPLC declares them `DWORD` for that reason: an OR of two of
them, a comparison with a `DWORD` variable and an argument to `msgCtrlMask`
then need no conversion. The type is not a documented fact; see *Open
questions*.

### Functions

| Function | Inputs, in order | Returns |
|---|---|---|
| `MEMCPY` | `destAddr : PVOID`, `srcAddr : PVOID`, `n : UDINT` | `UDINT` |
| `MEMSET` | `destAddr : PVOID`, `fillByte : USINT`, `n : UDINT` | `UDINT` |
| `ADSLOGSTR` | `msgCtrlMask : DWORD`, `msgFmtStr : T_MaxString`, `strArg : T_MaxString` | `DINT` |

What each does, in this spec's words:

- `MEMCPY`: copies `n` bytes from the memory that starts at `srcAddr` to the
  memory that starts at `destAddr`. It returns 0 when `destAddr` or `srcAddr`
  is 0 or `n` is 0, and otherwise `n`. What it does when the two areas overlap
  is undefined.
- `MEMSET`: sets `n` bytes, starting at `destAddr`, to `fillByte`. It returns
  0 when `destAddr` is 0 or `n` is 0, and otherwise `n`.
- `ADSLOGSTR`: logs a message. `msgFmtStr` is the message, and `strArg` is
  inserted where the message holds `%s`. `msgCtrlMask` says the message's
  type (hint, warning or error) and where it goes (the log, a message box).
  The message is limited to 253 characters. The result is 0 on success and an
  error code otherwise. The page says to call it on an edge, not every cycle.

Both memory functions take byte addresses: `ADR(x)` in TwinCAT is the byte
address of `x`, as a `PVOID`.

### Function blocks

| Block | Inputs | Outputs, in order |
|---|---|---|
| `GETCPUCOUNTER` | none | `cpuCntLoDW : UDINT`, `cpuCntHiDW : UDINT` |
| `GETCURTASKINDEX` | none | `index : BYTE` |

What each does, in this spec's words:

- `GETCPUCOUNTER`: reads a counter in units of 100 ns, as a relative 64-bit
  integer. `cpuCntLoDW` holds its least significant 4 bytes and `cpuCntHiDW`
  its most significant 4 bytes. The value is refreshed on each call.
- `GETCURTASKINDEX`: `index` is the index of the task the block is called
  from, 1 to 4 according to the page. The page marks the block as outdated in
  favor of the function `GETCURTASKINDEXEX`, which is not specified here.

## How TcUnit uses them

Recorded so the library change does not have to re-derive it. Counts are
uses in TcUnit 1.3.1 and its Verifier together.

| Member | Uses | How |
|---|---|---|
| `T_MaxString` | 263 | Variables, inputs and results, including `TEST`'s input |
| `MEMCPY` | 82 | `MEMCPY(ADR(a), ADR(b), SIZEOF(a))` between byte buffers; from an `ANY` input's `pValue` into a string or scalar; into the members of a union |
| `MEMSET` | 2 | `MEMSET(ADR(Buffer), 0, SIZEOF(Buffer))` |
| `ADSLOG_MSGTYPE_ERROR`, `_HINT`, `_WARN` | 37 | `msgCtrlMask` values |
| `ADSLOGSTR` | 5 | Called once, from TcUnit's message queue (`FB_AdsLogStringMessageFifoQueue`); the other uses are comments. The result goes to a `VAR_TEMP` that nothing reads |
| `GETCPUCOUNTER` | 4 | Durations of tests and suites |
| `GETCURTASKINDEX` | 4 | An index into `TwinCAT_SystemInfoVarList._TaskInfo`, which TwinCAT generates and is not part of `Tc2_System` |

TcUnit writes `T_MaxString` without a library prefix everywhere. Other
public TwinCAT projects also write it with one, found by a code search on
GitHub on 2026-12-29. These are usage, not inputs to the interface above:

| Written as | Seen in |
|---|---|
| `Tc2_System.T_MaxString` | [TcControl](https://github.com/rruiter87/TcControl/blob/HEAD/TcControl/TcControl/InstancePath.TcPOU), [FB_CaseStateMachine](https://github.com/FellowWithLaptop/FB_CaseStateMachine/blob/HEAD/SystemManager/PLC/FB_CaseStateMachine.TcPOU), [log4TC](https://github.com/mbc-engineering/log4TC/blob/HEAD/source/TwinCat_Lib/log4tc/log4tc/mbc_Log4TC/POUs/F_InternalLog.TcPOU), [TwinCAT.OpenFramework](https://github.com/trofimich/TwinCAT.OpenFramework/blob/HEAD/Sources/TwinCAT.OpenFramework.FileSystem/PathHelper.TcPOU) |
| `STRING(Tc2_System.MAX_STRING_LENGTH)` | [TwinCAT.OpenFramework](https://github.com/trofimich/TwinCAT.OpenFramework/blob/HEAD/Sources/TwinCAT.OpenFramework.Temporary/Communication/OPC_UA/OpcUaCommunicator.TcPOU) |
| `Tc2_Utilities.T_MaxString` | [log4TC](https://github.com/mbc-engineering/log4TC/blob/HEAD/source/TwinCat_Lib/log4tc/log4tc/mbc_Log4TC/POUs/F_LogTArg.TcPOU), [tc-otel](https://github.com/pirminbleiker/tc-otel/blob/HEAD/source/TwinCat_Lib/tc-otel/tc-otel/TcOtel/POUs/Logs/FB_LogEntry.TcPOU) |

No project was found writing `Tc2_Standard.T_MaxString`. The prefix
`Tc2_Utilities` names a library that does not declare the type; whether
TwinCAT accepts it through `Tc2_Utilities`' own reference to `Tc2_System` was
not established. IronPLC reports it as a prefix that does not name the
declaring library, as it does any prefix through a library's own references
([base-sets-and-library-definitions.md](../base-sets-and-library-definitions.md),
*Non-goals*).

## What IronPLC implements

IronPLC has no TwinCAT logger and no message box. Its `ADSLOGSTR` does
nothing a program or a user can see, for every `msgCtrlMask`, `ADSLOG_MSGTYPE_MSGBOX`
included, and returns `0`, the documented result on success. A program sees
what it sees on a controller where the call succeeds: the result `0` and no
variable changed. Only the logger entry or the dialog, which are outside the
program, are missing. No diagnostic reports the call.

[Using TcUnit with IronPLC](../tcunit-support.md) proposes that a future test
command write each logged message to standard output. That would change the
body, not the interface above.

## Inconsistencies in the documentation

- **`MEMSET`'s declaration** is written `MEMSET FUNCTION: UDINT` on its
  page. This spec reads it as `FUNCTION MEMSET : UDINT`, as `MEMCPY`'s page
  writes it.
- **`T_MaxString`'s page** closes the constant list with `ENd_VAR`. The case
  does not matter in IEC 61131-3.

## Inconsistency in IronPLC's own specs

The [`Tc2_Utilities` spec](tc2-utilities.md) called `T_MaxString` "a
`Tc2_Utilities` alias" and "conventionally `STRING(255)`". Neither came from
a documented page. The `T_MaxString` page is in the `Tc2_System` manual and
declares the type as `STRING(MAX_STRING_LENGTH)`. That spec now refers here.

## Open questions

- **The type of the `ADSLOG_MSGTYPE_*` constants.** The documentation does
  not give it. IronPLC declares `DWORD`, which matches `msgCtrlMask`, the only
  input they are passed to. A declaration in TwinCAT XAE settles it.

## Non-affiliation

IronPLC is an independent open-source project. It is not affiliated with,
endorsed by, or sponsored by any third party. The name `Tc2_System` is used
nominatively: it records whose interface the library mirrors.

## Clearance

No licensed copy of a vendor implementation was available or consulted. The
declarations above come only from the public documentation listed under
*Allowed inputs used*.
