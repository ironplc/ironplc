# The Integer Literals 0 and 1 Are Boolean Data Where a BOOL Is Stored

status: accepted
date: 2026-12-25
supersedes: ADR-0067 (the category of a bitwise operation on literals with
`--allow-untyped-int-to-bit-string` on only)

## Context and Problem Statement

IronPLC rejected an integer literal wherever a `BOOL` was stored:

```
x := 1;              (* P4035, x : BOOL *)
t(IN := 1);          (* P4026, t : TON *)
v : BOOL := 1;       (* P4022, without --allow-int-to-bool-initializer *)
```

An element of an array, a field of a structure and the default of a type
accepted 0 and 1 in every dialect, and gave an internal error (P9998) for any
other number.

[ADR-0067](0067-untyped-integer-literal-is-a-bit-string-literal-where-one-is-expected.md)
decided that an untyped integer literal stands for a `BYTE`, `WORD`, `DWORD` or
`LWORD`, and left `BOOL` as a separate question. This is its answer.

IEC 61131-3:2003 §2.2.1 says that Boolean data "shall be represented by integer
literals with the value zero (0) or one (1), or the keywords FALSE or TRUE",
and that the prefix `BOOL#` is optional. The vendors' documentation agrees as
far as it goes:

| Target | What it documents |
|---|---|
| RuSTy | The [manual](https://plc-lang.github.io/rusty/print.html) assigns 1 to a `BOOL` as `TRUE`, and calls assigning 5 an error |
| CODESYS | [`BOOL`](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_datatype_bool.html) has the values `TRUE` (1) and `FALSE` (0). No example assigns `1` |
| TwinCAT | [`BOOL`](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529394315.html) has the values `TRUE` (1) and `FALSE` (0). No example assigns `1` |

In which dialects is the literal accepted, where, and what is reported for
another number?

## Decision Drivers

* **A strict dialect accepts what the standard defines.** Rejecting it is a
  defect ([ADR-0036](0036-no-ironplc-dialect.md)).
* **A `BOOL` is not a number.** `c = 1` and `IF n THEN` are reported because
  they usually mean something else.
* **A problem code says what is wrong.** `x := 2` is not a type mismatch, when
  `x := 1` is accepted.

## Considered Options

* Accept 0 and 1 where a `BOOL` is stored, in every dialect
* Accept them there and as operands and conditions too
* Accept them behind a flag, extending `--allow-int-to-bool-initializer` from
  initial values to every stored value

## Decision Outcome

Chosen option: "Accept 0 and 1 where a `BOOL` is stored, in every dialect".

**A literal is accepted where it is stored.** That is an assignment, an
argument, an input of a function block, a function's result and an initial
value, and a `BOOL` input of a standard function. A selection of literals
(`SEL(c, 0, 1)`, `MOVE(1)`) is stored as a literal is, as ADR-0067 decided for
a bit string.

**A number is not an operand or a condition.** `c = 1` and `c AND 1` stay
P4049, and `IF 1` and `WHILE 0` stay P4072. Nothing is stored there, and the
sentence in §2.2.1 is about how data are represented.

**An operation on literals is not a literal.** `NOT 1`, `1 AND 0` and `0 + 1`
are not accepted, in any dialect. The first two compute a bit string (ADR-0067),
and `NOT 1` on one is not the `FALSE` a reader may expect. In the vendor
dialects ADR-0067 left a bitwise operation on literals in the literal's own
category, which would have accepted `x := NOT 1` there and nowhere else. It is
now an integer whose width its context picks, which those dialects still accept
where a bit string or an integer is expected.

**A literal with a sign or a prefix is not one that stands for a `BOOL` in a
statement.** `x := -1` and `x := INT#1` stay P4035: the first is a negation,
and the second names another type.

**An initial value is judged by its value alone.** `v : BOOL := INT#1` is
accepted, as `v : BYTE := INT#1` and `[INT#1, INT#0]` already were, because a
declaration's constant is stored as a value of the declared type whatever its
prefix.

**Another number is P2053.** `x := 2` and `v : BOOL := -1` report "Integer
literal stored as a BOOL or BIT is not 0 or 1". P2026 reports a constant outside
the range of its type, and names a minimum and a maximum; a `BOOL` holds no
range of integers.

**`BIT` follows `BOOL`.** The same literals stand for a `BIT`, in the dialects
that have the type.

**The flag is removed.** `--allow-int-to-bool-initializer` accepted
`v : BOOL := 1`, which every dialect now accepts.

### Consequences

* Good, because the standard's own representation of Boolean data compiles in
  every dialect.
* Good, because `[5, 0]` in an `ARRAY OF BOOL`, and the same mistake in a
  structure or a type's default, is reported at the literal instead of as an
  internal error.
* Good, because no program that compiled is rejected.
* Bad, because a command line that passes `--allow-int-to-bool-initializer` now
  gets an error. The flag can be dropped.
* Bad, because `x := 1` is accepted and `x = 1` is not, which has to be
  explained. P4049 names the operand types, and the page of `BOOL` states the
  rule.
* Neutral, because `x := 2` reports P2053 where it reported P4035, P4026 or
  P4022.

## Pros and Cons of the Options

### Operands and conditions too

* Good, because `x = 1` would mean what `x := 1` does.
* Bad, because `IF 1` and `c AND 1` would be accepted with no source, standard
  or vendor, that shows them.
* Bad, because `c AND 1` is more often a bitwise operation on the wrong
  variable than a Boolean one.

### Behind a flag

* Bad, because the strict dialects would keep rejecting what the standard
  defines.
* Bad, because a flag names an extension, and this is not one.

## More Information

The design is in
[Expression Type Resolution](../design/expression-type-resolution.md),
*Untyped integer literals* (REQ-ETR-analyzer-019 to 022), and
[The BIT Data Type](../design/bit-data-type.md) (REQ-BIT-analyzer-014).
