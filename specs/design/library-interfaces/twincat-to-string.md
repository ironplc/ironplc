# Library Interface Spec: TwinCAT's Overloaded `TO_STRING`

Clean-room behavior spec of TwinCAT 3's `TO_STRING`, the conversion to
`STRING` that names only its target type. It was authored per the
[Compatibility Library Authoring policy](../../steering/compatibility-library-authoring.md)
from the inputs listed under *Allowed inputs used*. This commit is the durable
record of *what was authored from what*: it is merged as its own non-squashed
git entry before the code that declares `TO_STRING`.

[twincat-operators.md](twincat-operators.md) lists the `TO_<type>` conversions
among TwinCAT's operators but does not model them. This spec establishes what
`TO_STRING` takes and what it returns. How IronPLC declares it is a separate
decision, recorded where that decision is made.

## Allowed inputs used

**Public Beckhoff Information System pages**, fetched from
`https://infosys.beckhoff.com/content/1033/tc3_plc_intro/` on 2026-12-28:

| Page | File |
|---|---|
| Overloading | `2529090443.html` |
| String conversion | `2529074315.html` |

**TcUnit**, MIT licence, at the tag `1.3.1` (commit
`fac42a5ee404c5f06ae7a1eac86716b2a1356a1a`) of
`https://github.com/tcunit/TcUnit`. It is a TwinCAT library project, not vendor
material. The project owner decided to use it as an input. The files read:

- `TcUnit/TcUnit/POUs/FB_AdsTestResultLogger.TcPOU`, line 143: a call of
  `TO_STRING`;
- `TcUnit/TcUnit/DUTs/ST_TestSuiteResult.TcDUT`: the type of that call's
  operand.

No vendor implementation source, no exported `.library` file and no text of
IEC 61131-3 was used.

## Facts

### Documented by Beckhoff

1. **An overloaded conversion names only its target type.** The operators
   "convert values to other data types, explicitly specifying only a target
   data type and no initial data type (data type of the operand)". The page
   calls this an "overloaded conversion" (Overloading).
2. **`TO_STRING` is one of them.** The page lists `TO_STRING` and `TO_WSTRING`
   with the other `TO_<type>` operators (Overloading).
3. **The typed conversions' rules apply.** "The rules for typed conversions
   also apply to overloading" (Overloading). The typed conversion to `STRING`
   is `<type>_TO_STRING` (String conversion).
4. **They are not part of IEC 61131-3.** The page says to use the
   `<type>_TO_<another type>` operators instead, for code that follows
   IEC 61131-3 strictly (Overloading).
5. **One operand**, a variable name or a literal:
   `<Variablenname> := <TO Operator> ( <Operand> );` (Overloading). The page
   shows no call with a named input.
6. **Example.** `TO_STRING(342)` gives `'342'` (Overloading).
7. **Left-aligned and cut.** A conversion to `STRING` stores the value as a
   left-aligned string, cut if it is too long for the result
   (String conversion).
8. **Enumerations.** `TO_STRING` also takes a variable or a component of an
   enumeration. Where the enumeration's declaration carries the attribute
   `'to_string'` (from TwinCAT 3.1 Build 4024), the result is the component's
   name, such as `'eInit'`. Where it does not, the result is the component's
   number, such as `'0'` (String conversion).

The Overloading page's example has two mistakes, which this spec does not take
as facts. `TO_INT(fNumber1)` names a variable the example never declares, and
`dEvent := TO___UXINT(nNumber2)` assigns to a `DATE`.

### Observed in TcUnit

9. **A subrange operand.** TcUnit, a project built with TwinCAT, calls
   `TO_STRING(TcUnitTestResults.TestSuiteResults[PrintingTestSuiteResultNumber].NumberOfTests)`.
   The operand's type is `UINT(0..GVL_Param_TcUnit.MaxNumberOfTestsForEachTestSuite)`,
   a subrange of `UINT`. This shows that TwinCAT accepts the call. TcUnit does
   not record the text it gives.

### What the facts establish

- **The operand's type selects the conversion.** For an operand of a type `T`
  for which TwinCAT has `T_TO_STRING`, `TO_STRING(x)` gives what
  `T_TO_STRING(x)` gives (facts 1 and 3).
- **Which types those are.** TwinCAT has `<type>_TO_STRING` for each
  elementary type, as [twincat-operators.md](twincat-operators.md) (fact 3)
  establishes, and `BOOL_TO_STRING`, as [tc2-builtins.md](tc2-builtins.md)
  establishes. The text of the date and time conversions is established by
  [twincat-time-to-string.md](twincat-time-to-string.md).
- **The call takes one operand, by position** (fact 5).
- **The result is a `STRING`**, cut as a typed conversion's is (fact 7).
- **A subrange operand is accepted** (fact 9).

### Not established by these inputs

- **The type of an untyped literal operand.** Fact 6's text is the same for
  every integer type, so it does not show which conversion TwinCAT selects.
  Nothing shows which one it selects for a real literal, such as `1.5`.
- **Which conversion a subrange operand selects.** Fact 9 shows only that the
  call is accepted.
- **Whether a named input is accepted**, such as `TO_STRING(IN := x)`.
- **An operand of type `STRING`**, or of a type with no `<type>_TO_STRING`:
  whether TwinCAT accepts it, and what it gives.
- **An enumeration operand** beyond fact 8. This spec covers the elementary
  types only. An enumeration's `TO_STRING` depends on the attribute and on
  the enumeration's own names, so it needs work of its own.

The implementation's choice for each of these is recorded where the
implementation is documented, marked as not established. A later observation
of TwinCAT can then confirm or correct it.

## Clearance

No licensed copy of TwinCAT was available to compare against.
