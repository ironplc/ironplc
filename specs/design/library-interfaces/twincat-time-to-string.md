# Library Interface Spec: TwinCAT Date and Time Conversions to `STRING`

Clean-room behavior spec of the text that TwinCAT 3's `TIME_TO_STRING`,
`LTIME_TO_STRING`, `TOD_TO_STRING`, `DATE_TO_STRING` and `DT_TO_STRING` give,
authored per the
[Compatibility Library Authoring policy](../../steering/compatibility-library-authoring.md)
from the inputs listed under *Allowed inputs used*. This commit is the durable
record of *what was authored from what*: it is merged as its own non-squashed
git entry before the code that writes the text.

[twincat-operators.md](twincat-operators.md) (fact 3) establishes that TwinCAT
has these conversions with no library reference. This spec establishes what
they return, and what IEC 61131-3 requires them to return. It is behavior, not
a declaration, so it is not part of the base set. Because TwinCAT's text is a
result IEC 61131-3 allows, every profile gives the same text and no behavior
policy (ADR-0049) selects it.

## Allowed inputs used

**Public Beckhoff Information System pages**, fetched from
`https://infosys.beckhoff.com/content/1033/tc3_plc_intro/` on 2026-12-26:

| Page | File |
|---|---|
| String conversion | `2529074315.html` |
| Date and time conversion | `2529063563.html` |
| Time conversion | `17324274059.html` |
| Date and time data types | `2529415819.html` |
| TIME/LTIME | `12189021579.html` |
| TIME/LTIME constants | `2529294987.html` |
| Date and time constants | `2529300363.html` |

**TcUnit-Verifier**, part of TcUnit (MIT licence), at the tag `1.3.1`
(commit `fac42a5ee404c5f06ae7a1eac86716b2a1356a1a`) of
`https://github.com/tcunit/TcUnit`. It is a TwinCAT project whose tests fail
on purpose, and a .NET program that checks the messages TwinCAT logged for
those failures. It is not vendor material: it records what TwinCAT was
observed to print. The person who made the decision to use it as an input is
recorded in the pull request that adds this spec. The files read:

- `TcUnit-Verifier/TcUnit-Verifier_TwinCAT/TcUnit-Verifier_TwinCAT/TcUnitVerifier/Test/FB_PrimitiveTypes.TcPOU`:
  each test's values;
- `TcUnit-Verifier/TcUnit-Verifier_DotNet/TcUnit-Verifier/FB_PrimitiveTypes.cs`:
  the message each test must log;
- `TcUnit/TcUnit/POUs/FB_TestSuite.TcPOU` and
  `TcUnit/TcUnit/POUs/FB_AdsAssertMessageFormatter.TcPOU`: how a message is
  made. `AssertEquals_TIME`, `AssertEquals_LTIME`, `AssertEquals_TIME_OF_DAY`,
  `AssertEquals_DATE` and `AssertEquals_DATE_AND_TIME` pass
  `<type>_TO_STRING(Expected)` and `<type>_TO_STRING(Actual)` to
  `LogAssertFailure`, which puts each into the message unchanged, after
  `EXP: ` and `ACT: `.

**IEC 61131-3, second edition (2003)**, for its *behavior* only, paraphrased
here and cited by section; none of its text is reproduced. The project owner
supplied the copy. The sections read: 2.2.3 (time literals, tables 7, 8 and
9), 2.5.1.5.1 (type conversion functions, table 22 and its footnote e) and
2.5.1.5.6 (functions of time data types, table 30 and its notes).

No vendor implementation source and no exported `.library` file was used.

## Facts

### Documented by Beckhoff

1. A conversion to `STRING` stores the text left-aligned and cuts it if it is
   longer than the result (all three conversion pages).
2. A `DATE`, `DT` or `TOD` is written in its literal notation: the text
   "contains the keywords D#, DT# or TOD# and then the size with its date and
   time unit" (Date and time conversion).
3. Examples, as the pages give them:

   | Call | Result |
   |---|---|
   | `TIME_TO_STRING(T#12ms)` | `'T#12ms'` (Date and time conversion, twice) |
   | `TIME_TO_STRING(T#0MS)` | `'T#0MS'` (Time conversion) |
   | `LTIME_TO_WSTRING(T#0US)` | `"T#0US"` (Time conversion) |
   | `DT_TO_STRING(DT#1998-02-13-14:20)` | `'DT#1998-02-13-14:20:00'` (Date and time conversion) |

   The units' case differs between the first two, and each result is spelled
   as its operand is, so the examples do not settle the case. The third passes
   a `TIME` literal to an `LTIME` conversion.
4. `TIME` is handled like a `UDINT`, a count of milliseconds up to `49d17h2m47s295ms`;
   `LTIME` like a `ULINT`, a count of nanoseconds (TIME/LTIME). `DATE` and `DT` are
   seconds since 1970-01-01, and `TOD` milliseconds since midnight, each in a
   `DWORD` (Date and time conversion). `LDATE`, `LDT` and `LTOD` are
   nanosecond counts in 64 bits (Date and time data types).

### Required by IEC 61131-3 (second edition)

5. A type conversion whose input or output is `STRING` or `WSTRING` gives the
   data's external representation as section 2.2 specifies it: the text is a
   literal of the type (table 22, footnote e). Table 30's notes apply this to
   the conversions between the time types and `STRING` and `WSTRING`.
6. Section 2.2.3 allows more than one spelling of the same value: a short or a
   long keyword (`T#` or `TIME#`, `D#` or `DATE#`, `TOD#` or `TIME_OF_DAY#`,
   `DT#` or `DATE_AND_TIME#`), units in either case, optional underscores
   between the units of a duration, a fraction in a duration's least
   significant unit, and overflow of its most significant unit. The standard
   does not say which spelling a conversion writes.
7. A duration may be negative, with the sign after the keyword (table 7 has
   `T#-14ms`).
8. The second edition has no `LTIME`, `LDATE`, `LDT` or `LTOD`.

### Observed in TcUnit-Verifier

The messages the verifier requires TwinCAT to log, with the values the
TwinCAT project gives:

| Type | Value in the project | Text logged |
|---|---|---|
| `TIME` | `T#12H34M15S10MS` | `T#12h34m15s10ms` (TwinCAT 3.1.4024 and later); `T#754m15s10ms` (3.1.4020 and 3.1.4022) |
| `TIME` | `T#11H34M13S244MS` | `T#11h34m13s244ms` (3.1.4024 and later); `T#694m13s244ms` (3.1.4020 and 3.1.4022) |
| `LTIME` | `LTIME#213503D23H34M33S709MS551US615NS` | `LTIME#213503d23h34m33s709ms551us615ns` |
| `LTIME` | `LTIME#1000D15H23M12S34MS2US44NS` | `LTIME#1000d15h23m12s34ms2us44ns` |
| `TOD` | `TIME_OF_DAY#15:36:30.123` | `TOD#15:36:30.123` |
| `TOD` | `TIME_OF_DAY#06:21:11.492` | `TOD#06:21:11.492` |
| `DATE` | `DATE#1996-05-06` | `D#1996-05-06` |
| `DATE` | `DATE#2019-01-20` | `D#2019-01-20` |
| `DT` | `DATE_AND_TIME#1996-05-06-15:36:30` | `DT#1996-05-06-15:36:30` |
| `DT` | `DATE_AND_TIME#1972-03-29-00:00:00` | `DT#1972-03-29-00:00:00` |

Only the tests whose values differ are counted: a test whose values are equal
logs nothing, so its message is evidence of nothing.

### What the facts establish

- **Prefixes.** `T#` for `TIME`, `LTIME#` for `LTIME`, `TOD#`, `D#` and `DT#`:
  the short keyword, whatever the operand's spelling.
- **Units.** Lower case: `d`, `h`, `m`, `s`, `ms`, and for `LTIME` also `us`
  and `ns`, each after its number, largest first.
- **Largest unit of a `TIME`.** Hours from TwinCAT 3.1.4024; minutes before.
  `LTIME` writes days.
- **Numbers of a duration** are not padded (`34ms2us44ns`).
- **`DATE` and `DT`.** A four-digit year and two-digit month, day, hour,
  minute and second, joined as the literal is: `D#yyyy-MM-dd`,
  `DT#yyyy-MM-dd-hh:mm:ss`. Seconds are written when they are zero, and no
  fraction is written.
- **`TOD`.** Two-digit hour, minute and second, and three digits of
  milliseconds after a point when the milliseconds are not zero.

### Not established by these inputs

- Whether a zero component inside a duration is written (`T#1h5s` or
  `T#1h0m5s`), and what a zero duration is.
- Whether a `TIME` of a day or more writes days.
- Whether a `TOD` whose milliseconds are zero writes `.000`.
- The text of `LDATE`, `LDT` and `LTOD`.
- A negative duration in TwinCAT's text: TwinCAT's `TIME` and `LTIME` are
  unsigned. IEC 61131-3 places the sign after the keyword (fact 7).

The implementation's choice for each, and the reason, is recorded where the
implementation is documented, marked as not established, so that a later
observation of TwinCAT can confirm or correct it.

## Clearance

No licensed copy of TwinCAT was available to compare against.
