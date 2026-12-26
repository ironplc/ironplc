# Bit-String CASE Selector Behind Its Own Flag

status: accepted
date: 2026-12-25

## Context and Problem Statement

IEC 61131-3 (Edition 2, 3.3.2.3) selects a `CASE` on an `ANY_INT` or an
enumeration. A `BYTE`, `WORD`, `DWORD` or `LWORD` is neither, so IronPLC
reported it as P4053 in every dialect. Programs written for CODESYS and
TwinCAT select on them: `CASE state OF` with `state : BYTE`. The OSCAT Basic
library does so in three places, and the TwinCAT sources of the AixOCAT
library do so on a `BYTE` and on a `DWORD`.

What the vendors document:

| Target | The selector | Is a bit string an integer? |
|---|---|---|
| CODESYS | ["Integer variable for the condition"](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_st_instruction_case.html) | Yes: [Integer Data Types](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_datatype_integer.html) lists all four |
| TwinCAT | ["Integer variable for the condition"](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528286347.html) | Yes: [Integer Data Types](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529399691.html) lists all four |
| RuSTy | The [manual](https://plc-lang.github.io/rusty/print.html) says "an integer or an enumeration" | Not settled: it introduces the four as "a sequence of bits", not "a number", but counts those of up to 32 bits among the integers that a `FOR` counter can be |

No page shows a `CASE` on a bit string, and none of this was tried on a vendor's
compiler.

Which dialects accept a bit string as a `CASE` selector?

## Decision Drivers

* **A flag names one rule** (the amendment to
  [ADR-0031](0031-expanded-implicit-type-widening.md), and
  [ADR-0053](0053-bit-string-arithmetic-behind-its-own-flag.md)).
* **IronPLC accepts what a real target accepts, and nothing else**
  ([ADR-0036](0036-no-ironplc-dialect.md)).
* **Programs written for the vendors compile unchanged.**

## Considered Options

* **A** -- Keep rejecting it in every dialect
* **B** -- A flag that accepts it, which no dialect enables
* **C** -- A flag that accepts it, which `codesys` and `twincat` enable
* **D** -- The same flag, which `rusty` enables too

## Decision Outcome

Chosen option: **C**, by the maintainer on 2026-12-25. The flag is
`--allow-bit-string-case-selector`.

* **What it admits.** `BYTE`, `WORD`, `DWORD` and `LWORD`, compared as the
  unsigned integer of their width. That includes any expression of those types,
  and a bitwise operation on untyped literals, which is a bit string.
* **What it does not.** `BOOL`, the reals, the strings and the times stay P4053
  in every dialect.
* **The labels are those of an integer selector.** One that the type cannot
  hold is P2026, and an enumerated value is P4101. A radix-prefixed label
  needs `--allow-radix-case-labels`, whatever the selector is.
* **Without the flag, a bit string is P4133**, which names the flag, and no
  longer P4053.

### Consequences

* Good, because code written for CODESYS and TwinCAT that selects on a bit
  string compiles with their profiles alone.
* Good, because the comparison loses no value. That is what kept the
  conversions of
  [ADR-0079](0079-implicit-integer-conversion-that-may-change-the-value-is-behind-a-flag.md)
  out of every dialect, and it does not apply here.
* Good, because the strict dialects still report what the standard does not
  define, and now name the flag that accepts it.
* Bad, because OSCAT Basic compiled with `--profile rusty` needs the flag as
  well.
* Neutral, because P4053 becomes P4133 for a bit string. The program is
  rejected either way.

## Pros and Cons of the Options

### A -- Keep rejecting it

* Good, because it is what the standard says.
* Bad, because a library written for CODESYS or TwinCAT must be edited to
  compile.

### B -- Enabled by no dialect

* Good, because no document shows a `CASE` on a bit string.
* Bad, because the vendors' pages, read together, say it is accepted, and every
  program that relies on it would have to name the flag.

### C -- Enabled by `codesys` and `twincat`

* Good and bad for the reasons under *Consequences*.

### D -- Enabled by `rusty` too

* Good, because OSCAT was [ported to RuSTy](https://github.com/PLC-lang/oscat),
  and RuSTy's manual counts bit strings as integers in a `FOR`.
* Bad, because its section on `CASE` does not say so.

## More Information

The wording of Edition 3 on the selector was not checked, so
`iec61131-3-ed3` follows Edition 2 here.
