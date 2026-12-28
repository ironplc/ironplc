# A Base Set Declares an Overloaded Name as a List of Its Own Functions

status: proposed
date: 2026-12-28

## Context and Problem Statement

TwinCAT has a conversion `TO_STRING` that names only its target type. The
operand's type selects the conversion: for an operand of a type `T`,
`TO_STRING(x)` gives what `T_TO_STRING(x)` gives
([twincat-to-string.md](../design/library-interfaces/twincat-to-string.md)).
TcUnit 1.3.1 calls it once, and under the `twincat` profile that call is
P4017.

None of the ways a base set declares a function can declare `TO_STRING`:

- **The keep list** names only functions of IronPLC's tables
  (REQ-BSD-analyzer-006), and `TO_STRING` is not one.
- **A function entry**
  ([ADR-0078](0078-a-base-set-declares-a-kept-name-its-target-declares-differently-with-an-entry.md))
  replaces the declaration of a kept name, and gives it one declaration with
  fixed input types.
- **An ST source** declares a function with fixed input types. An ST function
  cannot declare a generic input.
- **IronPLC's tables** cannot take it either: a vendor name never enters them
  ([ADR-0042](0042-library-functions-over-compiler-intrinsics.md), rule 1).

The base set already has every conversion `TO_STRING` selects from:
`INT_TO_STRING`, `TIME_TO_STRING` and the others are kept names, and
`BOOL_TO_STRING` is declared by an ST source. What is missing is a way to say
that one name stands for that set, and that the argument's type chooses.

How does a base set declare a name whose implementation its argument's type
selects?

## Decision Drivers

- A TwinCAT program's `TO_STRING` checks and runs as it does in TwinCAT.
- No vendor name enters IronPLC's tables (ADR-0042).
- The base set's file stays the complete, written-out list of what the base
  set has, which a reviewer checks against the target's documentation.
- The operations, the lowered program, the bytecode and the VM do not change,
  so no backend has work to do.
- IronPLC accepts only what a real target accepts
  ([ADR-0036](0036-no-ironplc-dialect.md)). No documented target lets a
  program declare its own overloaded functions.

## Considered Options

- **A** — An overload entry in the base set's file lists functions the base
  set has, and the compiler selects one by the argument's type. A compiler
  option, `--allow-base-set-overloads`, makes the entries available, and the
  `twincat` dialect turns it on.
- **B** — The same entry, with no option: selecting the base set is enough.
- **C** — A generic `TO_STRING` in IronPLC's tables, behind an `--allow-*`
  option, with an operation of its own, as `SIZEOF` is.
- **D** — Keep reporting P4017. A program rewrites each call to the typed
  conversion.

## Decision Outcome

Chosen option: **B — an overload entry, with no option**.

- **An entry lists implementations.** `base-set.toml` may hold
  `[[overload]]` tables. Each gives a `name` and a list of `implementations`,
  each written out:

  ```toml
  [[overload]]
  name = "TO_STRING"
  implementations = ["BOOL_TO_STRING", "INT_TO_STRING", "TIME_TO_STRING"]
  ```

- **An implementation is a function the base set has:** a name it keeps, with
  or without a function entry, or a function its ST sources declare. An
  overload never names a library's function.
- **Checked when the base set is read.** An overload's name is not a function
  the base set has. Every implementation exists, all take the same number of
  inputs, and no two take the same input types. Two spellings of one type,
  such as `DT_TO_STRING` and `DATE_AND_TIME_TO_STRING`, take the same input,
  so an overload lists one of them. A base set that fails a check fails the
  compilation with an internal error: base sets are IronPLC's own files.
- **Selecting the base set is enough.** A compilation that selects a base set
  has its overloads, under every dialect and every option, as it has its kept
  names, its ST sources and its `system_globals`. A compilation whose base set
  has no overload of a name has no such name (P4017). So the `twincat` profile
  has `TO_STRING`, and the IEC profiles do not.
- **The argument's type selects.** Once the arguments' types are known, a call
  of an overload is a call of the implementation whose input types are
  exactly the arguments' types:
  - a subrange argument selects by its base type, and an argument whose type
    is declared as another elementary type selects by that type;
  - an argument never converts to find a match, so a `UINT` does not select a
    `UDINT` implementation;
  - an untyped integer literal is a `DINT`, or a `LINT` where its value does
    not fit a `DINT`, and an untyped real literal is an `LREAL`. The spec
    records that TwinCAT's choice is not established; for an integer, every
    choice gives the same text;
  - a call with no match is a new problem code, which names the overload and
    the argument's type.
- **After selection it is an ordinary call.** The analyzer replaces the
  overload's name with the implementation's, so lowering, codegen and every
  backend see a call of the implementation. `plc2plc` writes the call as the
  program wrote it.
- **A program cannot declare an overload.** Only a base set has overload
  entries. A program's own function with an overload's name is a duplicate
  (P4016), as a program's `TIME` is under a base set that declares `TIME`.
- **`twincat` declares `TO_STRING`** with 20 implementations: `BOOL_TO_STRING`,
  and `<T>_TO_STRING` for `SINT`, `INT`, `DINT`, `LINT`, `USINT`, `UINT`,
  `UDINT`, `ULINT`, `REAL`, `LREAL`, `BYTE`, `WORD`, `DWORD`, `LWORD`,
  `TIME`, `LTIME`, `DATE`, `TOD` and `DT`.

### Consequences

- Good, because a TwinCAT program's `TO_STRING` checks and runs, and gives
  the text of the typed conversion it selects.
- Good, because no vendor name enters IronPLC's tables, and every
  implementation is a function the base set already declares and tests.
- Good, because the base set's file still lists, written out, every name and
  every implementation a reviewer checks.
- Good, because a later `TO_<type>` is one more entry, with no compiler
  change.
- Good, because a base set's keys still depend on no compiler option, and no
  vendor name is behind an `--allow-*` option (ADR-0042, rule 1).
- Bad, because no option turns the overloads off: `--base-set twincat` under
  another dialect still has `TO_STRING`, as it has the rest of the base set.
- Bad, because `TO_STRING` of an enumeration has no match, where TwinCAT
  gives the component's name or number.

### Not decided here

- **Named inputs.** The spec does not establish whether TwinCAT accepts
  `TO_STRING(IN := x)`. Until it does, a call of an overload takes its input
  by position only.
- **The other `TO_<type>` conversions**, such as the `TO_UDINT` that
  TcUnit-Verifier calls. Each is another entry, from a spec of its own.
- **Enumerations.** `TO_STRING` of an enumeration depends on the
  enumeration's own names and on an attribute, so a fixed list of
  implementations cannot give it.
- **Overloads in a library definition or a compatibility library.** Only base
  sets have them.

### Confirmation

Tests show:

- every bundled base set's overloads pass the checks, and a base set whose
  overload names a missing function, mixes input counts, lists two
  implementations of one input type, or has the name of a function the base
  set has, fails;
- with `twincat` selected, `TO_STRING` of a `UINT`, of a
  `UINT` subrange, of a `BOOL` and of a `TIME` gives the text of the typed
  conversion of that type, when checking and when running;
- with an IEC base set selected, `TO_STRING` is P4017;
- `TO_STRING` of a type with no implementation is the new problem code;
- with `twincat` selected, a program's own `FUNCTION TO_STRING` is P4016.

## Pros and Cons of the Options

### A — An overload entry, made available by an option

- Good, because the base set declares the name and its implementations, and
  the compiler only selects among them.
- Good, because the option says, as the other `--allow-*` options do, which
  capability a compilation has.
- Bad, because an `--allow-*` option is a compiler option, which governs the
  program's own source. Overloads are a capability of the base set alone, and
  an option for them would reach past the base set into user code.
- Bad, because a base set's names would depend on an option, which narrows
  ADR-0042 rule 1 (a vendor name is "never behind an `--allow-*` flag") and
  the design's statement that none of a base set's keys depends on a compiler
  option.
- Bad, because `--profile twincat --dialect iec61131-3-ed2` would select the
  `twincat` base set without `TO_STRING`.

### B — An overload entry, with no option

- Good, because a base set's keys still depend on no option: the base set
  alone says what the compilation has, as its `system_globals` do.
- Bad, because no option names the capability, so a dialect cannot turn it
  off.

### C — A generic `TO_STRING` in IronPLC's tables

- Good, because it follows the precedent of `SIZEOF` and the array bounds.
- Bad, because a vendor name enters IronPLC's tables, which ADR-0042 rule 1
  forbids.
- Bad, because it repeats in the compiler a choice among conversions the base
  set already declares, and adds an operation for it.

### D — Keep reporting P4017

- Good, because it needs no change.
- Bad, because every TwinCAT program that calls `TO_STRING` fails to check,
  and the fix is an edit to the program.

## More Information

- The maintainer chose an overload entry, exact matching with the literal rule
  above, and `TO_STRING` alone as the first overload, on 2026-12-28. The
  maintainer first chose option A, and then option B the same day: selecting
  the base set already decides which names a compilation has, and a compiler
  option would reach past the base set into user code.
- The [Base Sets and Library Definitions](../design/base-sets-and-library-definitions.md)
  design specifies the entries.
- [twincat-to-string.md](../design/library-interfaces/twincat-to-string.md)
  is the clean-room spec of `TO_STRING`.
