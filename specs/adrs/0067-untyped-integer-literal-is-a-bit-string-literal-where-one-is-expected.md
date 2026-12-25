# An Untyped Integer Literal Is a Bit-String Literal Where One Is Expected

status: accepted
date: 2026-11-30
supersedes: ADR-0031 (its bare-integer-literal rule only)
amended: 2026-12-25 (the category of a bitwise operation on literals with the
flag on superseded by ADR-0083; status unchanged for the rest -- see the
postscript at the end)

## Context and Problem Statement

In the strict dialects, IronPLC rejected an untyped integer literal wherever a
bit string was expected, except as an initial value:

```
ob := 16#A5;                        (* P4035, ob : BYTE *)
b_and := b AND 16#0F;               (* P4049, b : BYTE *)
w_shl := SHL(16#0001, n);           (* P4026 *)
lo55 := (w AND 16#00FF) = 16#0055;  (* P4049, w : WORD *)
```

while `x : BYTE := 16#A5` compiled. A program had to write `BYTE#16#A5`, or
compile with `--allow-int-literal-to-bit-string`, which the `Rusty`,
`CODESYS` and `TwinCAT` dialects enable.

[ADR-0031](0031-expanded-implicit-type-widening.md) put the literal behind
that flag. It counted "a bare integer literal `0` passed to a `BYTE`
parameter" among the cross-family conversions, which "cross from ANY_BIT to
ANY_INT, which is outside the standard's implicit widening rules". The
reasoning was about the type hierarchy: IronPLC typed an untyped integer
literal as `ANY_INT` ([ADR-0028](0028-literal-type-inference-across-numeric-families.md)),
and `ANY_INT` and `ANY_BIT` are separate branches. The ADR did not consult
the standard's definition of a literal, and the 2026-09-13 amendment that
relabelled the rule "literal typing" did not revisit it.

The standard says otherwise. In IEC 61131-3:2003:

* §1.3.43 defines an **integer literal** as a "literal which directly
  represents a value of type SINT, INT, DINT, LINT, BOOL, BYTE, WORD, DWORD,
  or LWORD".
* §2.2.1: "The data type of a boolean or numeric literal **can** be specified
  by adding a type prefix", and integer literals "can also be represented in
  base 2, 8, or 16".
* Annex B.1.2.1: `bit_string_literal ::= [ ('BYTE' | 'WORD' | 'DWORD' |
  'LWORD') '#' ] ( unsigned_integer | binary_integer | octal_integer |
  hex_integer)`, where Annex A.1 defines `[S]` as "zero or one occurrence of
  S". An unprefixed `16#A5` or `165` matches this production as well as
  `integer_literal`. IronPLC's parser transcribes it, but tries
  `integer_literal` first, so an unprefixed literal never reached it.
* §2.5.1.5.1, footnote d, uses the form itself: "the value of
  `WORD_BCD_TO_UINT (2#0011_0110_1001)` would be 369", an untyped based
  literal passed to a `WORD` input.

The issue that reported this
([#2554](https://github.com/ironplc/ironplc/issues/2554)) found that matiec,
OpenPLC's fork of it and STruC++ accept the four statements above.
Rejecting them is a defect by [ADR-0036](0036-no-ironplc-dialect.md).

The flag was also broader than its name. It accepted any value typed
`ANY_INT` where a bit string was expected, and IronPLC typed more than
literals that way: the result of `TRUNC`, `BCD_TO_INT` and `SIZEOF`, an
arithmetic operation on literals (`16#0F + 1`) and `ABS(5)`. Those are
integers, which the standard never lets stand for a bit string
(REQ-IC-analyzer-091: `w := TRUNC(r)` reports P4027), but the vendor
dialects accept them through the flag, and programs written for those
dialects may rely on it.

## Decision Drivers

* **The standard defines it.** §1.3.43, the Annex B grammar and the
  standard's own example settle that an unprefixed literal stands for a bit
  string; the strict dialects must accept it (ADR-0036).
* **The strict dialects accept nothing the standard does not.** An integer
  result is not a literal, so `w := TRUNC(r)` stays an error there.
* **The vendor dialects keep what they accept.** Decided by the maintainer:
  CODESYS, TwinCAT and RuSTy keep accepting integer results as bit strings,
  behind a flag named for that rule.
* **A flag names one rule** (the ADR-0031 amendment of 2026-09-13, and
  [ADR-0053](0053-bit-string-arithmetic-behind-its-own-flag.md)).

## Considered Options

* Make the old flag's rule unconditional: accept every `ANY_INT` value as a
  bit string in every dialect
* Accept an untyped unsigned integer literal as a bit string in every
  dialect, and keep integer results behind a flag of their own
* Accept only based literals (`2#`, `8#`, `16#`) in every dialect, and keep
  decimal ones behind the flag
* Keep ADR-0031

## Decision Outcome

Chosen option: "Accept an untyped unsigned integer literal as a bit string in
every dialect, and keep integer results behind a flag of their own".

### What counts as the literal

An unsigned integer literal written without a type prefix, decimal or based
(`165`, `2#1010`, `8#17`, `16#A5`), has a category of its own,
`GenericTypeName::UnsignedIntLiteral`. It is accepted wherever `ANY_INT` is,
and also where a `BYTE`, `WORD`, `DWORD` or `LWORD` (or an `ANY_BIT`
parameter) is expected. Diagnostics show it as `ANY_INT`.

A signed literal is not a bit-string literal: §1.3.82 defines an unsigned
integer as one "not containing a leading plus (+) or minus (-) sign", and
§2.2.1 says based numbers "shall not contain a leading sign". It stays
`ANY_INT`. In a statement, `-5` is a negation of `5`, which is covered by
the next section. The parser does not record a written `+`, so `+5` is
treated as `5`.

`BOOL` is not part of this decision. §1.3.43 lists it too, and §2.2.1 says
Boolean data are represented by the integer literals `0` and `1`, but
whether `x := 1` and `x : BOOL := 1` are accepted without
`--allow-int-to-bool-initializer` is a separate question.

### What an operation on literals is

The standard does not say how an expression of untyped literals is typed, so
this is IronPLC's reading, chosen to accept exactly what typing the literals
by their context would. An operation whose result takes its type from
untyped literal operands computes a value of the category it is declared on,
and the literals stand for the part of that category they can be:

| Operation | Declared on | Result | Example |
|---|---|---|---|
| Arithmetic, negation, `ABS` and other numeric functions | `ANY_NUM` | `ANY_INT` | `16#0F + 1`, `-5`, `ABS(5)` |
| `AND`, `OR`, `XOR`, `NOT`, shifts, rotations | `ANY_BIT` | `UntypedBitString` | `16#0F AND 16#F0`, `SHL(16#0001, n)` |
| `SEL`, `MUX`, `MAX`, `MIN`, `LIMIT`, `MOVE`, parentheses | `ANY`, `ANY_ELEMENTARY` | the literal | `MAX(1, 2)`, `(16#A5)` |

`UntypedBitString` is a bit string whose width its context picks: a `BYTE`,
`WORD`, `DWORD` or `LWORD` accepts it, an integer and `BOOL` do not, and with
no context it is a `DWORD`, the bit string as wide as the `DINT` a literal
defaults to. Diagnostics show it as `ANY_BIT`. So `b := 16#0F AND 16#F0` is
accepted and `i := 16#0F AND 16#F0` on an `INT` is P4035, as `i := b` is.

`ABS` of a literal is replaced by the literal's absolute value after type
resolution. The constant keeps the call's type, so `w := ABS(5)` is still an
integer stored in a `WORD`.

### The flag

`--allow-int-literal-to-bit-string` is removed. Its rule for literals is no
longer an extension, and the rest of it gets a flag named for what it does:
**`--allow-untyped-int-to-bit-string`** accepts an integer whose width its
context picks (`ANY_INT`: `TRUNC(r)`, `BCD_TO_INT(x)`, `SIZEOF(v)`,
`16#0F + 1`, `ABS(5)`) where a bit string is expected. It is enabled in the
`Rusty`, `CODESYS` and `TwinCAT` dialects, the ones that enabled the old
flag.

With the flag on, a bitwise operation on literals stays the literal
category rather than becoming `UntypedBitString`. The literal operands are
accepted as bit strings either way, and with the flag the operation is
judged as one on integers accepted as bit strings, so its result may also be
stored in an integer: the vendor dialects keep accepting
`i := 16#0F AND 16#F0` and `i := NOT 16#0F`, as they did.

### Consequences

* Good, because the strict dialects accept the standard's own examples, and
  the program in the issue compiles and computes what the standard says:
  `ob = 16#A5`, `b AND 16#0F = 16#0C`, `SHL(16#0001, 0) = 16#0001`, and
  `(16#1255 AND 16#00FF) = 16#0055` is `TRUE`.
* Good, because the strict dialects still reject integer results as bit
  strings, so REQ-IC-analyzer-091 holds and no arithmetic on bit strings
  slips in through a literal (`b := 16#0F + 1` is P4035; ADR-0053).
* Good, because the vendor dialects accept what they accepted, and
  `b := 16#0F AND 16#F0`, which reported P9998 (an internal error) there,
  now compiles.
* Bad, because a script that passes `--allow-int-literal-to-bit-string`
  explicitly now gets a command-line error. The dialect presets are
  unaffected. In the strict dialects the old flag can simply be dropped; to
  keep its whole behaviour, pass `--allow-untyped-int-to-bit-string`.
* Neutral, because the analyzer gains two categories that IEC 61131-3 does
  not name. Their names in a type name contain spaces, so no declaration can
  name them.
* Neutral, because some rejected programs report a different problem code in
  the strict dialects: `i := 16#0F AND 16#F0` on an `INT` reports P4035 for
  the assignment instead of P4049 for each operand, and `i := SHL(1, n)`
  reports P4027 instead of P4026.

## Pros and Cons of the Options

### Make the old flag's rule unconditional

* Good, because it is the smallest change.
* Bad, because the strict dialects would accept `w := TRUNC(r)`,
  `w := ABS(5)` and `b := 16#0F + 1`, which the standard does not, against
  ADR-0036 and REQ-IC-analyzer-091.

### Literals in every dialect, integer results behind their own flag

* Good, because each dialect accepts what its target does.
* Bad, because the analyzer has to tell a literal from an integer result,
  which it could not while both were `ANY_INT`. A prefactor
  ([#2653](https://github.com/ironplc/ironplc/pull/2653)) gave the literal its
  own category first.

### Based literals only

* Bad, because the standard draws no such line: §1.3.43 covers every integer
  literal, and the `bit_string_literal` production lists `unsigned_integer`
  (decimal) beside the based forms. `b AND 15` would stay rejected.

### Keep ADR-0031

* Bad, because the strict dialects would keep rejecting what the standard
  defines, which ADR-0036 calls a defect.

## More Information

Measured on the change against `main`, with `w : WORD`, `b : BYTE`,
`i : INT`, `r : REAL` and `n : INT`:

| Statement | Strict before | Strict after | Vendor dialects |
|---|---|---|---|
| `b := 16#A5;`, `b := 165;` | P4035 | accepted | accepted (unchanged) |
| `b := b AND 16#0F;` | P4049 | accepted | accepted (unchanged) |
| `w := SHL(16#0001, n);` | P4026 | accepted | accepted (unchanged) |
| `x := w = 16#0055;` | P4049 | accepted | accepted (unchanged) |
| `b := 16#0F AND 16#F0;` | P4035, P4049 ×2 | accepted | P9998 → accepted |
| `w := TRUNC(r);` | P4027 | P4027 | accepted (unchanged) |
| `b := 16#0F + 1;`, `w := ABS(5);` | P4035 | P4035 | accepted (unchanged) |
| `i := 16#0F AND 16#F0;` | P4049 ×2 | P4035 | accepted (unchanged) |

The design is in
[Expression Type Resolution](../design/expression-type-resolution.md),
*Untyped integer literals* (REQ-ETR-analyzer-012 to 016), and the comparison
requirements REQ-CMP-analyzer-010 to 012 in
[Comparison Operand Type](../design/comparison-operand-type.md) follow it.

### Postscript (2026-12-25): BOOL, and a bitwise operation with the flag on

[ADR-0083](0083-integer-literals-0-and-1-are-boolean-data-where-a-bool-is-stored.md)
answers the question this ADR left open for `BOOL`: the literals 0 and 1 are
accepted where a `BOOL` is stored, in every dialect. A `BOOL` accepts the
literal category, so a bitwise operation on literals can no longer stay in it
with `--allow-untyped-int-to-bit-string` on, or `x := NOT 1` would be accepted
there. It is `ANY_INT` instead, which the flag accepts in the same bit strings
and integers as before.
