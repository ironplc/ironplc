# Library Interface Spec: RuSTy Standard Functions

Clean-room interface spec of the standard functions and function blocks RuSTy
documents, authored per the
[Compatibility Library Authoring policy](../../steering/compatibility-library-authoring.md)
and [Base Set Authoring](../../steering/base-set-authoring.md) from the public
RuSTy manual pages listed under *Allowed inputs used*. This commit is the
durable record of *what was authored from what*: it is merged as its own
non-squashed git entry before the base set the `rusty` profile selects
changes.

It establishes fact 3 of
[ADR-0075](../../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md),
"RuSTy's standard functions".

## What this spec models

The manual describes two groups of names, on two pages:

- **Built-in functions**, which the compiler knows itself: "You declare
  nothing, you include no file, and you link no library". Their names are
  reserved.
- **The standard library**, `iec61131std`, which "provides the functions and
  function blocks of IEC 61131-3". A RuSTy release installs it. A build that
  uses it passes its declarations with `-i` and links it with `-l iec61131std`.
  It declares no function that is also built in.

This spec records the names in each group, and the operands, results and
number of inputs the pages give. It records behavior only as a note for later
work. The manual names no edition of IEC 61131-3.

## Allowed inputs used

Pages of the published RuSTy manual only (names, operands and the described
behavior). No RuSTy source was read: not the compiler's, and not the standard
library's. The standard library page refers the reader to the library's
declaration files for the signature of a single function; those files are
source, so they were not read, and a signature the manual does not give is
recorded here as not documented. No IEC standard text was used.

Each page was fetched from `https://plc-lang.github.io/rusty/user/` on
2026-12-25:

| Subject | Page |
|---|---|
| Standard Library (*Families*, *Numeric casts*) | `reference/standard-library.html` |
| Built-in Functions | `reference/built-in-functions.html` |
| Linking and Libraries (*The standard library*) | `building/linking.html` |
| Text (*Working with text*) | `language/text.html` |
| Time and Date (*Calculating*) | `language/time.html` |
| Basic Types (*Conversion between types*) | `language/basic-types.html` |
| Source Files (*Names*) | `language/source-files.html` |

## Built-in functions

From `reference/built-in-functions.html`:

| Function | Operands | Result |
|---|---|---|
| `MOVE(IN)` | `ANY` | the type of `IN` |
| `SEL(G, IN0, IN1)` | `BOOL`, then `ANY` | the type of the two values |
| `MUX(K, ...)` | `DINT`, then two or more values | the type of the values |
| `ABS(IN)` | `ANY_NUM` | the type of `IN` |
| `ADD(...)` | two or more numbers, bit strings, or date and time values | the biggest argument type, or the date and time result |
| `MUL(...)` | two or more numbers, bit strings, or durations | as `ADD` |
| `SUB(IN1, IN2)` | numbers, bit strings, or date and time values | as `ADD` |
| `DIV(IN1, IN2)` | numbers, bit strings, or durations | as `ADD` |
| `MOD(IN1, IN2)` | `ANY_NUM`, or two durations of one type | the biggest argument type, or the duration type |
| `GT`, `GE`, `EQ`, `LE`, `LT` | two or more `ANY_ELEMENTARY` | `BOOL` |
| `NE(IN1, IN2)` | `ANY_ELEMENTARY` | `BOOL` |
| `AND`, `OR`, `XOR` | two or more `ANY_BIT` or `ANY_INT` | the biggest argument type |
| `NOT(IN)` | `ANY_BIT` or `ANY_INT` | the type of `IN` |
| `SHL(IN, N)`, `SHR(IN, N)` | `ANY`, then `UDINT` | the type of `IN` |

`ADR`, `REF`, `SIZEOF`, `LOWER_BOUND` and `UPPER_BOUND` are also built in.
They are not names of IronPLC's standard tables.

The page says that `ADD`, `MUL`, `AND`, `OR`, `XOR`, `GT`, `GE`, `EQ`, `LE`
and `LT` "are extensible: they take two arguments or more", and that `SUB`,
`DIV`, `MOD` and `NE` take exactly two. It says the arguments of an extensible
function cannot be named: `ADD(IN1 := a, b)` is an error.

## The standard library

From the *Families* table of `reference/standard-library.html`:

| Family | Names |
|---|---|
| Arithmetic | `SQRT`, `LN`, `LOG`, `EXP`, `SIN`, `COS`, `TAN`, `ASIN`, `ACOS`, `ATAN`, **`ATAN2`**, `EXPT`; the constants `PI_REAL`, `FRAC_PI_2_REAL`, `FRAC_PI_4_REAL`, `E_REAL`, `INF_REAL`, `NAN_REAL` and their `LREAL` forms |
| Numerical | `ABS__SINT` and the other typed forms of `ABS` |
| Selectors | `MAX`, `MIN`, `LIMIT` |
| Bit shifts | `ROL`, `ROR` |
| Endianness, validation | `TO_BIG_ENDIAN`, `TO_LITTLE_ENDIAN` and back; `IS_VALID`, `IS_VALID_BCD` |
| Text | `LEN`, `LEFT`, `RIGHT`, `MID`, `CONCAT`, `INSERT`, `DELETE`, `REPLACE`, `FIND`, and the comparisons |
| Timers | `TP`, `TON`, `TOF`, each also in a `_TIME` and an `_LTIME` form |
| Counters | `CTU`, `CTD`, `CTUD`, "each also with the suffix **`_INT`**, `_DINT`, `_UDINT`, `_LINT`, or `_ULINT`" |
| Edges, bistable | `R_TRIG`, `F_TRIG`; `SR`, `RS` |
| Date and time | adding and subtracting durations, dates and times of day; `MUL_TIME`, `DIV_TIME`; conversions between the date and time types, and between the short and long families; `CONCAT_DATE`, `CONCAT_TOD`, the `SPLIT_` family, `DAY_OF_WEEK` |
| Numeric conversion | `<TYPE>_TO_<TYPE>` for every pair of numeric types |
| Bit conversion | between the bit string types and `BOOL`, and between them and `CHAR` and `WCHAR` |
| Bit and number | between `BOOL` and the bit string types on one side and the integer and real types on the other |
| Truncation | `TRUNC_<TYPE>`, `REAL_TRUNC_<TYPE>`, `LREAL_TRUNC_<TYPE>`; `TRUNC` |
| Generic conversion | `TO_<TYPE>` |
| Text output and input | `<TYPE>_TO_STRING`, `<TYPE>_TO_WSTRING`, `STRING_TO_<TYPE>`; `<TYPE>_TO_BOOL` for the integer and real types; `TIME()` |
| Duration conversion | `<TYPE>_TO_TIME` and `<TYPE>_TO_LTIME` from `BOOL`, the bit string, integer and real types |

`language/text.html` gives the string functions' inputs: `LEN(in)`,
`CONCAT(in1, in2, ...)`, `LEFT(in, l)`, `RIGHT(in, l)`, `MID(in, l, p)`,
`FIND(in1, in2)`, `INSERT(in1, in2, p)`, `DELETE(in, l, p)` and
`REPLACE(in1, in2, l, p)`.

`reference/standard-library.html` says that `TRUNC` "gives a `DINT`, the same
as `TRUNC_DINT`". It also says there is no `INT_TO_STRING`, `SINT_TO_STRING`,
`WORD_TO_STRING` or `BOOL_TO_STRING`: a call compiles and fails at the link
step.

`language/time.html` names `ADD_DT_TIME` and `MUL_TIME__LINT` as two of the
functions that carry out date and time arithmetic, "and so on", and says each
can be called directly. It gives the combinations: a duration, a time of day
or a date and time plus or minus a duration; the difference of two times of
day, two dates, or two date and times; and a duration times or divided by a
number, all in the short and the long family.

## Facts

Against the names of IronPLC's standard tables:

1. **Edition.** The manual documents all four names Edition 3's tables add to
   Edition 2's: `ATAN2`, `CTU_INT`, `CTD_INT` and `CTUD_INT`. So the tables to
   start from are Edition 3's.
2. **Names.**
   - **The manual documents these:**
     - all the built-in functions above, down to `SHR`;
     - `SQRT`, `LN`, `LOG`, `EXP`, `EXPT`, `SIN`, `COS`, `TAN`, `ASIN`,
       `ACOS`, `ATAN` and `ATAN2`;
     - `MAX`, `MIN`, `LIMIT`, `ROL`, `ROR` and `TRUNC`;
     - `LEN`, `LEFT`, `RIGHT`, `MID`, `CONCAT`, `INSERT`, `DELETE`, `REPLACE`
       and `FIND`;
     - `TP`, `TON`, `TOF`, `R_TRIG`, `F_TRIG`, `SR`, `RS`, and `CTU`, `CTD`
       and `CTUD` with every suffix the tables have;
     - `ADD_DT_TIME`, `MUL_TIME` and `DIV_TIME`;
     - the conversions between two numeric types, and between a numeric type
       and `BOOL` or a bit string type;
     - the conversions between `BOOL` and a bit string type;
     - the conversions from a number, `BOOL` or a bit string to `TIME` and
       `LTIME`;
     - the `STRING_TO_<TYPE>` conversions, and the `<TYPE>_TO_STRING`
       conversions other than the three in the next group. Whether its
       `<TYPE>` includes the date and time types, as in `TIME_TO_STRING`, is
       not established, so the base set leaves those conversions out
       (decided by the project owner, 2026-12-27).
   - **It says these do not exist:** `INT_TO_STRING`, `SINT_TO_STRING` and
     `WORD_TO_STRING`.
   - **It describes these without spelling the names:**
     - the other `ADD_` and `SUB_` functions of the date and time types, and
       `MUL_LTIME` and `DIV_LTIME`;
     - the conversions between two date and time types, such as `DT_TO_DATE`;
     - the conversions between two bit string types, such as `BYTE_TO_WORD`.
       `language/basic-types.html` says that the library "has a function for
       every pair of types", in a passage about numeric types.
   - **It does not name these:**
     - `CONCAT_DATE_TOD`;
     - the BCD conversions: `BCD_TO_INT`, `INT_TO_BCD`,
       `<bit string>_BCD_TO_<type>` and `<type>_TO_BCD_<bit string>`;
     - the conversions from a date or time type to a number or a bit string,
       such as `TIME_TO_DINT`. `language/time.html` says to read a time value
       as a number with a cast, `DINT#cycle`;
     - the conversions from a number or a bit string to a date or time type
       other than `TIME` and `LTIME`, such as `DINT_TO_DATE`.
3. **Number of inputs.** `CONCAT` takes more than two inputs. So do `GT`,
   `GE`, `EQ`, `LE` and `LT`; `NE` takes two.
4. **Declared differently from IEC 61131-3:**
   - `TRUNC` returns `DINT`, where IEC 61131-3 converts to any integer type;
   - `MOD` also takes reals and durations, where IEC 61131-3 takes integers;
   - `MUX`'s `K` is a `DINT`, and the `N` of `SHL` and `SHR` a `UDINT`, where
     IEC 61131-3 has any integer type;
   - the arithmetic functions also take bit strings, `AND`, `OR`, `XOR` and
     `NOT` also take integers, and `SHL` and `SHR` take any type;
   - the arguments of the extensible built-in functions have no names.

   The manual gives no signature for the numeric functions, the selectors, the
   rotations, the timers, the counters, the edge detectors or the bistables,
   so whether RuSTy declares those differently is not established.
5. **Vendor names outside the tables.** The two sections above list them, such
   as `DAY_OF_WEEK`, `CONCAT_DATE`, `TIME()`, `TO_<TYPE>`, `TRUNC_<TYPE>` and
   the `_TIME` and `_LTIME` timers.
6. **Names only through a library.** Every name in *The standard library*
   needs `iec61131std` to be passed to the compiler and linked, `ATAN2`, `LEN`,
   `TON` and the counters among them. Only the built-in functions exist
   without it. The library differs from TwinCAT's `Tc2_Standard` in that it is
   RuSTy's own implementation of the IEC 61131-3 functions, a release installs
   it, and parts of the language call it: `**`, the comparison of strings, and
   arithmetic on the date and time types.

## Behavior notes

Not declarations; recorded for later work on behavior policies:

- `REAL_TO_<integer>` and `LREAL_TO_<integer>` round to the nearest integer,
  a tie away from zero, and saturate at the target's bounds.
- A real converted to a bit string wraps instead.
- `TRUNC` of a value outside the range of `DINT` is -2147483648.
- `STRING` holds UTF-8, and `LEN` is described as the number of characters.
- `TIME` is unsigned; `LTIME` is signed.

## Clearance

RuSTy's source is public, and it was deliberately not compared against: this
spec records interfaces and documented behavior only.
