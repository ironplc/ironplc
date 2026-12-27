# Every Access Through a Reference Is Checked When It Runs

status: accepted
date: 2026-12-27

## Context and Problem Statement

Through 0.262.0 this program passed `check` under the `codesys` dialect, ran,
and left `s` an invalid string:

```iecst
PROGRAM main
VAR
   s : STRING(10) := 'abc';
   p : POINTER TO BYTE;
   b : BYTE;
END_VAR
p := ADR(s);
b := p^;
p^ := 16#41;
END_PROGRAM
```

The compiler now refuses the assignment (P2032): a reference is bound only
to a variable that is held as the reference's type is
([Implicit Conversions](../design/implicit-conversions.md#references)).

That rule is asked once, where a reference is stored. The VM had nothing of
its own behind it:

* `LOAD_INDIRECT` and `STORE_INDIRECT` carry no type. They check that a
  reference is not null, and that a slot index is in scope or that 8 bytes
  lie somewhere in the data region.
* `LOAD_ARRAY_DEREF` and `STORE_ARRAY_DEREF` check an index against the
  array the instruction names, not against the variable.
* Nothing compares an access with the variable its reference names.

So one store that does not ask the rule, or one flag that sets it aside, lets
an access reach another variable with nothing to stop it.
[ADR-0005](0005-safety-first-design-principle.md) asks for more of the VM:
where a design relies on the compiler always producing correct output,
prefer one that the VM can check for itself. The verifier rule that would
have caught this, R0303 of
[ADR-0006](0006-bytecode-verification-requirement.md), is not built, is
written for instructions that do not exist, and nothing verifies a program
when it is loaded ([#1582](https://github.com/ironplc/ironplc/issues/1582)).

## Decision Drivers

* **An access out of range traps and never corrupts** (ADR-0005).
* **The VM does not rely on the compiler alone.**
* **It holds for every reference**: in every dialect, under every flag, and
  for the references the compiler makes for itself.

## Considered Options

* **A — the compile-time rule alone.**
* **B — the rule, and a verifier rule checked when a program is loaded.**
* **C — the rule, and a check of every access when it runs.**
* **D — as C, with a flag that turns the check off.**

## Decision Outcome

Chosen option: **C**, decided by the maintainer.

1. **Every access through a pointer or reference is checked when it runs,
   against the variable the reference names.** An access that does not fit
   that variable traps.
2. **Against the variable itself.** The check compares what the access reads
   or writes with what the program file records about the variable: where it
   is stored, where it ends, and how it is held. It does not take the
   reference's declared type as a description of the variable, and it does
   not depend on any store having asked the rule.
3. **For every reference.** A `POINTER TO`, a `REF_TO` and a `REFERENCE TO`
   are checked, and so are the references the compiler makes for itself,
   such as a `VAR_IN_OUT` argument.
4. **Always.** No flag, dialect or option turns the check off, and it is not
   left out on the strength of the rule.
5. **The program file records each variable a reference can name**, in an
   object table. A reference names its entry, each instruction that follows
   a reference states how what it reads or writes is held, and the table is
   checked when the program is loaded.
6. **The trap has a code of its own.** A null reference keeps V4004. An
   access that does not fit its variable, and a reference that names no
   entry, are each reported as a fault in the program, with a `V4` code.

[Pointers and the Bytes of a Value](../design/pointer-memory-model.md#the-check)
holds the design.

### Consequences

* Good, because an access through a reference never reads or writes anything
  but the variable the reference names, whichever store or flag let the
  reference be made.
* Good, because every backend traps on the same accesses.
* Bad, because the container format needs a new version, for the table and
  for what an instruction states.
* Bad, because every access through a reference looks up its entry and
  compares, in every program. A program that only passes a `VAR_IN_OUT`
  argument pays it too. The cost has not been measured.
* Bad, because a bare machine address is not enough for another backend. It
  carries the variable's limits, and how it is held, beside the address, or
  uses the same table.
* Neutral, because the check says whether an access fits the variable a
  reference names, not whether that is the variable the program means.
  [ADR-0091](0091-a-pointer-to-a-calls-variable-is-checked-when-it-is-followed.md)
  covers a variable that lives only during a call.
* Neutral, because an access that uses no reference is not judged. Checking
  that an instruction names its own variable and type correctly stays with
  bytecode verification (ADR-0006).

### Confirmation

* VM tests give each instruction that follows a reference one that does not
  fit its variable, and one that no `ADR` or `REF` made, and expect the
  trap.
* A loading test gives the VM a table whose entry lies outside the storage
  it names, and expects the program to be refused.
* A container built by hand, in which `STORE_INDIRECT` follows a reference
  to a string as a `BYTE`, traps and leaves the string as it was.

## Pros and Cons of the Options

### A — the compile-time rule alone

* Good, because a program pays nothing when it runs.
* Bad, because it is what failed. A flag set the rule aside, and the stores
  of a call's result and of an output did not ask it.

### B — the rule, and a verifier rule checked when a program is loaded

* Good, because the check is made once, not on each access.
* Bad, because it needs the type behind every reference to be known before
  the program runs. A pointer that arithmetic can move
  ([ADR-0090](0090-a-pointer-names-a-variable-and-a-byte-in-it.md)) has
  none.
* Bad, because nothing verifies a program at load.

### D — as C, with a flag that turns the check off

* Good, because a program that needs the speed can have it.
* Bad, because a flag is how the corruption reached a user: the dialects
  that allowed a pointer to another type were the ones that corrupted
  memory.

## More Information

The maintainer decided the class of code for a reference that names no
entry on 2026-12-27: a `V4` code, as
[#2527](https://github.com/ironplc/ironplc/issues/2527) asked of V9005.

Two questions are left to the design: what the check costs, and whether a
backend that compiles to machine code may leave out a check it can prove
never fails, as a compiler removes a bounds check on an array.

This record applies item 2 of ADR-0005's checklist to references.
