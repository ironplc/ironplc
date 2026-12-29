# An Instance Is One Run and a Body Receives a Reference to It

status: proposed
date: 2026-12-29

## Context and Problem Statement

[ADR-0062](0062-a-body-works-on-its-instances-fields-in-place.md) decided
that a body works on its instance's fields in place, and left the bytecode
VM to a change of its own
([issue 2120](https://github.com/ironplc/ironplc/issues/2120)).

In the VM today an instance is the 8-byte slots of its fields in the data
region. A structure, an array, a string or an instance that a field holds
lies after them, and the field's slot holds its offset. An instance variable
has a slot of the variable table that holds the instance's data offset, and
`ADR(inst)` is the index of that slot. A call copies the fields into slots
that belong to the block and back.

Three features wait on the VM: a method called through a pointer, a call of
an instance through a pointer, and `THIS` used as a value. The last sets a
constraint: a body must be able to produce, for the instance it runs on, a
value that equals `ADR(inst)`, whether the instance is a variable, a field
of another block or an element of an array. A body is given a data offset
today and cannot produce a slot index from it.

How is an instance stored, and what does a body receive?

## Decision Drivers

* **The meaning ADR-0062 chose**: one storage for each instance, writes
  visible at once, references that stay valid, writes kept after a trap.
* **`THIS` equals `ADR(inst)`** for every way an instance is reached.
* **One body for every instance of a block**, and for every block that
  extends it.
* **What other targets do**: a WebAssembly backend gives a body the address
  of its instance, with a field at an offset from it.
* **8-byte slots stay**
  ([ADR-0026](0026-structure-memory-layout.md),
  [ADR-0090](0090-a-pointer-names-a-variable-and-a-byte-in-it.md) point 4),
  which the maintainer confirmed for this change on 2026-12-29.

## Considered Options

* **A — one run, and a reference to it.** An instance's fields, and
  whatever they hold, are inline in one run. A body receives a reference to
  the run.
* **B — one run, and a data offset.** As A, but a body receives the bare
  offset, and makes a reference from it when it needs one.
* **C — keep the fields that hold offsets.** A body receives the instance's
  offset and reads its fields there, but a structure, array, string or
  instance a field holds stays outside the fields, behind an offset.

## Decision Outcome

Recommended option: **A**. The maintainer has not confirmed it yet; the
status becomes `accepted` with the pull request that switches the backend.

1. **An instance is one run of the data region.** Each field holds its
   value in the run, at an offset its block's type fixes: a slot for an
   elementary value or a reference, and the run of a structure, an array, a
   string or an instance inline. No field holds an offset.
2. **A block that extends another begins with that block's run**, so one
   compiled method runs on an instance of either.
3. **Each frame of the VM holds its instance**: the reference its call was
   given. A field of the body's instance is at an offset from it. Nothing is
   copied before or after a body.
4. **`ADR(inst)` is the reference to the instance's run**, not the index of
   a slot. `THIS` is the frame's instance. A caller passes a variable's
   reference as a constant, and the reference of an instance a field or an
   element holds as its holder's reference with an offset added, so the two
   are equal however the instance is reached.
5. **An instance variable has no slot of the variable table.**

[Function Block Fields in Place](../design/function-block-fields-in-place.md)
holds the design.

### Consequences

* Good, because the VM meets ADR-0062, and the three features that waited
  can be built.
* Good, because a nested place is at a constant offset, a copy of an
  instance is a copy of its run, and an inherited method is compiled once.
  About 3,000 lines of the bytecode backend exist for the copy and go.
* Good, because a reference to an instance that lives only during a call
  carries that call's count into the instance's body
  ([ADR-0091](0091-a-pointer-to-a-calls-variable-is-checked-when-it-is-followed.md)).
* Bad, because the container format needs a new version and new
  instructions, and every body of every block switches in one pull request.
* Bad, because a field in a body is read from the data region, not from a
  slot of the variable table, which the verifier's planned rules for typed
  slots do not cover.
* Neutral, because an instance and the instance its first field holds have
  the same address.

### Confirmation

* End-to-end programs: a write made before a trap in a body is there after
  it; a reference to a field taken in a body reads that instance after
  another instance has run; `THIS` equals `ADR(inst)` for an instance that
  is a variable, a field and an element.
* The tests of `end_to_end_method_call_receivers.rs`,
  `end_to_end_this_value.rs` and `end_to_end_deref_fb_call.rs` that expect
  P9999 become tests of results.

## Pros and Cons of the Options

### A — one run, and a reference to it (recommended)

* Good, because `THIS` is the value the body was given, with no lookup.
* Good, because the reference carries its variable and its call, when
  references have them, into everything the body derives from it.
* Bad, because a call passes 64 bits where an offset would do for a body
  that never takes a reference.

### B — one run, and a data offset

* Good, because a field access needs only the offset.
* Bad, because `THIS` and a reference to a field need the object table
  searched for the run the offset lies in, and the call of an instance that
  lives only during a call is lost on the way.

### C — keep the fields that hold offsets

* Good, because the layout and the starting values change least.
* Bad, because the offsets must still be stored again after a copy, a copy
  of an instance is still made field by field, and a nested place still
  costs a load for each level.
* Bad, because it is not what another backend does, so the two would still
  differ on what `ADR` of a nested instance is.

## More Information

[ADR-0068](0068-a-bodys-structures-and-arrays-have-static-storage.md) put
what a field holds after the instance's fields. Where the runs are does not
change; that they are inline does, and that ADR gets a postscript when the
work lands.
