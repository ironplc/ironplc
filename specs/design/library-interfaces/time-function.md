# Library Interface Spec: The Vendor Function `TIME()`

Clean-room interface spec of the function `TIME()`, which CODESYS, TwinCAT and
RuSTy each have and IEC 61131-3 does not. It is authored per the
[Compatibility Library Authoring policy](../../steering/compatibility-library-authoring.md)
and [Base Set Authoring](../../steering/base-set-authoring.md) from the public
pages listed under *Allowed inputs used*. This commit is the durable record of
*what was authored from what*: it is a git entry of its own, before the base
sets gain the function.

## Allowed inputs used

Published vendor documentation only, fetched on 2026-12-25. No vendor
implementation source was read, and no IEC standard text was used.

| Product | Page |
|---|---|
| CODESYS | Functions, *TIME() function*: `https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_operands_functions.html` |
| TwinCAT 3 | Functions, *TIME() Function*: `https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529365899.html` |
| RuSTy | Standard Library, *Families*: `https://plc-lang.github.io/rusty/user/reference/standard-library.html` |
| RuSTy | Time and Date: `https://plc-lang.github.io/rusty/user/language/time.html` |

## Interface

In all three products `TIME` takes no input and returns a `TIME`:

```
FUNCTION TIME : TIME
```

## Meaning

- **CODESYS.** The time in milliseconds since the system started. The value is
  32 bits wide, and starts again at 0 after an overflow.
- **TwinCAT.** A value with no absolute reference point, for relative
  measurement: the difference between two results is the time between the two
  calls. The page's example measures a `TON` of five seconds with two calls,
  and gives the difference as `T#5s`. The function is described in the PLC
  introduction, not in a library's manual, and the page names no library.
- **RuSTy.** The time since midnight. The function is in the standard library,
  `iec61131std`.

## What the pages do not say

- CODESYS and TwinCAT: whether two calls in one scan can return different
  values.
- RuSTy: which time zone's midnight, the resolution, and what a difference
  across midnight gives. The manual counts `DATE` and `DATE_AND_TIME` from
  1970-01-01 UTC, and states no other time zone. It says that `TIME` is an
  unsigned count of milliseconds, 32 bits wide.

## Clearance

No licensed copy of CODESYS or TwinCAT was available to compare against.
RuSTy's source is public, and it was deliberately not compared against.
