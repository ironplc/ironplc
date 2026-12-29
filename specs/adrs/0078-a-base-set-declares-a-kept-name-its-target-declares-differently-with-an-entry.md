# A Base Set Declares a Kept Name Its Target Declares Differently with an Entry

status: proposed
date: 2026-12-25

## Context and Problem Statement

A base set keeps or leaves out the names of IronPLC's standard function
tables, and keeps each under the declaration IEC 61131-3 gives it
([ADR-0074](0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md)).
ADR-0074 records the cost: if a target declares a name it has with no library
reference differently from IEC 61131-3, a keep list cannot express it, and
that name needs a declaration of its own.

The spec of TwinCAT's operators
([twincat-operators.md](../design/library-interfaces/twincat-operators.md),
fact 3) found two such names:

- `TRUNC` converts `REAL` to `DINT`, where IEC 61131-3 converts any real to
  any integer.
- `EXPT` returns `LREAL`, and takes integer and bit string bases, where IEC
  61131-3 returns the type of its real base.

Until now the `twincat` base set keeps both under IEC 61131-3's declarations.
How does a base set give a name the declaration its target gives it?

## Decision Drivers

- A TwinCAT program that relies on `TRUNC` returning `DINT`, or on `EXPT`
  returning `LREAL`, checks and runs as it does in TwinCAT.
- One way to declare a standard operation under a vendor's declaration, not
  two: library definitions already do this, and are checked against the
  operation they run (REQ-BSD-analyzer-008).
- Selecting a profile activates no library (ADR-0075).
- The keep list stays the complete list of the names a base set has.

## Considered Options

- **A** — A base set's file has function entries, in a library definition's
  format, that replace the tables' declarations of names it keeps.
- **B** — The base set leaves the names out of its keep list and declares
  them in its ST sources.
- **C** — A library definition of the target's operators that the base set
  always activates.
- **D** — Keep IEC 61131-3's declarations.

## Decision Outcome

Proposed option: **A — function entries in the base set's file**.

- **An entry replaces a kept name's declaration.** `base-set.toml` may hold
  `[[function]]` entries in the format of a library definition's function
  entries: `name`, `operation`, `inputs` and `returns`. Each names a function
  the base set keeps, and its declaration replaces the tables' declaration of
  that name in the compilation.
- **Checked as a definition's entry is.** An entry is checked against the
  operation it runs before it is declared, as a library definition's entry is
  (REQ-BSD-analyzer-008), so it can never disagree with what the compiler
  emits for it. An entry that does not fit, or names a function the base set
  does not keep, fails the compilation with an internal error: base sets are
  IronPLC's own files.
- **The keep list is unchanged.** A name with an entry is still written in
  `keep`, so the keep list stays the complete list of what the base set has.
- **`twincat` declares `TRUNC` and `EXPT` with entries:**
  `TRUNC(IN : REAL) : DINT` and `EXPT(IN1 : LREAL, IN2 : LREAL) : LREAL`,
  running the operations of the same names. An argument of `EXPT` converts to
  `LREAL` as it does for any `LREAL` input: every integer type and `REAL`
  convert implicitly. A bit string argument, which TwinCAT takes, is an error,
  until a declaration can take an input of several categories and convert it
  at the declared type.

### Consequences

- Good, because a TwinCAT program's `TRUNC` and `EXPT` calls get TwinCAT's
  result types.
- Good, because base sets and library definitions declare a vendor's
  declaration of a standard operation the same way, through one parser and one
  check.
- Good, because the base set still activates no library and still never
  reads a library definition.
- Bad, because a base set can now change a kept name's declaration, so a
  name's page under `docs/reference/standard-library/` no longer shows its
  declaration under every profile. The base set's reference page lists its
  entries.
- Bad, because `EXPT` under the `twincat` profile rejects the bit string
  arguments that TwinCAT takes.

### Confirmation

Tests show that, with `twincat` selected, `TRUNC` of a `REAL` is a `DINT` and
`EXPT` of two `INT`s is an `LREAL`, both when checking and when running; that
`EXPT` of a `WORD` is an error; that every bundled base set's entries fit
their operations; and that an entry for a name the base set does not keep
fails.

## Pros and Cons of the Options

### A — Function entries in the base set's file

- Good, because it reuses the library definition format and its check.
- Good, because the keep list stays complete.
- Bad, because base sets and library definitions now share part of a format,
  so a change to the entry format changes both.

### B — Declare them in the base set's ST sources

- Good, because ST sources already exist and need no new key.
- Bad, because REQ-BSD-analyzer-020 forbids a base set's ST sources to declare
  a name of the tables, so that a base set adds vendor names and never
  redeclares a standard one; this option would drop that rule.
- Bad, because an ST function cannot declare a generic input, so `EXPT` could
  take only one input type, with no gain over A.
- Bad, because the body would be ST calling an intrinsic, a second way to run
  a standard operation beside the operation itself.

### C — An always-activated definition of the target's operators

- Good, because it reuses library definitions as they are.
- Bad, because a library that a profile activates is the implicit library
  that ADR-0075 and the `twincat` base set removed (REQ-CL-sources-008).
- Bad, because the base set would keep `TRUNC` and `EXPT` out of its list and
  depend on the definition, so selecting the profile would read a library
  definition.

### D — Keep IEC 61131-3's declarations

- Good, because it needs no change.
- Bad, because a TwinCAT program whose `TRUNC` result is used as a `DINT`, or
  whose `EXPT` of integers is used as an `LREAL`, checks or runs differently
  from TwinCAT.

## More Information

- The maintainer chose option A, and `LREAL` inputs for `EXPT` over taking
  every type TwinCAT lists, on 2026-12-25.
- This record narrows ADR-0074's statement that a base set "never renames an
  input or changes a declaration of the tables": a base set changes a kept
  name's declaration through an entry, and only so.
- [Base Sets and Library Definitions](../design/base-sets-and-library-definitions.md)
  specifies the entries.
