# Design: Comparison Operand Type

status: implemented
date: 2026-09-30

## Problem

A comparison (`=`, `<>`, `<`, `<=`, `>`, `>=`, and the function forms `EQ`,
`NE`, `LT`, `LE`, `GT`, `GE`) has a `BOOL` result, but its operands are
compared at some operand type, and the bytecode compares at one operation
width and signedness. Codegen used to choose the type of the left operand, so
a wider right operand was truncated first: `DINT 1 < LINT 4294967297` compared
`1 < 1` and gave FALSE while `LINT 4294967297 > DINT 1` gave TRUE
([#1920](https://github.com/ironplc/ironplc/issues/1920)). The function form
compared at the type of the enclosing expression instead, the `BOOL` it is
assigned to, so `GT(l1, l2)` truncated two `LINT` operands to 32 bits.

## Operand type

A comparison is computed at the type one operand widens to, whichever side it
is on. That is the choice the numeric arithmetic overload makes for its result
(see [Arithmetic Operator Overloads](arithmetic-operator-overloads.md)): the
operand the other is acceptable as by the implicit widening of
`type_compat::are_types_compatible` (ADR-0028, ADR-0029, ADR-0031, and the
short-to-long widening of a temporal family from the ADR-0025 amendment). Both
ask `intermediates::common_operand`, so a comparison and an arithmetic
expression on the same pair agree. The analyzer exposes the answer as
`comparison_operand_type`, a pure function of the two operand types. An
untyped real literal beside an integer compares at `REAL`, the type the
literal defaults to (ADR-0028), when the integer widens to it, as `i * 1.5`
computes at `REAL`; a comparison and an arithmetic expression on the same
pair still agree.

**REQ-CMP-analyzer-001** The operand type of a comparison of two integer types, one of which widens to the other, is the wider one whichever side it is on: `DINT` and `LINT` compare as `LINT`, as do `LINT` and `DINT`.

**REQ-CMP-analyzer-002** The operand type of a comparison of two bit-string types is the wider one: `DWORD` and `LWORD` compare as `LWORD`.

**REQ-CMP-analyzer-003** The operand type of a comparison of `REAL` and `LREAL` is `LREAL`, and of an integer that widens losslessly to a real and that real is the real: `INT` and `REAL` compare as `REAL`.

**REQ-CMP-analyzer-004** The operand type of a comparison of the short and long types of one temporal family is the long type: `TIME` and `LTIME` compare as `LTIME`, `DATE_AND_TIME` and `LDATE_AND_TIME` as `LDATE_AND_TIME`.

**REQ-CMP-analyzer-005** The operand type of a comparison of an untyped literal and a concrete type it is acceptable as is the concrete type: `1` and `LINT` compare as `LINT`.

**REQ-CMP-analyzer-006** A comparison of two types neither of which widens to the other, such as `DINT` and `UDINT`, has no operand type.

**REQ-CMP-analyzer-014** The operand type of a comparison of an untyped real literal and an integer that widens losslessly to `REAL` is `REAL`, the type the literal defaults to (ADR-0028): `INT` and `1.5` compare as `REAL`, and `DINT` and `1.5` have no operand type, as `DINT` and `REAL` have none.

An extensible comparison, `GT(a, b, c)`, compares each input with the next
(see [Keyword Function Forms](keyword-function-forms.md)). Every input
compares at one type, the type all of them compute at by
`common_operand_of`, as `MAX(a, b, c)` computes at it. The analyzer exposes
it as `comparison_operand_type_of`, which for two inputs is
`comparison_operand_type`. One type, rather than a type for each adjacent
pair, is what an input's one `ImplicitConversion` can record (ADR-0056), and
it is what IEC 61131-3's "every input of the same type" becomes under the
implicit conversions. It also accepts inputs no adjacent pair has a type
for: `LT(d, u, l)` on a `DINT`, a `UDINT` and an `LINT` compares all three
at `LINT`.

**REQ-CMP-analyzer-015** The operand type of an extensible comparison of three or more inputs is the type every input computes at, as for `MAX` of them: `INT`, `LINT` and `DINT` compare as `LINT`; `DINT`, `UDINT` and `LINT` as `LINT`; `INT`, `1.5` and `INT` as `REAL`; and `DINT`, `DINT` and `UDINT` have no operand type.

## Operand check

IEC 61131-3 declares the comparison functions over `ANY_ELEMENTARY` with
every input of the same type. The implicit conversions above relax "the same
type" to "one widens to the other", as they do for the arithmetic operators,
so a comparison with no operand type has no type that holds both operands
and the analyzer reports it (`rule_comparison_operand_type`). It reports
P4049, the code `d + r` reports for the same pair, so an arithmetic operator
and a comparison accept the same operand pairs.

Dialect leniency comes through the relation, not through the rule: the flags
that make a pair acceptable to an assignment or an arithmetic operator
(`--allow-cross-family-widening`, `--allow-cross-family-conversion`,
`--allow-untyped-int-to-bit-string`, on in the CODESYS and TwinCAT dialects)
make it acceptable to a comparison. CODESYS goes further and accepts a
`DINT` and a `REAL`, or a `DINT` and a `UDINT`, with an implicit conversion
(and a warning); no dialect of this project does that for an arithmetic
operator either, so none does it for a comparison. Reporting these pairs in
every dialect, CODESYS and TwinCAT included, was decided on 2026-10-21: a
narrowing is never implicit, and a widening is what ADR-0029 and ADR-0031
allow ([#2347](https://github.com/ironplc/ironplc/issues/2347)).

A subrange is judged at its base type, the type it is operated at
(REQ-IC-analyzer-092). An operand whose resolved type the relation cannot
judge (an enumeration, a structure, `NULL`) is left alone, as the other
operand rules leave it. Two string operands are left to the string encoding
check (P4034).

**REQ-CMP-analyzer-007** The analyzer reports P4049 for a comparison of two types neither of which widens to the other, naming the operator and both types: `DINT < UDINT`, `DINT = REAL`, `TIME > DATE`, `WORD <= INT`.

**REQ-CMP-analyzer-008** The analyzer reports P4049 for a call to `EQ`, `NE`, `LT`, `LE`, `GT` or `GE` on two inputs whose types neither widens to the other, as for the operator.

**REQ-CMP-analyzer-009** The analyzer accepts a comparison of two types one of which widens to the other: `DINT < LINT`, `INT > REAL`, `BYTE <> LWORD`, `DATE_AND_TIME < LDATE_AND_TIME`.

**REQ-CMP-analyzer-010** The analyzer accepts a comparison of an untyped literal with an operand whose category holds it, the literal taking the operand's type: `UDINT > 3`, `REAL < 1`, `LREAL >= 1.5`, and `WORD <> 16#0055`, since an unsigned integer literal is also a bit-string literal (ADR-0067).

**REQ-CMP-analyzer-011** The analyzer reports P4049 for a comparison of an untyped literal with an operand whose category does not hold it and that does not widen to the literal's default type (REQ-CMP-analyzer-014), as for an assignment: `DINT < 1.5`, `TIME > 0`, and `WORD <> -1`, whose negation is an integer and not a bit string (ADR-0067).

**REQ-CMP-analyzer-012** A flag that makes one type acceptable as another (`--allow-cross-family-widening`, `--allow-cross-family-conversion`, `--allow-untyped-int-to-bit-string`) makes a comparison of the two acceptable: `UDINT = DWORD`, `BYTE < INT` and `WORD <> TRUNC(r)` are accepted in the CODESYS dialect and reported in the default one.

**REQ-CMP-analyzer-013** The analyzer reports P4049, in every dialect, for a comparison of a `BOOL` with a bit string or an integer and of a number with a string: `w = b` on a `WORD` and a `BOOL`, `b = 1`, `k = s` on a `DINT` and a `STRING`, and `k = 'abc'`.

**REQ-CMP-analyzer-016** The analyzer reports P4049 for a call to `GT`, `GE`, `EQ`, `LE` or `LT` on three or more inputs that have no operand type (REQ-CMP-analyzer-015), naming the function and the type of each input by its parameter: `GT(d, i, u)` on a `DINT`, an `INT` and a `UDINT` names `IN1=DINT`, `IN2=INT` and `IN3=UDINT`. It accepts three or more inputs that have one, and three or more strings.

## Codegen

The analyzer records the operand type on the operands themselves (ADR-0056):
`xform_insert_implicit_conversions` gives an untyped literal operand the
operand type and wraps an operand of another type in an `ImplicitConversion`
to it (see [Implicit Conversions](implicit-conversions.md)). Codegen compiles
a comparison at its left operand's type and a conversion from the operand's
own type, which is what widens it by its own signedness: an unsigned integer,
a bit string or a date type (unsigned, ADR-0025) is zero-extended, a signed
integer or a `TIME` (ADR-0021) is sign-extended, and an integer is converted
to a real.

A comparison with no operand type takes the concrete left operand's type,
else the concrete right operand's, as codegen chose before this design. A
pair of types the operand check judges has no operand type only when neither
widens to the other, and is reported (REQ-CMP-analyzer-007).

The operator and the function form compile through the same routine, so the
two spellings cannot diverge. The function form used to fold its inputs at the
type of the enclosing expression, which compared two `STRING` operands as the
integers on the stack rather than through the string comparison.

**REQ-CMP-codegen-001** A comparison of two integers computes at the wider type whichever side it is on, so `DINT 1 < LINT 4294967297` and `LINT 4294967297 > DINT 1` are both TRUE.

**REQ-CMP-codegen-002** A narrower unsigned operand is zero-extended to the operand type, so `UDINT 4000000000 = ULINT 4000000000` and `DWORD 16#FFFFFFFF = LWORD 16#FFFFFFFF` are TRUE.

**REQ-CMP-codegen-003** A `REAL` compared with an `LREAL` is converted to `LREAL`, so `REAL 1.0 < LREAL 1.00000001` is TRUE.

**REQ-CMP-codegen-004** A short temporal operand is widened to the long type by its signedness, so a `DATE_AND_TIME` compares below an `LDATE_AND_TIME` after 2106, and a negative `TIME` below an `LTIME` of zero.

**REQ-CMP-codegen-005** A call to `EQ`, `NE`, `LT`, `LE`, `GT` or `GE` compiles as the operator expression on its two inputs, whatever the type it is assigned to: `GT(l1, l2)` on two `LINT` operands computes at `LINT`, and `EQ(s, s)` on a `STRING` compares the strings.

**REQ-CMP-codegen-006** Every input of an extensible comparison is converted to its operand type, so `LT(d, u, l)` on a `DINT` 1, a `UDINT` 4000000000 and an `LINT` 8589934593 is TRUE, where compared at `DINT` the `UDINT` would be negative.

## Out of scope

- Converting a pair with no operand type to a type that holds both (`LREAL`
  for `DINT` and `REAL`, `LINT` for `DINT` and `UDINT`), as CODESYS does.
- A string comparison takes its own path and is unchanged but for being
  reachable from the function form: lowering compares the order the
  `CompareString` or `CompareWString` intrinsic gives the two strings with
  zero (`string_compare` in `lowering/src/string.rs`), for the operator and
  the function form alike.
