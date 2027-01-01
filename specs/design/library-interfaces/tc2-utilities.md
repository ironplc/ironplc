# Behavior Specification: `Tc2_Utilities` Compatibility Library

This document is the **clean-room behavior specification** for IronPLC's
`Tc2_Utilities` compatibility library. It was authored from the public
Beckhoff InfoSys documentation listed under *References*, per the
[Compatibility Library Authoring policy](../../steering/compatibility-library-authoring.md),
and it is the **sole input** to the implementation: the implementation PR
must be writable from this document alone, consulting no vendor material.
No vendor implementation source, exported `.library` files, or encumbered
third-party source was used as an input to this specification.

IronPLC is an independent open-source project. It is not affiliated with,
endorsed by, or sponsored by any third party. The `Tc2_Utilities` name is
used nominatively: it records whose interface this library mirrors.

## Scope

Nine functions and one data type mirroring Beckhoff's TwinCAT 3
`Tc2_Utilities` PLC library: the formatting function `LREAL_TO_FMTSTR`,
the four hexadecimal formatters `BYTE_TO_HEXSTR`, `WORD_TO_HEXSTR`,
`DWORD_TO_HEXSTR` and `LWORD_TO_HEXSTR`, the string functions `F_LTrim`,
`F_RTrim`, `F_ToLCase` and `F_ToUCase`, and the structure `TIMESTRUCT`.
`LREAL_TO_FMTSTR` resolves its portion of the
stalled contribution in
[#1246](https://github.com/ironplc/ironplc/pull/1246) the way review
directed — as a compatibility library, not a flag-gated stdlib
registration. The hexadecimal formatters are the ones
[TcUnit](https://github.com/tcunit/TcUnit) 1.3.1 calls (see
[*How TcUnit uses them*](#how-tcunit-uses-them)). Other `Tc2_Utilities`
functions and types are out of scope and follow this same process when
added.

`LREAL_TO_FMTSTR` is **not** a general format-string engine. It is a
single, narrow formatter: fixed-point decimal notation with an adjustable
number of decimal places and a round-or-truncate switch. Beckhoff's
`%`-style formatting facility (`FB_FormatString`) is a different POU and
is not specified here.

## Library identity and activation

| Property | Value |
|---|---|
| Package name | `Tc2_Utilities` (directory `compiler/sources/resources/libs/Tc2_Utilities/`) |
| Manifest `vendor` | `Beckhoff Automation GmbH` (nominative) |
| Version | `1.0.0` (`default_version`) |
| Activation | **Reference-activated only**: a `.plcproj` `<PlaceholderReference Include="Tc2_Utilities">` / `<LibraryReference>` entry, or `--library Tc2_Utilities`. |

`Tc2_Utilities` is **not** implicit: real TwinCAT projects state the
dependency in the project file (the
[compatibility-libraries design appendix](../compatibility-libraries.md)
shows a real-world pinned `LibraryReference` for exactly this library), so
IronPLC activates it exactly when a real project would have it in scope.
The manifest carries **no bindings table**: each function is a
fully-defined ST body and the data type is a plain ST type declaration.

### Names the library's bodies need from other libraries

The hexadecimal formatters return `T_MaxString`, and the string functions
take and return it. `Tc2_System` declares it (see the
[`Tc2_System` spec](tc2-system.md)). The string functions write it with
its library prefix, `Tc2_System.T_MaxString`, so the declaration says
which library the type comes from. Under `--profile twincat`, the standard
string functions the bodies call (`CONCAT`, `MID`, and for the string
functions also `LEN`, `LEFT`, `RIGHT` and `FIND`) are declared only when
`Tc2_Standard` is active, because the twincat base set leaves them to
`Tc2_Standard`
([ADR-0075](../../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md)).
A bundled library cannot yet declare that it needs another one, and every
file of an activated library is analyzed whether or not the project calls
its functions. So a project that references `Tc2_Utilities` must reference
`Tc2_System` and, under the twincat profile, `Tc2_Standard` as well, even
if it uses only `LREAL_TO_FMTSTR` or `TIMESTRUCT`. Real TwinCAT projects
that use `Tc2_Utilities` reference both; TcUnit 1.3.1 does. Without them,
the problems are reported inside the library's own source. A project that
referenced `Tc2_Utilities` alone stops compiling when the hexadecimal
formatters are added; the project owner accepted this. It is a known
limitation, tracked as
[#3113](https://github.com/ironplc/ironplc/issues/3113).

Two consequences follow:

- Without `Tc2_System`, `check` fails for the whole library, including a
  program that uses only `LREAL_TO_FMTSTR` or `TIMESTRUCT`.
- The library prefix needs a profile that allows a library prefix on a
  type name (`--allow-qualified-names`; the `twincat`, `codesys` and `oip`
  profiles do). `Tc2_System` already needs a dialect profile for its own
  declarations.

## Implementation medium

Each function is an **ST body** in a library `.st` file. The string
functions (see their section below) may use loops and call the standard
string functions `LEN`, `LEFT`, `RIGHT`, `MID`, `FIND` and `CONCAT`. The
rest of this section is about `LREAL_TO_FMTSTR`.

`LREAL_TO_FMTSTR` is an **ST body** in the library's `.st` file — no VM
builtin, no func_id, no manifest binding. The body may call the typed
compiler intrinsic `__TRUNC(ANY_REAL): ANY_REAL` (merged in
[#1348](https://github.com/ironplc/ironplc/pull/1348)), the standard
string functions (`CONCAT`, `MID`), and standard conversions
(`LREAL_TO_LINT`, which truncates toward zero). All floating-point steps
obey IEEE-754 double-precision (binary64) arithmetic; all digit
production is exact 64-bit integer arithmetic. The edge-case behavior
below follows from that and is **normative**: the implementation must
produce these results, and the end-to-end tests must pin them.

The hexadecimal formatters are ST bodies too, by the project owner's
choice, following `LREAL_TO_FMTSTR`. Their bodies may use the bit-string
operations `SHR` and `AND`, the standard conversions between bit-string
and integer types, `CONCAT`, `MID`, and loops.

---

## `LREAL_TO_FMTSTR` — fixed-point decimal formatting

### Signature

```iecst
FUNCTION LREAL_TO_FMTSTR : STRING
VAR_INPUT
    in         : LREAL;   (* value to format *)
    iPrecision : INT;     (* number of decimal places *)
    bRound     : BOOL;    (* TRUE: round at the last place; FALSE: truncate *)
END_VAR
```

Formal parameter names are the vendor's documented names (`in`,
`iPrecision`, `bRound`), **not** normalized to IronPLC's `IN`/`IN1`/`IN2`
convention, so that vendor source using formal (named) argument passing
resolves unchanged. This intentionally differs from the
[`Tc2_Math` spec](tc2-math.md), whose homogeneous one/two-argument math
signatures are realistically only called positionally.

The vendor's nominal return type is `T_MaxString` (the alias for a
maximum-length `STRING` that `Tc2_System` declares; see the
[`Tc2_System` spec](tc2-system.md)). IronPLC declares plain `STRING`
(default capacity 254): the longest possible result under this
specification is 36 characters (sign + 19 integer digits + point + 15
fraction digits), so no truncation can occur. This is a recorded
simplification, not a behavioral difference.

### Behavior (normative)

Converts `in` to its fixed-point decimal string representation with
exactly `p` digits after the decimal point, where
`p = LIMIT(0, iPrecision, 15)`:

1. **Domain check.** If `in` is NaN, ±∞, or `|in| ≥ 2^63`
   (≈ 9.223 × 10^18), the result is the empty string `''` (see *Domain*
   below).
2. **Split.** `v = ABS(in)`; `I = __TRUNC(v)` (the integer part, exact in
   binary64); `f = v − I` (the fractional part — this subtraction is
   exact in binary64).
3. **Scale.** `s = f × 10^p`. `10^p` is exactly representable in binary64
   for `p ≤ 15`, so this multiplication incurs **exactly one** binary64
   rounding — the only one in the whole computation.
4. **Round or truncate.** If `bRound` then `n = trunc(s + 0.5)` (round
   half **away from zero** — because step 2 works on `|in|`, negative
   inputs round symmetrically), else `n = trunc(s)` (truncate toward
   zero). Because `s < 10^15 < 2^52`, the addition of `0.5` and the
   truncation are exact.
5. **Carry.** If `n = 10^p` (the fraction rounded all the way up, e.g.
   `0.996` at `p = 2`), then `I := I + 1` and `n := 0`.
6. **Render.** The result is the concatenation of:
   - `'-'` if `in < 0.0` (note: `-0.0 < 0.0` is FALSE, so negative zero
     renders unsigned),
   - the exact decimal rendering of `I` (at least one digit — a zero
     integer part renders `'0'`),
   - if `p > 0`: `'.'` followed by the decimal rendering of `n`,
     **left-padded with zeros to exactly `p` digits**.
   When `p = 0` there is no decimal point. There are no thousands
   separators, no `'+'` sign, no exponent notation, and the decimal
   separator is always `'.'`.

Steps 2, 5, and 6 use exact arithmetic (binary64 below 2^53 and 64-bit
integers), so every digit of the result is the exact decimal rendering of
the computed value; the single rounding in step 3 is the only place the
result can differ from an infinitely-precise formatter, and only in the
last decimal place for values within ~1 ulp of a rounding boundary. This
is the same computation shape a fixed-point ST formatter necessarily has,
and it is deterministic and pinned by the test vectors below.

### Domain (normative)

| Region | Result | Rationale |
|---|---|---|
| finite `in`, `|in| < 2^63` | formatted string per above | integer part fits `LINT` exactly; binary64 values ≥ 2^52 are already integral, so their fraction digits are genuinely all zeros |
| `|in| ≥ 2^63` | `''` | a faithful fixed-point rendering would require arbitrary-precision arithmetic; per the [Safety first](../compatibility-libraries.md) principle the library returns a *detectably* out-of-domain result rather than a silently wrong one |
| `+∞` / `-∞` | `''` | no fixed-point rendering exists |
| NaN | `''` | ditto; NaN fails every comparison, so the implementation's domain check must test it deliberately (`in = in` is FALSE for NaN) |
| `iPrecision < 0` | treated as `0` | clamped, not an error |
| `iPrecision > 15` | treated as `15` | `10^15 < 2^52` keeps steps 3–4 exact; binary64 carries at most ~17 significant decimal digits, so further places would be noise |

The vendor's public page describes the function informally ("converts a
floating-point value into a string with a selectable number of decimal
places, optionally rounding at the last place") and does not document
range limits, the rounding mode, or non-finite behavior. As with the
`Tc2_Math` spec, the precise semantics above are **IronPLC's own
normative choices**, pinned here so the implementation and its tests have
a single authority. Where TwinCAT's observable behavior is later found to
differ (see *Clearance*), reconciling is a spec change first.

### Test vectors (exact string equality)

Sign, rounding mode, and truncation:

| Call | Result |
|---|---|
| `LREAL_TO_FMTSTR(123.456, 2, TRUE)` | `'123.46'` |
| `LREAL_TO_FMTSTR(123.456, 2, FALSE)` | `'123.45'` |
| `LREAL_TO_FMTSTR(-123.456, 2, TRUE)` | `'-123.46'` |
| `LREAL_TO_FMTSTR(2.5, 0, TRUE)` | `'3'` (half away from zero, not banker's) |
| `LREAL_TO_FMTSTR(-2.5, 0, TRUE)` | `'-3'` (symmetric) |
| `LREAL_TO_FMTSTR(2.5, 0, FALSE)` | `'2'` |
| `LREAL_TO_FMTSTR(-2.8, 0, FALSE)` | `'-2'` (truncation is toward zero) |

Carry, padding, and zero:

| Call | Result |
|---|---|
| `LREAL_TO_FMTSTR(0.996, 2, TRUE)` | `'1.00'` (carry into the integer part) |
| `LREAL_TO_FMTSTR(-0.996, 2, FALSE)` | `'-0.99'` |
| `LREAL_TO_FMTSTR(1.05, 2, TRUE)` | `'1.05'` (fraction left-padded: `n = 5` renders `'05'`) |
| `LREAL_TO_FMTSTR(1.5, 3, FALSE)` | `'1.500'` (fraction zero-filled to `p`) |
| `LREAL_TO_FMTSTR(0.0, 2, TRUE)` | `'0.00'` |
| `LREAL_TO_FMTSTR(-0.0, 2, TRUE)` | `'0.00'` (negative zero: no sign) |

Precision clamping:

| Call | Result |
|---|---|
| `LREAL_TO_FMTSTR(1.5, -3, TRUE)` | `'2'` (precision clamped to 0, then rounded) |
| `LREAL_TO_FMTSTR(1.5, 100, FALSE)` | `'1.500000000000000'` (clamped to 15) |

Domain boundaries:

| Call | Result |
|---|---|
| `LREAL_TO_FMTSTR(9007199254740993.0, 0, TRUE)` | `'9007199254740992'` (the literal is not representable; the *stored* binary64 value — 2^53 — renders exactly) |
| `LREAL_TO_FMTSTR(9.0E18, 0, TRUE)` | `'9000000000000000000'` (in domain; values ≥ 2^52 are integral, fraction digits genuinely zero) |
| `LREAL_TO_FMTSTR(1.0E19, 0, TRUE)` | `''` (out of domain) |
| `LREAL_TO_FMTSTR(-1.0E19, 2, TRUE)` | `''` |
| `in = +∞` or `-∞` (constructed arithmetically, e.g. `1.0E308 * 10.0`) | `''` |
| `in = NaN` (constructed arithmetically, e.g. `__MOD(1.5, 0.0)`) | `''` |

---

## `*_TO_HEXSTR` — hexadecimal formatting

Four functions that render an unsigned bit string as hexadecimal digits,
with a minimum number of digits and a choice of letter case. They differ
only in the type of `in`.

### Signatures

```iecst
FUNCTION BYTE_TO_HEXSTR : T_MaxString
VAR_INPUT
    in         : BYTE;
    iPrecision : INT;
    bLoCase    : BOOL := FALSE;
END_VAR

FUNCTION WORD_TO_HEXSTR : T_MaxString
VAR_INPUT
    in         : WORD;
    iPrecision : INT;
    bLoCase    : BOOL := FALSE;
END_VAR

FUNCTION DWORD_TO_HEXSTR : T_MaxString
VAR_INPUT
    in         : DWORD;
    iPrecision : INT;
    bLoCase    : BOOL;
END_VAR

FUNCTION LWORD_TO_HEXSTR : T_MaxString
VAR_INPUT
    in         : LWORD;
    iPrecision : INT;
    bLoCase    : BOOL;
END_VAR
```

The names, the parameter names (`in`, `iPrecision`, `bLoCase`), their
types and the return type `T_MaxString` are the ones the four pages
document, so vendor source that passes arguments by name resolves
unchanged. The pages declare `bLoCase := FALSE` on `BYTE_TO_HEXSTR` and
`WORD_TO_HEXSTR` only; the declarations above mirror that. The difference
is not observable: an omitted `BOOL` input with no initial value is
`FALSE` too.

`T_MaxString` is `STRING(255)` (see the [`Tc2_System` spec](tc2-system.md)).
Assigning a result to a shorter string variable truncates it as any string
assignment does; under the twincat profile a plain `STRING` holds 80
characters.

### Behavior (normative)

Let `x` be the value of `in`, an unsigned number. The result is built as
follows:

1. **Precision.** `p = MIN(MAX(iPrecision, 0), 255)`. A negative
   `iPrecision` counts as `0`; one above `255` counts as `255`.
2. **Significant digits.** The hexadecimal digits of `x` from its highest
   non-zero digit down to its lowest digit. `x = 0` has **no**
   significant digits. At most 16 (for an `LWORD`).
3. **Padding.** If there are fewer than `p` significant digits, `'0'`
   characters are added on the left until there are `p` digits. If there
   are more, nothing is removed.
4. **Letter case.** The digits ten to fifteen are `'A'`–`'F'` when
   `bLoCase` is `FALSE` and `'a'`–`'f'` when it is `TRUE`.
5. **Nothing else.** No prefix (`16#`, `0x`), no sign, no separators.

Consequences: `x = 0` gives `p` zeros, and the empty string when
`p = 0`. The result is never longer than 255 characters, so it always
fits `T_MaxString`. `BYTE_TO_HEXSTR`, `WORD_TO_HEXSTR` and
`DWORD_TO_HEXSTR` give the same result as `LWORD_TO_HEXSTR` given the
same value widened to `LWORD`; the implementation may rely on this.

### What the documentation says, and what IronPLC chose

| Point | Source |
|---|---|
| Signatures and return type | Documented (all four pages) |
| `iPrecision` is the minimum number of digits; zeros fill from the left; a longer result is not truncated | Documented: "Minimum number of displayed digits. If the actual number of significant digits is less than the iPrecision parameter, the resulting string is filled with zeros from the left. If the number of significant digits is greater than the iPrecision parameter, the resulting string is not truncated!" |
| `in = 0` and `iPrecision = 0` give `''` | Documented: "If the iPrecision parameter and the in parameter have the value zero, the resulting string is an empty string." Step 2's "no significant digits" for `x = 0` is the reading that makes this sentence follow from the padding rule. |
| Letter case | Documented: `FALSE => "ABCDEF", TRUE => "abcdef"` |
| No prefix | Documented by the examples (`'ABCD'`, `'000F'`) |
| Negative `iPrecision` counts as `0` | **Not documented.** IronPLC's choice, made by the project owner. |
| `iPrecision` above `255` counts as `255` | **Not documented.** IronPLC's choice, made by the project owner: padding stops at the length of `T_MaxString`. |

The pages describe the input as "the decimal number to be converted"; the
input is a bit string and its numeric value is what is rendered. The
`DWORD_TO_HEXSTR` example passes a `WORD` variable to the `DWORD` input,
which the implicit widening of a `WORD` to a `DWORD` allows.

### Test vectors (exact string equality)

The examples on the `DWORD_TO_HEXSTR` and `LWORD_TO_HEXSTR` pages, where
`nCnt` is a `WORD` variable for `DWORD_TO_HEXSTR`, as on its page, and an
`LWORD` variable for `LWORD_TO_HEXSTR`:

| Call | Result |
|---|---|
| `nCnt := 43981; DWORD_TO_HEXSTR(nCnt, 1, FALSE)` | `'ABCD'` |
| `nCnt := 43981; DWORD_TO_HEXSTR(nCnt, 1, TRUE)` | `'abcd'` |
| `nCnt := 15; DWORD_TO_HEXSTR(nCnt, 4, FALSE)` | `'000F'` |
| `nCnt := 0; DWORD_TO_HEXSTR(nCnt, 0, FALSE)` | `''` |
| `nCnt := 43981; LWORD_TO_HEXSTR(nCnt, 1, FALSE)` | `'ABCD'` |
| `nCnt := 43981; LWORD_TO_HEXSTR(nCnt, 1, TRUE)` | `'abcd'` |
| `nCnt := 15; LWORD_TO_HEXSTR(nCnt, 4, FALSE)` | `'000F'` |
| `nCnt := 0; LWORD_TO_HEXSTR(nCnt, 0, FALSE)` | `''` |

Full width, zero and the largest value, called as TcUnit calls them (by
name, `bLoCase := FALSE`):

| Call | Result |
|---|---|
| `BYTE_TO_HEXSTR(in := 16#00, iPrecision := 2, bLoCase := FALSE)` | `'00'` |
| `BYTE_TO_HEXSTR(in := 16#FF, iPrecision := 2, bLoCase := FALSE)` | `'FF'` |
| `WORD_TO_HEXSTR(in := 16#0000, iPrecision := 4, bLoCase := FALSE)` | `'0000'` |
| `WORD_TO_HEXSTR(in := 16#FFFF, iPrecision := 4, bLoCase := FALSE)` | `'FFFF'` |
| `DWORD_TO_HEXSTR(in := 16#0000_0000, iPrecision := 8, bLoCase := FALSE)` | `'00000000'` |
| `DWORD_TO_HEXSTR(in := 16#FFFF_FFFF, iPrecision := 8, bLoCase := FALSE)` | `'FFFFFFFF'` |
| `LWORD_TO_HEXSTR(in := 16#0, iPrecision := 16, bLoCase := FALSE)` | `'0000000000000000'` |
| `LWORD_TO_HEXSTR(in := 16#FFFF_FFFF_FFFF_FFFF, iPrecision := 16, bLoCase := FALSE)` | `'FFFFFFFFFFFFFFFF'` |
| `LWORD_TO_HEXSTR(in := 16#8000_0000_0000_0000, iPrecision := 16, bLoCase := FALSE)` | `'8000000000000000'` (only the top bit set) |
| `CONCAT(STR1 := '0x', STR2 := BYTE_TO_HEXSTR(in := 16#0F, iPrecision := 2, bLoCase := FALSE))` | `'0x0F'` |

Letter case, no truncation, and the input left out:

| Call | Result |
|---|---|
| `LWORD_TO_HEXSTR(in := 16#FFFF_FFFF_FFFF_FFFF, iPrecision := 16, bLoCase := TRUE)` | `'ffffffffffffffff'` |
| `WORD_TO_HEXSTR(in := 16#00A0, iPrecision := 1, bLoCase := TRUE)` | `'a0'` |
| `DWORD_TO_HEXSTR(in := 16#12345, iPrecision := 2, bLoCase := FALSE)` | `'12345'` (not truncated) |
| `BYTE_TO_HEXSTR(in := 16#AB, iPrecision := 1)` | `'AB'` (`bLoCase` left out) |
| `BYTE_TO_HEXSTR(in := 16#00, iPrecision := 1, bLoCase := FALSE)` | `'0'` |

Precision out of range:

| Call | Result |
|---|---|
| `BYTE_TO_HEXSTR(in := 16#00, iPrecision := -5, bLoCase := FALSE)` | `''` |
| `BYTE_TO_HEXSTR(in := 16#0F, iPrecision := -1, bLoCase := FALSE)` | `'F'` |
| `BYTE_TO_HEXSTR(in := 16#0F, iPrecision := 300, bLoCase := FALSE)`, assigned to a `T_MaxString` | 254 `'0'` characters then `'F'` (length 255) |

### How TcUnit uses them

TcUnit 1.3.1 (tag `1.3.1`, commit `fac42a5`) calls the four functions 18
times, all in `FB_TestSuite`: `BYTE_TO_HEXSTR` 6, `WORD_TO_HEXSTR` 4,
`DWORD_TO_HEXSTR` 4 and `LWORD_TO_HEXSTR` 4. Every call passes its
arguments by name, `iPrecision` as the type's full width (2, 4, 8 or 16)
and `bLoCase := FALSE`, and is the second argument of
`CONCAT(STR1 := '0x', ...)` or of a `CONCAT` that builds a byte list. `in`
is a scalar input, an array element, or an element of an `ANY` input's
`pValue`. On main 490659d, `ironplcc check --profile twincat` reports 30
P4017 for TcUnit's library project, these 18 among them.

---

## `TIMESTRUCT` — broken-down calendar date and time

### Declaration

```iecst
TYPE TIMESTRUCT :
STRUCT
    wYear         : WORD;
    wMonth        : WORD;
    wDayOfWeek    : WORD;
    wDay          : WORD;
    wHour         : WORD;
    wMinute       : WORD;
    wSecond       : WORD;
    wMilliseconds : WORD;
END_STRUCT
END_TYPE
```

The type name, the eight member names, their order, and their type
(`WORD` each) are the vendor's documented interface and are matched
exactly, so that vendor source declaring a `TIMESTRUCT` variable, reading
or writing its members by name, or initializing it with a structure
initializer resolves unchanged. Member order is part of the interface: a
positional reading of the structure (for example, a byte-level copy into
an `ARRAY[0..7] OF WORD`) depends on it.

### Behavior (normative)

`TIMESTRUCT` is data only. IronPLC defines:

1. **Declaration order.** Members are laid out in the order above.
2. **Default initial value.** Every member is `0` (the `WORD` default). A
   default-initialized `TIMESTRUCT` therefore does not name a valid
   calendar date (`wMonth = 0`, `wDay = 0`); that is the plain consequence
   of an uninitialized structure, not an error.
3. **No range checking.** Members accept any `WORD` value. The vendor's
   public page describes each member's conventional meaning (year, month
   of the year, day of the week, day of the month, hour, minute, second,
   millisecond); IronPLC does not enforce any range on assignment, and no
   diagnostic is produced for an out-of-range value.
4. **Library-qualified name.** Because the type is declared in the
   `Tc2_Utilities` library, user source may write it as
   `Tc2_Utilities.TIMESTRUCT` (the qualifier compares ignoring case), per
   the existing library-prefix rule for type names.

The functions in the vendor library that produce or consume a
`TIMESTRUCT` (conversions to and from `DT`, `FILETIME`, and strings) are
**out of scope** here; each is specified separately when added.

### Test vectors

| Program | Result |
|---|---|
| `VAR t : TIMESTRUCT; END_VAR` (no assignment) | every member reads `0` |
| `t.wYear := 2026; t.wMonth := 12; t.wDay := 11; t.wMilliseconds := 999;` | the assigned members read back `2026`, `12`, `11`, `999`; the others read `0` |
| `VAR t : TIMESTRUCT := (wYear := 2026, wHour := 23); END_VAR` | `wYear` reads `2026`, `wHour` reads `23`, the others read `0` |
| `VAR t : Tc2_Utilities.TIMESTRUCT; END_VAR` | compiles; same type as unqualified `TIMESTRUCT` |
| a project **not** referencing `Tc2_Utilities` declaring `t : TIMESTRUCT` | fails `check`: the type is undeclared (dormant by default) |

---

## String functions — `F_LTrim`, `F_RTrim`, `F_ToLCase`, `F_ToUCase`

### Signatures

```iecst
FUNCTION F_LTrim : Tc2_System.T_MaxString
VAR_INPUT
    in : Tc2_System.T_MaxString;
END_VAR

FUNCTION F_RTrim : Tc2_System.T_MaxString
VAR_INPUT
    in : Tc2_System.T_MaxString;
END_VAR

FUNCTION F_ToLCase : Tc2_System.T_MaxString
VAR_INPUT
    in : Tc2_System.T_MaxString;
END_VAR

FUNCTION F_ToUCase : Tc2_System.T_MaxString
VAR_INPUT
    in : Tc2_System.T_MaxString;
END_VAR
```

Each page documents one input, `in : T_MaxString`, and a result of type
`T_MaxString`. The formal parameter name `in` is the vendor's, so a call
that passes it by name (`F_LTrim(in := s)`) resolves unchanged. `T_MaxString`
is `STRING(MAX_STRING_LENGTH)`, 255 characters
([`Tc2_System` spec](tc2-system.md)). Each result is at most as long as
`in`, so no result is truncated.

### Characters

A `STRING` holds one byte per character
([ADR-0016](../../adrs/0016-string-encoding.md)). These functions work on
byte values. The values below are bytes, written `16#xx`. Bytes 16#00 to
16#7F are ASCII.

### `F_LTrim` and `F_RTrim` (normative)

The documentation says `F_LTrim` "removes leading spaces from the string
and returns the reduced string", and `F_RTrim` "truncates all trailing
spaces from the specified value and returns the result".

1. A **space** is the byte 16#20 and nothing else. The pages say "spaces",
   and every example uses spaces. Tab (16#09), line feed (16#0A), carriage
   return (16#0D) and no-break space (16#A0) are not removed.
2. `F_LTrim(in)` is `in` without the run of spaces at its start.
3. `F_RTrim(in)` is `in` without the run of spaces at its end.
4. Spaces between other characters are kept.
5. An empty `in` gives `''`. An `in` of only spaces gives `''`: every
   character is a leading (or trailing) space.

The pages show their examples with a no-break space wherever the source
has a blank, which is how they render code. This spec reads each one as
a space.

### `F_ToLCase` and `F_ToUCase` (normative)

The documentation says `F_ToLCase` "converts all upper-case letters in a
string into lower-case letters", and `F_ToUCase` "converts all lower-case
letters of a string to upper-case letters". Both pages say the default
character set is Windows code page 1252 (Latin 1).

1. The result has the same length as `in`. Each byte is converted on its
   own.
2. `F_ToLCase` replaces each byte in the upper-case column below with the
   byte beside it in the lower-case column. `F_ToUCase` does the reverse.
   Every other byte is copied unchanged.

| Upper case | Lower case | Characters (code page 1252) |
|---|---|---|
| 16#41 – 16#5A | 16#61 – 16#7A | `A`–`Z`, `a`–`z` |
| 16#8A | 16#9A | `Š` `š` |
| 16#8C | 16#9C | `Œ` `œ` |
| 16#8E | 16#9E | `Ž` `ž` |
| 16#9F | 16#FF | `Ÿ` `ÿ` |
| 16#C0 – 16#D6 | 16#E0 – 16#F6 | `À`–`Ö`, `à`–`ö` |
| 16#D8 – 16#DE | 16#F8 – 16#FE | `Ø`–`Þ`, `ø`–`þ` |

These are the 60 pairs of code page 1252 whose upper- and lower-case
forms both have a byte in it, from Unicode's published mapping of the
code page. The letters with no such pair are unchanged by both
functions: `ƒ` (16#83), `ˆ` (16#88), `ª` (16#AA), `µ` (16#B5), `º`
(16#BA) and `ß` (16#DF). So are `×` (16#D7) and `÷` (16#F7), which lie
between the letter ranges and are not letters.

Latin-1 has no character for bytes 16#8A, 16#8C, 16#8E, 16#9A, 16#9C,
16#9E and 16#9F. IronPLC rejects `Š` in a `STRING` literal (P4052), so
source writes these bytes as `$8A` and so on. They can also arrive at
run time.

The pages also describe `GLOBAL_SBCS_TABLE`, a global variable that
switches both functions to code page 1250 (Central European) at run time.
It is out of scope: this library declares neither the variable nor its
type, so a program that assigns it fails `check`. Both functions always
use code page 1252.

### Test vectors (exact string equality)

Strings are written as IronPLC source literals.

The documentation's examples, verbatim:

| Call | Result |
|---|---|
| `F_LTrim(' <trim ')` | `'<trim '` |
| `F_LTrim(' <trim')` | `'<trim'` |
| `F_LTrim('<trim')` | `'<trim'` |
| `F_LTrim('')` | `''` |
| `F_RTrim(' trim> ')` | `' trim>'` |
| `F_RTrim('trim> ')` | `'trim>'` |
| `F_RTrim('trim>')` | `'trim>'` |
| `F_RTrim('')` | `''` |
| `F_RTrim(F_LTrim(' <trim> '))` | `'<trim>'` |
| `F_ToLCase('TO LOWER CASE 1234567890 ÄÖÜß')` | `'to lower case 1234567890 äöüß'` |
| `F_ToUCase('to upper case 1234567890 äöüß')` | `'TO UPPER CASE 1234567890 ÄÖÜß'` |

The documentation's code page 1250 examples are not vectors:
`GLOBAL_SBCS_TABLE` is out of scope.

IronPLC's own vectors, for the cases the documentation does not show:

| Call | Result |
|---|---|
| `F_LTrim('   a b   ')` | `'a b   '` (a run of spaces; the inner space stays) |
| `F_RTrim('   a b   ')` | `'   a b'` |
| `F_LTrim('     ')` | `''` (only spaces) |
| `F_RTrim('     ')` | `''` |
| `F_LTrim('$Ta')` | `'$Ta'` (a tab is not a space) |
| `F_RTrim('a$R$L')` | `'a$R$L'` (carriage return and line feed are not spaces) |
| `F_LTrim('$A0a')` | `'$A0a'` (a no-break space is not a space) |
| `F_LTrim(in := F_RTrim(in := '  name  '))` | `'name'` (named arguments, as TcUnit calls them) |
| `F_LTrim(s)`, `s` 255 characters with no leading space | `s` (a full-length string is returned whole) |
| `F_ToLCase('$8A$8C$8E$9F')` | `'$9A$9C$9E$FF'` |
| `F_ToUCase('$9A$9C$9E$FF')` | `'$8A$8C$8E$9F'` |
| `F_ToLCase('ÀÖØÞ×')` | `'àöøþ×'` (the ends of each range; `×` unchanged) |
| `F_ToUCase('àöøþ÷')` | `'ÀÖØÞ÷'` (`÷` unchanged) |
| `F_ToUCase('ßµ$83')` | `'ßµ$83'` (letters with no pair unchanged) |
| `F_ToLCase('')`, `F_ToUCase('')` | `''` |

### Analysis test vectors

| Program | Result |
|---|---|
| A call of each function with `Tc2_System` and `Tc2_Utilities` active (and `Tc2_Standard` under the `twincat` profile) | `check` passes |
| The same program without `Tc2_System` | `check` fails: `T_MaxString` is undeclared |
| A project that does not reference `Tc2_Utilities` calling `F_LTrim` | `check` fails: the function is undeclared (dormant by default) |
| A user-defined function named `F_LTrim` | `check` fails: the user's function is a duplicate of the library's (P4016) |

A user's function with the name of a library function is a duplicate
because an activated library's declarations merge as ordinary source
(`REQ-CL-analyzer-007`). The project owner has recorded that this is not
the intended final behavior: it changes when a behavior policy for it is
implemented, and that change is made to this specification first.

---

## Package contents (normative for the implementation PR)

```
compiler/sources/resources/libs/Tc2_Utilities/
├── library.toml
└── 1.0.0/
    ├── StringFunctions.st
    ├── TIMESTRUCT.st
    ├── Tc2_Utilities.st
    └── Tc2_Utilities_HexStr.st
```

- `library.toml`: `name = "Tc2_Utilities"`, `vendor = "Beckhoff
  Automation GmbH"`, `default_version = "1.0.0"`, and a non-empty
  `references` list containing the public URLs from *References* below.
  No bindings table.
- `Tc2_Utilities.st`: `LREAL_TO_FMTSTR` as a fully-defined ST body
  implementing the definition above, with a header comment carrying the
  non-affiliation statement and a pointer to this specification.
- `TIMESTRUCT.st`: the `TIMESTRUCT` type declaration above, with the same
  header comment.
- `Tc2_Utilities_HexStr.st`: the four `*_TO_HEXSTR` functions as ST
  bodies implementing the definition above, with the same header comment.
- `StringFunctions.st`: `F_LTrim`, `F_RTrim`, `F_ToLCase` and `F_ToUCase`
  as fully-defined ST bodies implementing the string-function section
  above, with the same header comment.

## Acceptance criteria for the implementation PR

1. Loader: the bundled registry contains and loads `Tc2_Utilities`.
2. Every test vector above is pinned by an end-to-end test (activate →
   analyze → codegen → VM run) asserting exact string equality.
3. A `.plcproj`-driven activation test: a project referencing
   `Tc2_Utilities` (no `--library` flag) compiles source calling
   `LREAL_TO_FMTSTR` — and the same source **fails** `check` without the
   reference (dormant by default).
4. A user-defined function named `LREAL_TO_FMTSTR` is reported as a
   duplicate of the library's (P4016), not an override of it
   (`REQ-CL-analyzer-007`).
5. `plc2plc` round-trips user source calling the function unchanged.
6. Every `TIMESTRUCT` test vector above is pinned: the runtime rows by an
   end-to-end test, the qualified-name and dormancy rows by analysis
   tests.
7. Full CI (`cd compiler && just`) green.

## Acceptance criteria for the `*_TO_HEXSTR` implementation PR

The implementation is opened once `Tc2_System` declares `T_MaxString`.

1. Every `*_TO_HEXSTR` test vector above is pinned by an end-to-end test
   (activate `Tc2_System` and `Tc2_Utilities` → analyze → codegen → VM
   run) asserting exact string equality.
2. A `.plcproj`-driven test under `--profile twincat`: a project
   referencing `Tc2_Standard`, `Tc2_System` and `Tc2_Utilities` compiles
   source calling each of the four functions by name — and the same
   source **fails** `check` without the `Tc2_Utilities` reference.
3. A user-defined function named `BYTE_TO_HEXSTR` is reported as a
   duplicate of the library's (P4016), not an override of it
   (`REQ-CL-analyzer-007`).
4. `plc2plc` round-trips user source calling the functions unchanged.
5. `library.toml`'s `references` gains the four page URLs below, and the
   documentation page for the library lists the functions.
6. The PR records TcUnit's P4017 count before and after; the 18 calls in
   *How TcUnit uses them* no longer report it.
7. Full CI (`cd compiler && just`) green.

## Acceptance criteria for the string-function implementation PR

1. Every string-function test vector above is pinned by an end-to-end
   test (activate `Tc2_System` and `Tc2_Utilities` → analyze → codegen →
   VM run) asserting exact string equality, and every analysis vector by
   an analysis test.
2. `plc2plc` round-trips user source calling each string function, with
   the argument passed by name, unchanged.
3. `library.toml`'s `references` gains the four page URLs below, and the
   documentation page for the library lists the functions.
4. The PR records TcUnit's P4017 count before and after; its five calls
   each of `F_LTrim` and `F_RTrim`, and one of `F_ToLCase`, no longer
   report it.
5. Full CI (`cd compiler && just`) green.

## Clearance

No licensed copy of a vendor implementation was available or consulted.
If a licensed TwinCAT installation becomes available, compare observed
outputs against the vectors above (comparison for clearance is not
copying) and record the result; any divergence is reconciled by amending
this specification first, then the implementation.

## References

Public Beckhoff InfoSys documentation (to be recorded in the library's
manifest `references`):

- Beckhoff InfoSys, TwinCAT 3 PLC Library `Tc2_Utilities`, fetched
  2026-12-29: the four hexadecimal formatter pages. The signatures,
  parameter descriptions and examples above are the ones documented
  there.
  - `BYTE_TO_HEXSTR`: https://infosys.beckhoff.com/content/1033/tcplclib_tc2_utilities/934060555.html
  - `WORD_TO_HEXSTR`: https://infosys.beckhoff.com/content/1033/tcplclib_tc2_utilities/934165003.html
  - `DWORD_TO_HEXSTR`: https://infosys.beckhoff.com/content/1033/tcplclib_tc2_utilities/35088395.html
  - `LWORD_TO_HEXSTR`: https://infosys.beckhoff.com/content/1033/tcplclib_tc2_utilities/35094539.html
- TcUnit 1.3.1 (MIT), https://github.com/tcunit/TcUnit, tag `1.3.1`:
  how the functions are called (*How TcUnit uses them*). Not a source of
  the functions' behavior.
- Beckhoff InfoSys, TwinCAT 3 PLC Library `Tc2_Utilities`: the string
  function pages, each fetched on 2026-12-29 from
  `https://infosys.beckhoff.com/content/1033/tcplclib_tc2_utilities/`
  (manual version 2.18.3). The signatures, descriptions, character-set
  paragraphs and examples above come from them:

  | Function | Page |
  |---|---|
  | `F_LTrim` | `35126795.html` |
  | `F_RTrim` | `35128331.html` |
  | `F_ToLCase` | `35131403.html` |
  | `F_ToUCase` | `35132939.html` |

Code page 1252's upper- and lower-case pairs come from Unicode's published
mapping of the code page,
`https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT/WINDOWS/CP1252.TXT`,
and the Unicode case of each character it maps to. The table above was
checked against Python's `cp1252` codec, which is generated from that file.

- Beckhoff InfoSys, TwinCAT 3 PLC Library `Tc2_Utilities`: `TIMESTRUCT`
  data type page (section *TwinCAT 3 → PLC libraries → Tc2_Utilities →
  Data types*). The declaration above (type name, member names, order,
  and types) is the one documented there, as supplied by the project
  owner.

- Beckhoff InfoSys, TwinCAT 3 PLC Library `Tc2_Utilities`:
  `LREAL_TO_FMTSTR` function page (infosys.beckhoff.com, section
  *TwinCAT 3 → PLC libraries → Tc2_Utilities → Functions → Formatting*).
  The signature above (`in : LREAL`, `iPrecision : INT`,
  `bRound : BOOL`) matches the verification against this page recorded in
  [#1246](https://github.com/ironplc/ironplc/pull/1246).

> **Pin before merge:** `infosys.beckhoff.com` is unreachable from the
> authoring environment (network egress policy), so the exact page URL
> must be captured and substituted here and in `library.toml` before this
> spec merges. While pinning, confirm against the page: (a) the exact
> documented return type — #1246 records `STRING(510)`, while
> `T_MaxString` is `STRING(MAX_STRING_LENGTH)`, 255 characters, per the
> [`Tc2_System` spec](tc2-system.md); either way the plain
> `STRING` declaration above stands, but the record should be accurate —
> and (b) whether the page documents a precision limit, a rounding mode,
> or any result examples; documented examples should be added to the test
> vectors verbatim.
