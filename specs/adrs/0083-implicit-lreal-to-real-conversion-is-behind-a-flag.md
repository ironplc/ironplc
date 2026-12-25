# Implicit LREAL to REAL Conversion Is Behind a Flag

status: accepted
date: 2026-12-25

## Context and Problem Statement

[ADR-0031](0031-expanded-implicit-type-widening.md) converts a value implicitly
only where the target holds every value of its type, so an `LREAL` stored in a
`REAL` is an error in every dialect, and the program must call `LREAL_TO_REAL`.

The `twincat` base set declares `EXPT` as Beckhoff does, returning an `LREAL`
whatever its arguments are
([ADR-0078](0078-a-base-set-declares-a-kept-name-its-target-declares-differently-with-an-entry.md)).
Code written for TwinCAT raises a `REAL` to a power and stores the result in a
`REAL`, or passes it to `REAL_TO_INT`. TwinCAT accepts that code, and IronPLC
rejects it.

What the vendors document:

* **TwinCAT** accepts it with a warning. The page on
  [EXPT](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529122699.html)
  says: "If the result is stored in the REAL variable, a warning is generated
  for the conversion from LREAL to REAL."
* **CODESYS** says of its
  [conversion operators](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_conversion_operators.html)
  that conversions from a larger to a smaller type "are also implicitly
  possible". Its examples are integers.
* **RuSTy**'s
  [manual](https://plc-lang.github.io/rusty/print.html) says that a conversion
  to a narrower type compiles with a warning, because the value can change. Its
  examples are integers.

How does IronPLC treat an `LREAL` stored in a `REAL`?

## Decision Drivers

* **A lossy conversion is easy to write by accident**, which is why ADR-0031
  left it out.
* **IronPLC accepts what a real target accepts, and nothing else**
  ([ADR-0036](0036-no-ironplc-dialect.md)).
* **IronPLC has no warnings**
  ([ADR-0079](0079-implicit-integer-conversion-that-may-change-the-value-is-behind-a-flag.md)),
  so it cannot accept the conversion and report it, as TwinCAT does.

## Considered Options

* **A** -- Keep rejecting it. The program calls `LREAL_TO_REAL`.
* **B** -- A flag that accepts it, which no dialect enables.
* **C** -- A flag that accepts it, which the vendor dialects enable.
* **D** -- Declare `EXPT` to return the type of its arguments under `twincat`.

## Decision Outcome

Chosen option: **B**, by the maintainer on 2026-12-25. The flag is
`--allow-implicit-real-narrowing`. It follows ADR-0079, which decided the same
for integers.

* **What converts.** An `LREAL` to a `REAL`. The value becomes the nearest
  `REAL`, as `LREAL_TO_REAL` gives: 0.1 loses digits, 16777217 becomes
  16777216, 1.0E-300 becomes 0 and 1.0E300 becomes infinity.
* **What does not.** An integer that a `REAL` does not hold every value of,
  such as a `DINT`. TwinCAT accepts it with a warning too
  ([C0197](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/21161887115.html)),
  but it is another conversion than the flag names. Neither does a real to an
  integer.
* **Where.** Where a value is stored: an assignment, an input or argument, an
  output assignment, a function's result, and an initial value that names a
  constant. A `VAR_IN_OUT` is a variable and not a value, so it does not
  convert.
* **Not in an operation.** The flag does not change the type an operation
  computes at. `l - r` on an `LREAL` and a `REAL` is computed as an `LREAL`,
  and only its result is rounded.
* **Not a constant that does not fit.** `r := LREAL#1.0E300` is P2040, as
  `r := 1.0E300` is: the compiler knows the value is lost. A constant that
  only loses digits, as `LREAL#0.1` does, is accepted.
* **An initial value that does not fit is an error without the flag too.**
  A literal that initializes a variable is held to the range of the variable's
  type and not to the type its prefix names, so `i : INT := DINT#5` is
  accepted in every dialect and `i : INT := DINT#100000` is P2026. A `REAL`
  follows the same rule: `r : REAL := LREAL#0.1` is accepted, and
  `r : REAL := LREAL#1.0E300`, which stored infinity, is P2040.
* **A flag of its own.** `--allow-implicit-integer-conversion` does not
  include it. Each flag names one rule, and a rounded value is another risk
  than an integer that keeps its low bits.

### Consequences

* Good, because code written for TwinCAT that stores the result of `EXPT` in a
  `REAL` compiles with one flag.
* Good, because no program changes meaning unless its options name the flag.
* Bad, because with the flag a value can change with nothing reported, and can
  become infinity.
* Bad, because `--profile twincat` alone rejects programs TwinCAT accepts with
  a warning.
* Bad, because a program whose initial value is an `LREAL#` literal beyond
  `REAL` no longer compiles. It started with infinity in the variable.

### Confirmation

REQ-IC-analyzer-145 to REQ-IC-analyzer-149 and REQ-IC-codegen-030, in
[implicit-conversions.md](../design/implicit-conversions.md), have tests.
Another test holds that no dialect enables the flag.

## Pros and Cons of the Options

### A -- Keep rejecting it

* Good, because no value changes silently.
* Bad, because a library written for TwinCAT must be edited to compile.

### B -- Enabled by no dialect

* Good and bad for the reasons under *Consequences*.

### C -- Enabled by the vendor dialects

* Good, because `--profile twincat` accepts what TwinCAT accepts.
* Good, because a value in range only loses digits, where a narrowed integer
  can become an unrelated number.
* Bad, because every program compiled for a vendor loses the check, and
  nothing says so, where the vendor's compiler warns.

### D -- Another type for `EXPT`

* Good, because the programs above compile without a flag.
* Bad, because it is not what TwinCAT declares, and `l := EXPT(x, y)` on an
  `LREAL` would be computed as a `REAL`.

## More Information

This extends ADR-0031 and supersedes nothing: without the flag, its rules are
the whole of what converts.
