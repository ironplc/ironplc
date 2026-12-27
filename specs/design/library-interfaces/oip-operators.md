# Library Interface Spec: Open Industry Project Standard Functions

Clean-room interface spec of the standard functions and function blocks the
Open Industry Project (OIP) documents for its Structured Text engine, authored
per the
[Compatibility Library Authoring policy](../../steering/compatibility-library-authoring.md)
and [Base Set Authoring](../../steering/base-set-authoring.md) from the OIP
documentation listed under *Allowed inputs used*. This commit is the durable
record of *what was authored from what*: it is merged as its own non-squashed
git entry before the base set the `oip` profile selects is added.

## What this spec models

OIP is a plant simulator with its own Structured Text engine. Its functions
and function blocks exist with no library reference: OIP has no libraries. So
the base set holds every name of IronPLC's standard tables that OIP has.

OIP's language changes quickly. This spec describes one version of it, the
commit that IronPLC's end-to-end test pins (`oip_commit` in the root
`justfile`). Moving that pin means checking this spec again.

## Allowed inputs used

Files of the public repository
<https://github.com/Open-Industry-Project/Open-Industry-Project> at commit
`cd4b1d420df19aea7884d25b668b9ac65b511ae1`, read on 2026-12-27:

| Subject | File |
|---|---|
| The language, its library and its behavior | `docs/st-conformance.md` |
| Ladder boxes named after operators | `docs/ladder.md` |
| The published list of functions, conversions and function blocks | `public/st-capabilities.json` |

`public/st-capabilities.json` is the data of the documentation page
<https://www.openindustryproject.org/plc/>. Its `functions.named` lists 188
functions, `functions.conversions.verified` lists the conversions that have
been checked, and `functionBlocks` lists 25 function blocks.

OIP is MIT licensed and its source is public. No source was read: nothing
under `src/`, `engine/` or `scripts/`. No IEC standard text was used.

## Facts

Against the names of IronPLC's standard tables:

1. **Edition.** Edition 3's. OIP documents `CTU`, `CTD` and `CTUD` in typed
   forms and the 64-bit time types' functions. Of the four names Edition 3's
   tables add to Edition 2's (`ATAN2`, `CTU_INT`, `CTD_INT` and `CTUD_INT`)
   OIP lists none, so the two editions' tables give the same base set.
2. **Names.** When this was written, OIP had 415 of the 704 names in the Edition 3
   tables and did not have the other 289.
   - **It has these:**
     - `ABS`, `SQRT`, `LN`, `LOG`, `EXP`, `EXPT`, `SIN`, `COS`, `TAN`,
       `ASIN`, `ACOS`, `ATAN` and `TRUNC`;
     - `ADD`, `SUB`, `MUL`, `DIV` and `MOVE`;
     - `GT`, `GE`, `EQ`, `LE`, `LT` and `NE`;
     - `MIN`, `MAX`, `LIMIT`, `SEL` and `MUX`;
     - `SHL`, `SHR`, `ROL` and `ROR`;
     - `LEN`, `LEFT`, `RIGHT`, `MID`, `CONCAT`, `INSERT`, `DELETE`, `REPLACE`
       and `FIND`;
     - `TON`, `TOF`, `TP`, `R_TRIG`, `F_TRIG`, `SR` and `RS`;
     - `CTU`, `CTD` and `CTUD`, each also with the suffix `_DINT`, `_LINT`,
       `_UDINT` or `_ULINT`;
     - every `ADD_`, `SUB_`, `MUL_` and `DIV_` function of the time and
       calendar types that the tables have, and `CONCAT_DATE_TOD`;
     - `BCD_TO_INT` and `INT_TO_BCD`; `<bit string>_BCD_TO_<type>` and
       `<type>_TO_BCD_<bit string>` for `USINT`, `UINT`, `UDINT` and `ULINT`
       with `BYTE`, `WORD`, `DWORD` and `LWORD`;
     - the conversions between two integer or real types, between two bit
       string types, and between the two groups;
     - the conversions between `BOOL` and an integer or bit string type;
     - the conversions between a number or bit string and `TIME` or `LTIME`,
       both ways;
     - the conversions between `STRING` and a number or bit string that the
       tables have, both ways;
     - `DT_TO_DATE` and `DT_TO_TOD`, "and the long names":
       `DATE_AND_TIME_TO_DATE` and `DATE_AND_TIME_TO_TIME_OF_DAY`.
   - **It refuses these:** the conversions between `DATE`, `TOD`, `DT`,
     `LDATE`, `LTOD` or `LDT` and a number or bit string, both ways, in every
     spelling of the type names. "Conversion to or from a number is refused,
     this engine's rule."
   - **It has these only as operators:** `AND`, `OR`, `XOR`, `NOT` and `MOD`.
     "Ladder boxes can name AND, OR, XOR, NOT and MOD as functions. In ST
     these are operators."
   - **It does not list these:** `ATAN2`, `CTU_INT`, `CTD_INT` and
     `CTUD_INT`.
3. **Number of inputs.** `GT`, `GE`, `EQ`, `LE` and `LT` take more than two
   inputs: "the comparison chains `GT`/`GE`/`EQ`/`LE`/`LT`/`NE`, `GT(a, b, c)`
   meaning `a > b AND b > c`". That sentence also names `NE`, which IEC 61131-3
   and IronPLC's tables give two inputs. The documentation does not say how
   many inputs `CONCAT` takes. No example gives it more than two. IEC 61131-3
   makes it extensible, OIP says it uses IEC's parameter names, "`IN1` through
   `INn`", and it records no divergence for `CONCAT`, so the base set keeps it
   extensible.
4. **Declared differently from IEC 61131-3:** none that the documentation
   names. It says a formal call uses "IEC's parameter names", and gives these
   declarations by example: `LIMIT(MN, IN, MX)`, `MID(IN, L, P)`, `IN1` through
   `INn`, and `K` with `IN0` onwards for `MUX`.
5. **Names outside the tables.** All of these are OIP's with no reference.
   IronPLC has none of them, and the base set does not add them:
   - function blocks: `RTC`, `SEMA` and `MUTEX`;
   - functions on those: `SEMA_ACQUIRE`, `SEMA_TRY_ACQUIRE`, `SEMA_RELEASE`,
     `MUTEX_LOCK`, `MUTEX_TRYLOCK` and `MUTEX_UNLOCK`;
   - `ASSERT`, `IS_VALID`, `IS_VALID_BCD`, `LEN_MAX`, `LEN_CODE_UNIT` and
     `DAY_OF_WEEK`;
   - `MULTIME` and `DIVTIME`;
   - `CONCAT_DATE`, `CONCAT_TOD`, `CONCAT_DT`, `CONCAT_LDATE`, `CONCAT_LTOD`,
     `CONCAT_LDT`, `CONCAT_DATE_LTOD` and `CONCAT_LDATE_LTOD`;
   - the short forms `TO_<type>`, and `TRUNC_<type>`, `REAL_TRUNC_<type>` and
     `LREAL_TRUNC_<type>`;
   - `BCD_TO_<type>` and `<type>_TO_BCD` for the unsigned integers;
   - the six conversions between a string and an `ARRAY OF BYTE`;
   - the conversions to or from `CHAR`, `WCHAR`, `UCHAR`, `WSTRING` and
     `USTRING`, between `BOOL` and a real, string or duration type, between a
     time or calendar type and `STRING`, and between the short and long time
     types.

   The conversions from `TIME`, `LTIME`, `TOD`, `DATE` and `DT` (in every
   spelling) to `STRING` have since joined IronPLC's tables, so the base set
   keeps them. They write the text every profile writes
   ([twincat-time-to-string.md](twincat-time-to-string.md)); whether OIP writes
   the same text is not established.

   `LOWER_BOUND` and `UPPER_BOUND` are part of the dialect in IronPLC
   (`--allow-variable-length-arrays`), not of a base set.
6. **Names only through a library.** None.

## Behavior notes

Not declarations; recorded for the profile's behavior policies and for its
documentation:

- `F_TRIG` does not pulse on its first call.
- A `STRING` declared with no length holds 80 characters.
- `STRING_TO_<number>` converts a leading numeric prefix, and gives 0 when
  there is none.
- The unsigned BCD decoders give 0 when a digit is above nine. `BCD_TO_INT`
  counts such a digit at its raw value instead.
- `<type>_TO_BCD_<bit string>` keeps the low digits that fit. `INT_TO_BCD`
  gives 0 for a negative value.
- An out-of-range `MUX` selector gives 0.
- An out-of-range length or position of a string function is clamped.
- A shift of a bit string by its whole width or more gives 0.
- `CTU` stops at the greatest value of its type and `CTD` at 0. `CTUD` stops at
  the greatest value and at the least, which is 0 for an unsigned type.
- A program's own function block named after a standard one replaces it.

## Clearance

OIP's source is public under the MIT license, and it was deliberately not
read or compared against: this spec records interfaces and documented behavior
only.
