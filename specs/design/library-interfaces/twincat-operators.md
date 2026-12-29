# Library Interface Spec: TwinCAT Operators

Clean-room interface spec of the IEC-named operators TwinCAT 3 has with no
library reference, authored per the
[Compatibility Library Authoring policy](../../steering/compatibility-library-authoring.md)
from the public Beckhoff documentation listed under *Allowed inputs used*.
This commit is the durable record of *what was authored from what*: it is
merged as its own non-squashed git entry before the `twincat` base set's keep
list that cites it, and that list is written from this document alone.

It establishes fact 3 of the
[base sets design](../base-sets-and-library-definitions.md) (*Open
questions*): which names of IronPLC's standard tables TwinCAT has with no
library reference, and whether it declares any of them differently from
IEC 61131-3.

## What this spec models

TwinCAT 3 documents its built-in operators in the PLC introduction
(`tc3_plc_intro`), not in a library manual. A project has them with no library
reference. The functions and function blocks of `Tc2_Standard` are not among
them: a project has those only by referencing that library
([tc2-standard.md](tc2-standard.md); ADR-0074, *Facts*).

This spec records, for each operator group, the names, the operands and
results the pages describe, and what the pages say about the number of
operands. It records behavior only where it bears on a declaration or where it
differs from IEC 61131-3, as a note for later work.

## Allowed inputs used

Public Beckhoff Information System pages only (names, operands and the
described behavior; no vendor implementation source, no exported `.library`
files, no IEC standard text). Each page was fetched from
`https://infosys.beckhoff.com/content/1033/tc3_plc_intro/` on 2026-12-24:

| Operator | Page |
|---|---|
| Operators (overview) | `2528853899.html` |
| `ADD` | `2528859275.html` |
| `SUB` | `2528870027.html` |
| `MUL` | `2528864651.html` |
| `DIV` | `2528875403.html` |
| `MOD` | `2528880779.html` |
| `MOVE` | `2528886155.html` |
| `SEL` | `2528956043.html` |
| `MAX` | `2528961419.html` |
| `MIN` | `2528966795.html` |
| `LIMIT` | `2528972171.html` |
| `MUX` | `2528977547.html` |
| `SHL` | `2528934539.html` |
| `SHR` | `2528939915.html` |
| `ROL` | `2528945291.html` |
| `ROR` | `2528950667.html` |
| `NOT` | `2528902283.html` |
| `AND` | `2528907659.html` |
| `OR` | `2528913035.html` |
| `XOR` | `2528918411.html` |
| `GT` | `2528982923.html` |
| `LT` | `2528988299.html` |
| `LE` | `2528993675.html` |
| `GE` | `2528999051.html` |
| `EQ` | `2529004427.html` |
| `NE` | `2529009803.html` |
| `ABS` | `2529095819.html` |
| `SQRT` | `2529101195.html` |
| `LN` | `2529106571.html` |
| `LOG` | `2529111947.html` |
| `EXP` | `2529117323.html` |
| `EXPT` | `2529122699.html` |
| `SIN` | `2529128075.html` |
| `COS` | `2529133451.html` |
| `TAN` | `2529138827.html` |
| `ASIN` | `2529144203.html` |
| `ACOS` | `2529149579.html` |
| `ATAN` | `2529154955.html` |
| Boolean conversion | `2529047435.html` |
| Integer conversion | `2529052811.html` |
| Floating point number conversion | `2529058187.html` |
| Date and time conversion | `2529063563.html` |
| String conversion | `2529074315.html` |
| `TRUNC` | `2529079691.html` |
| `TRUNC_INT` | `2529085067.html` |
| Overloading (`TO_<type>`) | `2529090443.html` |

## Operators

### Arithmetic

- `ADD`: integers, bit strings, `REAL`, `LREAL`, and the time and date types.
  `TIME + TIME` is `TIME`; `TOD + TIME` is `TOD`; `DT + TIME` is `DT`; the long
  forms combine likewise. In ST, `7+2+4+7`. The FBD editor can extend it with
  further inputs.
- `SUB`: integers, bit strings, `REAL`, `LREAL`, and the time and date types.
  `TIME - TIME` is `TIME`; `DATE - DATE` is `TIME`; the other date and time
  differences likewise.
- `MUL`: integers, bit strings, `REAL`, `LREAL` and `TIME`. The FBD editor can
  extend it with further inputs.
- `DIV`: integers, bit strings, `REAL`, `LREAL` and `TIME`.
- `MOD`: integers and bit strings; the integer remainder.
- `MOVE`: assigns its operand.

TwinCAT takes the time and date operands of `ADD`, `SUB`, `MUL` and `DIV`
through these operators. The pages name no `ADD_TIME`, `SUB_TIME`,
`MUL_TIME`, `DIV_TIME`, `ADD_TOD_TIME`, `ADD_DT_TIME`, `SUB_DATE_DATE`,
`SUB_TOD_TIME`, `SUB_TOD_TOD`, `SUB_DT_TIME`, `SUB_DT_DT`, their long forms,
or `CONCAT_DATE_TOD`.

### Selection

- `SEL(G, IN0, IN1)`: `IN0` when `G` is `FALSE`, `IN1` when it is `TRUE`.
- `MAX(IN0, IN1, IN2, ...)` and `MIN(IN0, IN1, IN2, ...)`: any number of
  inputs; any data type.
- `LIMIT(Min, IN, Max)`.
- `MUX(K, IN0, ..., INn)`: any number of inputs after `K`.

### Bit shift and bit string

- `SHL(in, n)`, `SHR(in, n)`, `ROL(in, n)` and `ROR(in, n)`. `ROL` and `ROR`
  take `BYTE`, `WORD`, `DWORD` and `LWORD`. The `SHL` and `SHR` pages do not
  state operand types; their examples shift a `BYTE` and a `WORD` by a `BYTE`
  count.
- `NOT`, `AND`, `OR` and `XOR`: `BOOL`, `BYTE`, `WORD`, `DWORD` and `LWORD`.
  The `XOR` page describes its extended form of more than two inputs.

### Comparison

- `GT`, `GE`, `LT` and `LE`: "if the first operand is greater than the second
  operand" (and so on): two operands, of any basic data type.
- `EQ` and `NE`: compare two operands, of any elementary data type.

No page describes a comparison of more than two operands.

### Numeric

- `ABS`: any numeric basic type in and out.
- `SQRT`, `LN`, `LOG`, `EXP`, `SIN`, `COS`, `TAN`, `ASIN`, `ACOS` and `ATAN`:
  any numeric basic type in; `REAL` or `LREAL` out.
- `EXPT(<base>, <exponent>)`: both inputs any of `SINT`, `USINT`, `INT`,
  `UINT`, `DINT`, `UDINT`, `LINT`, `ULINT`, `REAL`, `LREAL`, `BYTE`, `WORD`,
  `DWORD` and `LWORD`; the page says the return type is always `LREAL`.

### Type conversion

- `<type>_TO_<type>`: the conversion pages give the patterns
  `<type>_TO_BOOL`, `BOOL_TO_<type>`, `<INT type>_TO_<type>`,
  `<type>_TO_<INT type>`, `<type>_TO_REAL`, `<type>_TO_LREAL`,
  `REAL_TO_<type>`, `LREAL_TO_<type>`, `<type>_TO_STRING`,
  `<type>_TO_WSTRING`, `STRING_TO_<type>`, `WSTRING_TO_<type>`,
  `DATE_TO_<type>`, `DT_TO_<type>`, `TOD_TO_<type>`, `LDATE_TO_<type>`,
  `LDT_TO_<type>` and `LTOD_TO_<type>`, where each `<type>` is an elementary
  type. The data type lists on these pages and on `ADD` and `SUB` name
  `TIME_OF_DAY`, `DATE_AND_TIME`, `LTIME_OF_DAY` and `LDATE_AND_TIME` beside
  `TOD`, `DT`, `LTOD` and `LDT`.
- `TRUNC`: converts `REAL` to `DINT`, using the integer part.
- `TRUNC_INT`: converts `REAL` to `INT`.
- `TO_<type>`: conversions that name only the target type, which the page says
  are not part of IEC 61131-3.

No page names a BCD conversion (`BCD_TO_INT`, `INT_TO_BCD`,
`<bit string>_BCD_TO_<type>`, `<type>_TO_BCD_<bit string>`).

## Fact 3

Against the names of IronPLC's Edition 2 tables:

1. **TwinCAT has these with no library reference:**
   - `ADD`, `SUB`, `MUL`, `DIV`, `MOD` and `MOVE`;
   - `SEL`, `MAX`, `MIN`, `LIMIT` and `MUX`;
   - `SHL`, `SHR`, `ROL` and `ROR`;
   - `NOT`, `AND`, `OR` and `XOR`;
   - `GT`, `GE`, `EQ`, `LE`, `LT` and `NE`;
   - `ABS`, `SQRT`, `LN`, `LOG`, `EXP`, `EXPT`, `SIN`, `COS`, `TAN`, `ASIN`,
     `ACOS` and `ATAN`;
   - `TRUNC`;
   - each `<type>_TO_<type>` conversion whose two types are elementary types,
     including those spelled `TIME_OF_DAY`, `DATE_AND_TIME`, `LTIME_OF_DAY` and
     `LDATE_AND_TIME`.
2. **The pages do not name these, so TwinCAT does not have them with no
   library reference:**
   - the typed counters `CTU_DINT`, `CTU_LINT`, `CTU_UDINT`, `CTU_ULINT` and
     the `CTD_` and `CTUD_` forms;
   - the time and date functions `ADD_TIME`, `ADD_LTIME`, `ADD_TOD_TIME`,
     `ADD_LTOD_LTIME`, `ADD_DT_TIME`, `ADD_LDT_LTIME`, `SUB_TIME`, `SUB_LTIME`,
     `SUB_DATE_DATE`, `SUB_LDATE_LDATE`, `SUB_TOD_TIME`, `SUB_LTOD_LTIME`,
     `SUB_TOD_TOD`, `SUB_LTOD_LTOD`, `SUB_DT_TIME`, `SUB_LDT_LTIME`,
     `SUB_DT_DT`, `SUB_LDT_LDT`, `MUL_TIME`, `MUL_LTIME`, `DIV_TIME`,
     `DIV_LTIME` and `CONCAT_DATE_TOD`;
   - the BCD conversions;
   - `Tc2_Standard`'s members (already established).
3. **Number of inputs.** The comparisons take two operands, so the base set's
   comparisons are not extensible. `ADD`, `MUL`, `MAX`, `MIN`, `MUX` and `XOR`
   take more than two.
4. **Declared differently from IEC 61131-3:**
   - `TRUNC` converts `REAL` to `DINT`, where IEC 61131-3 converts any real
     to any integer;
   - `EXPT` returns `LREAL`, and takes integer and bit string bases, where
     IEC 61131-3 returns the type of its real base.

## Behavior notes

Not declarations; recorded for later work on behavior policies:

- `REAL_TO_<integer>` rounds: 1.5 to 2, -1.5 to -2, 1.4 to 1.
- `MUX` with `K` greater than the number of inputs after it gives the last
  input.
- Division by zero raises an exception and stops the task; `MOD` by zero
  depends on the target.
- `SHL` and `SHR` by more than the width of the type depend on the target.
- `STRING_TO_BOOL` is `TRUE` only for `'TRUE'` and `'true'`.
- `STRING_TO_<number>` allows characters after the digits (`'34abc'` is 34)
  and none before them.

## Clearance

No licensed copy of TwinCAT was available to compare against. This spec
records interfaces and documented behavior only; the base set it feeds is a
list of names of IronPLC's own tables.
