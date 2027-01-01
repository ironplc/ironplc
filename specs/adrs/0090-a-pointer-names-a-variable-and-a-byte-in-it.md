# A Pointer Names a Variable and a Byte in It

status: proposed
date: 2026-12-27
amended: 2026-12-30 (postscript: the width of the address in point 1 is decided by ADR-0097)

## Context and Problem Statement

CODESYS and TwinCAT treat a pointer as a byte address. A program points a
`POINTER TO BYTE` at a `STRING`, adds 1 to reach the next character, and
compares the pointer with a `DWORD`. Both vendors document that adding to a
pointer counts bytes, and that the types of two pointers are not checked
when one is assigned to the other.

In IronPLC a pointer is a variable's slot number or an offset into storage
([ADR and POINTER TO](../design/adr-and-pointer-to.md)). Adding to it gives
another variable, and reading through it reads the variable as if it had the
pointer's type. `--allow-ref-type-punning` and `--allow-ref-arithmetic`
allow both, the `codesys` and `rusty` dialects enable them, and the result
was corrupted memory
([ADR-0089](0089-every-access-through-a-reference-is-checked-when-it-runs.md)).

Two bodies of code show what programs need:

* **OSCAT Basic 3.31**, checked with the `twincat` dialect, reports 132
  errors: pointer arithmetic (48), a pointer to one type given a pointer to
  another or kept in a `DWORD` (44), `ADR` of a function's input (32), a
  pointer compared with a `DWORD` or another pointer (7), and a pointer to an
  array with other bounds (1).
* **TcUnit 1.3.1** walks strings and arrays of bytes with pointer
  arithmetic, indexes a pointer, compares one with 0, gives the address of
  any elementary value where a `POINTER TO BYTE` is expected, copies bytes
  with `MEMCPY`, and calls each test suite through a pointer to the function
  block the suites extend. It does not turn a number into a pointer.

[Pointers and the Bytes of a Value](../design/pointer-memory-model.md#what-programs-need)
has both in full.

## Decision Drivers

* **Run a user's existing code unchanged.** TcUnit and OSCAT are the targets.
* **An access never reaches another variable** (ADR-0089).
* **Match a real target** ([ADR-0036](0036-no-ironplc-dialect.md)): a value
  has the bytes TwinCAT gives it.
* **Every backend gives the same result.**

## Considered Options

* **A — refuse.** A pointer refers to a variable of its own type. The two
  flags are removed.
* **B — same size.** A pointer may also view an elementary variable as
  another elementary type of the same size, such as a `REAL` as a `DWORD`.
* **C — byte offset.** A pointer names a variable and a byte in it, so
  arithmetic, walking a string and copying bytes work.

## Decision Outcome

Chosen option: **C**, decided by the maintainer, with the choices that
follow from it.

1. **A reference names a variable, and a 32-bit address in it.** Arithmetic
   changes the address and never the variable. An access is checked by its
   bytes against the variable (ADR-0089), so a pointer that has walked out
   of its variable traps when it is followed.
2. **Each value has bytes**, and they are what a program sees through a
   pointer, a union or `MEMCPY`. How a backend holds a value is its own
   business. A pointer or reference, a function block instance and an
   interface value have no bytes a program can read or change.
3. **There is one kind of reference.** `POINTER TO`, `REF_TO` and
   `REFERENCE TO` all have this form, and the flags decide what a program
   may do with one. This stands until a benefit in splitting them is found.
   It answers, for now, the question
   [ADR-0069](0069-a-references-kind-is-part-of-its-type.md) left open:
   whether CODESYS pointers need a kind of their own.
4. **The bytecode VM translates on access.** Arrays and structures stay in
   8-byte slots ([ADR-0026](0026-structure-memory-layout.md)). An access
   through a pointer, and a copy, map each byte to the slot that holds it.
5. **A number is not turned into a pointer.** A pointer assigned to a
   `DWORD`, or compared with one, gives its address. A `DWORD` assigned to a
   pointer is refused, because the number does not say which variable it
   came from.
6. **A pointer to a function block may be bound to an instance of a block
   that extends it**, as a `VAR_IN_OUT` is. Following it needs such an
   instance.
7. **The `twincat` dialect enables `--allow-ref-type-punning` and
   `--allow-ref-arithmetic`**, as `codesys` and `rusty` do.

[Pointers and the Bytes of a Value](../design/pointer-memory-model.md) holds
the design: the bytes of each value, what each operation means, and what
the object table records.

### Consequences

* Good, because OSCAT's arithmetic, comparisons and array bounds compile,
  and so does every mismatched pointer that does not turn a `DWORD` back
  into a pointer.
* Good, because TcUnit's use of pointers compiles under the `twincat`
  dialect it is written for.
* Good, because the bytes of strings, arrays and structures are also what
  [ADR-0073](0073-a-union-is-a-type-of-the-lowered-program.md) needs for
  the union members it left for later.
* Bad, because a program the compiler accepts can now trap by its own
  arithmetic.
* Bad, because the verifier rule R0303 cannot hold for any reference,
  standard ones included: the type behind a pointer is known only when the
  program runs. The run-time check stands alone.
* Bad, because every other backend needs pointer addition, difference and
  comparison, a load and a store of a type through a pointer, and a copy of
  bytes, each with one meaning, and must give each value these bytes
  whatever its own layout is.
* Bad, because an access through a pointer costs a translation, and an
  array of `BYTE` still takes 8 bytes for each element.
* Bad, because a program that turns a number back into a pointer does not
  compile. TcUnit has none. Whether OSCAT has one is not known.

### Confirmation

* The design's requirements each have a conformance test: one for each
  operation on a pointer, and one for each trap.
* End-to-end programs walk a string and an array of bytes, read a `REAL` as
  a `DWORD`, copy a structure into an array of bytes and back, and walk a
  pointer out of its variable and trap.
* A program that binds a pointer under the `twincat` dialect, as TcUnit
  does, compiles without a flag on the command line.

## Pros and Cons of the Options

### A — refuse

* Good, because it is the smallest change: the flags, the messages and the
  documentation.
* Good, because R0303 can hold for every program.
* Bad, because none of OSCAT's patterns compile, and `MEMCPY` cannot be
  supported: no value has bytes.
* Bad, because it stops programs that work today, such as a `REAL` read as
  a `DWORD`.

### B — same size

* Good, because the common idiom of one elementary value read as another
  type works, and R0303 can hold by comparing sizes.
* Bad, because a pointer to a string's bytes, pointer arithmetic and
  `MEMCPY` of more than one elementary value stay unsupported. TcUnit needs
  all three.

### Two kinds of reference

Only `POINTER TO` would have a byte offset. `REF_TO` and `REFERENCE TO`
would stay typed references to a whole variable, an element or a field.

* Good, because R0303 could hold for the standard references.
* Bad, because it amends ADR-0069, and needs rules between the two kinds: a
  pointer becomes a reference only with a run-time check.
* Bad, because the `rusty` dialect allows arithmetic on `REF_TO`, so there
  `REF_TO` would be the pointer kind.

### Storing arrays and structures packed

Arrays and structures would be stored as their bytes, which is ADR-0026's
packed layout and option D of ADR-0073.

* Good, because a byte access is direct, and an array of `BYTE` takes an
  eighth of the memory.
* Bad, because every load and store of an element or a field changes, not
  only those through a pointer.
* Neutral, because a program gives the same results either way.

## More Information

Options A and B would not have saved the object table or the new container
version. The check of ADR-0089 needs both under any option. They would have
saved the pointer operations and the bytes of each value.

`--allow-ref-type-punning` and `--allow-ref-arithmetic` stay, and decide
what a program may do with a reference. A program compiled without them
cannot move a reference or view another type through it.

Which body a call through a pointer to a function block runs is the second
phase of
[ADR-0041](0041-staged-method-and-interface-dispatch.md), which is not
decided. TcUnit needs the body of the instance's own block.

### Postscript (2026-12-30): the width of the address

Point 1 gives the address 32 bits, which left 16 for the variable.
[ADR-0097](0097-each-field-of-an-instance-is-a-variable-of-its-own.md)
gives the variable 24 bits and the address 24, because each field of each
function block instance is a variable. Everything else in this decision
stands: a pointer assigned to a `DWORD` still gives its address, which now
fits in 24 bits.
