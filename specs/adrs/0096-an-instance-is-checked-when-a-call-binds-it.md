# An Instance Is Checked When a Call Binds It

status: proposed
date: 2026-12-29

## Context and Problem Statement

[ADR-0089](0089-every-access-through-a-reference-is-checked-when-it-runs.md)
decided that every access through a reference is checked when it runs,
against the variable the reference names, and that this covers the
references the compiler makes for itself (point 3).

A function block's body, and a method's, reaches every field of its
instance through such a reference: its instance parameter
([ADR-0095](0095-an-instance-is-one-run-and-a-body-receives-a-reference-to-it.md)).
Read literally, ADR-0089 puts a lookup in the object table at every field
access of every body. Today a field in a body is one slot load.

The instance parameter differs from other references in two ways. A call
binds it and nothing assigns it
(REQ-LOW-lowering-036 in [Lowered Program](../design/lowered-program.md)),
so it names the same instance for the whole call. And the VM holds it in the
frame, where no value a program computes can replace it.

Where is the instance a body runs on checked?

## Decision Drivers

* **An access never reaches another variable** (ADR-0089), whichever store
  or flag let a reference be made.
* **The VM does not rely on the compiler alone**
  ([ADR-0005](0005-safety-first-design-principle.md)).
* **A field access in a body costs about what it costs today.**

## Considered Options

* **A — check each field access** against the object table.
* **B — check once, when the call binds the instance.**
* **C — check only a call through a pointer.** A call of an instance the
  compiler names is not checked.

## Decision Outcome

Recommended option: **B**. The maintainer has not confirmed it yet.

1. **`FB_CALL` and `METHOD_CALL` check the reference they are given before
   the body runs**: it is not null, it names a run in the object table, and
   an instance of the callee's block, or of a block that extends it, starts
   at its address. Anything else traps. The check is made for every call,
   whether the reference came from a pointer or from the compiler.
2. **The frame then holds the instance**, and no instruction changes it.
3. **A field access through the frame's instance is not checked against the
   table.** Its offset is an operand. When a container is loaded, the VM
   checks that each such offset lies inside the run of the body's block. At
   run time the access is checked against the data region.
4. **A reference to a field, once made, is an ordinary reference.** An
   access through it is checked as ADR-0089 says.

[Function Block Fields in Place](../design/function-block-fields-in-place.md#the-binding-check)
holds the design.

### Consequences

* Good, because a body can run only on an instance of its block, so no
  field access of a body reaches another variable, without a lookup at each
  one.
* Good, because a pointer that arithmetic or a wrong store has moved traps
  at the call, before any field is read or written.
* Good, because the check finds the instance's own block, which the second
  phase of [ADR-0041](0041-staged-method-and-interface-dispatch.md) needs.
* Bad, because every call of a block or a method pays a lookup: a step for
  each level of nesting. It replaces two copies of every field.
* Bad, because the object table needs a record of an instance, and the
  backend must build the table's entries for every run that holds one
  before a call through a pointer can be compiled.
* Neutral, because ADR-0089 stands. This records how its point 3 applies to
  one reference that a program cannot assign.

### Confirmation

* VM tests give `FB_CALL` and `METHOD_CALL` a null reference, one that
  names no run, one into the middle of an instance, one to an instance of
  another block and one to an instance of an extending block, and expect a
  trap for each but the last.
* A loading test gives the VM a body whose field offset lies outside its
  block's run, and expects the container to be refused.

## Pros and Cons of the Options

### A — check each field access

* Good, because it is ADR-0089 as written.
* Bad, because every field access of every body pays a table lookup, for a
  reference that cannot have changed since the call.

### B — check once, when the call binds the instance (recommended)

* Good, because the cost is one check for each call.
* Bad, because it rests on the frame's instance not changing and on the
  load-time check of offsets, which are two things to keep true.

### C — check only a call through a pointer

* Good, because a call of a named instance pays nothing.
* Bad, because the VM cannot tell a reference the compiler made from one a
  program computed, so it would need two forms of each call and would rely
  on the compiler to choose the right one, which is what ADR-0005 asks a
  design to avoid.

## More Information

What the check costs is not measured. The pull request that switches the
backend adds a benchmark of a call of a user-defined block. If the cost of
checking a call of a named instance matters, option C is the one to
reconsider.
