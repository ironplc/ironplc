# Implicit Integer Conversion That May Change the Value Is Behind a Flag

status: accepted
date: 2026-12-25
amended: 2026-12-27 (cross-reference to a requirement that was renumbered)

## Context and Problem Statement

[ADR-0029](0029-implicit-integer-widening.md) and
[ADR-0031](0031-expanded-implicit-type-widening.md) convert a value implicitly
only where the target holds every value of its type, apart from a bit string
and the unsigned integer of its width. A `DINT` stored in an `INT` is an error
in every dialect, and the program must call a conversion function.

RuSTy accepts it. Its manual
([Basic Types](https://plc-lang.github.io/rusty/user/language/basic-types.html),
*Conversion between types*) says that the narrowing direction "also compiles,
but the value can change, so the compiler warns", and that the target keeps
the low bits: an `INT` of 300 stored in a `SINT` is 44. It says the same of a
conversion between a signed and an unsigned type, and that "the bit strings
count as unsigned". Code written for RuSTy relies on it: `INT_TO_BYTE(TRUNC(x))`
passes a `DINT` to an `INT` input.

How does IronPLC compile such code?

## Decision Drivers

* **A lossy conversion is easy to write by accident**, which is why ADR-0029
  and ADR-0031 left it out.
* **IronPLC accepts what a real target accepts, and nothing else**
  ([ADR-0036](0036-no-ironplc-dialect.md)).
* **IronPLC has no warnings.** Every diagnostic is an error, so it cannot
  accept the conversion and report it, as RuSTy does.

## Considered Options

* **A** -- Keep rejecting it. The program calls a conversion function.
* **B** -- A flag that accepts it, which the `rusty` dialect enables.
* **C** -- A flag that accepts it, which no dialect enables.
* **D** -- Add warnings to IronPLC, and accept it with one in `rusty`.

## Decision Outcome

Chosen option: **C**, by the maintainer on 2026-12-25. The flag is
`--allow-implicit-integer-conversion`. The maintainer does not want IronPLC to
have warnings, so a program accepts the silent conversion only by asking for
it.

* **What converts.** Any integer type or `BYTE`, `WORD`, `DWORD` or `LWORD`, to
  any other. The value keeps its low bits. The flag is one rule, "an integer
  converts to an integer", rather than one for narrowing and one for the sign:
  a `DINT` stored in a `UINT` does both at once.
* **What does not.** `BOOL`, which RuSTy's manual rejects too, and the reals.
  RuSTy also converts a real to an integer implicitly, but the pages read do
  not say what a value out of range becomes, so it is left out.
* **Where.** Where a value is stored: an assignment, an input or argument, an
  output assignment, and a function's result. A `VAR_IN_OUT` is a variable and
  not a value, so it does not convert. The manual's examples are assignments;
  that an argument converts alike is assumed.
* **Not in an operation.** The flag does not change the type an operation
  computes at. `d + i` on a `DINT` and an `INT` is a `DINT` with it as without
  it, and `d < u` on a `DINT` and a `UDINT` stays an error.
* **Not a constant that does not fit.** `i := DINT#100000` on an `INT` stays
  P2026: the compiler knows the value is lost.

### Consequences

* Good, because code written for RuSTy that relies on the conversion compiles
  with one flag.
* Good, because no program changes meaning unless its options name the flag.
* Bad, because with the flag a value can change with nothing reported.
* Bad, because `--profile rusty` alone rejects programs RuSTy accepts with a
  warning.

### Confirmation

REQ-IC-analyzer-141 to REQ-IC-analyzer-143, REQ-IC-codegen-029 and
REQ-LOW-lowering-241, in
[implicit-conversions.md](../design/implicit-conversions.md) and
[lowered-program.md](../design/lowered-program.md), have tests. Another test holds that no dialect enables the flag.

## Pros and Cons of the Options

### A -- Keep rejecting it

* Good, because no value is lost silently.
* Bad, because a library written for RuSTy must be edited to compile.

### B -- Enabled by `rusty`

* Good, because `--profile rusty` accepts what RuSTy accepts.
* Bad, because every program compiled for RuSTy loses the check, and nothing
  says so, where RuSTy warns.

### C -- Enabled by no dialect

* Good and bad for the reasons under *Consequences*.

### D -- Warnings

* Good, because it is what RuSTy does.
* Bad, because the maintainer does not want IronPLC to have warnings.

## More Information

This extends ADR-0029 and ADR-0031, and supersedes neither: without the flag,
their rules are the whole of what converts.
