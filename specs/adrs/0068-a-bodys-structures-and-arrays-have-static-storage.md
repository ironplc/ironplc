# A Body's Structures and Arrays Have Static Storage

status: accepted
date: 2026-12-03
amended: 2026-12-15 (postscript extends the storage of a block's fields to its string fields); 2026-12-17 (postscript extends the storage of a body's own variables to its function block instances); 2026-12-27 (cross-reference to a requirement that was renumbered)

## Context and Problem Statement

A structure or an array does not fit in a slot of the variable table. A
global's or a program's lives in a run of the data region that the layout
reserves once, and its slot holds that run's data offset. A function's
structure result has a run of its own too, which its prologue sets up on
every call.

The structures and arrays that a function, method or function block declares
for itself, its `VAR_INPUT`, `VAR` and `VAR_TEMP`, had no storage: only a
slot, which held the data offset of whatever was last stored in it. So a copy
into one aliased its source, its fields could not be read or written (P9999),
and a function block's structure output could not be copied to its caller
([issue 2331](https://github.com/ironplc/ironplc/issues/2331)).

Where does such a variable's storage live, and for how long?

## Decision Drivers

* **IEC 61131-3 forbids recursion**, and analysis rejects a recursive cycle,
  so a POU has at most one activation at a time. Tasks are scheduled
  cooperatively, so no other task runs in the middle of one.
* **One storage model for a body's variables.** The variable table already
  gives each function, function block and method a statically assigned run
  of slots ([ADR-0046](0046-flat-variable-table-for-function-calls.md)).
* **Static allocation in the VM.** Every size is declared in the container
  header and allocated once
  ([ADR-0010](0010-no-std-vm-for-embedded-targets.md)).
* **Memory on small targets.** A run that every POU keeps for itself adds up
  over all of them.

## Considered Options

* Static storage: each structure or array a POU declares has a run of the
  data region of its own, reserved by the layout and set up by the POU's
  prologue on every call.
* A data stack: each call pushes a frame of the data region for the
  structures and arrays of the callee, addressed relative to the frame.

## Decision Outcome

Chosen option: "Static storage", because a POU has at most one activation
at a time, so a run of its own is never live twice, and it is the model the
variable table already uses for the same frames (ADR-0046).

* The layout reserves a run of the data region for each structure or array
  `VAR_INPUT`, `VAR` and `VAR_TEMP` of a function or method, and each
  structure or array `VAR_TEMP` of a function block, as it does for a
  global's or the program's variable. A frame takes the scratch slots of its
  structures and arrays after its other slots, so a function's parameters
  stay first.
* The prologue sets up each such run on every call: it puts the run's data
  offset in the variable's slot, and the headers of the strings it holds, and
  then the starting value is stored into it. A `VAR_INPUT` is copied in from
  the argument, whose data offset the call passes in its slot, so the body
  works on a copy (REQ-LOW-codegen-206).
* A structure or array field of a function block instance gets storage of
  its own the same way, laid out after the instance's fields, as an instance
  a field holds is. That is the next step of
  [issue 2679](https://github.com/ironplc/ironplc/issues/2679), which tracks
  this work.

### Consequences

* Good, because no VM or container change is needed: the instructions that
  reach a global's structures and arrays reach a body's the same way.
* Good, because a variable's storage is laid out once, at compile time, as
  ADR-0010 asks.
* Good, because the run a POU keeps is the weight a data stack's frame would
  have, so the call-graph walk that bounds call depth (`call_graph.rs`) would
  size a stack from the same numbers if one is adopted later.
* Bad, because the data region holds the runs of every POU, even those never
  active at once, where a stack would hold only those of the heaviest path of
  calls.
* Bad, because it holds only while a POU is never live twice. A body that
  reaches another instance of its own block shares its frame with it already
  (ADR-0062), and preemptive tasks would make a POU live twice.

### Confirmation

The end-to-end tests of `end_to_end_body_aggregate_storage.rs` read a
function's, a method's and a block's structures and arrays back by value,
including a second call that starts them again and an input the callee
writes without changing its caller's variable.

## Pros and Cons of the Options

### Static storage (chosen)

* Good, because it needs no change to the VM or the container format.
* Good, because a body reaches its structures and arrays as a program reaches
  its own.
* Bad, because the data region is the sum of every POU's runs.

### A data stack

Each call would push a frame of the data region for the callee's structures
and arrays, popped on return, and the instructions that reach them would take
their data offset relative to the frame.

* Good, because the data region would need only the heaviest path of calls,
  which matters on small targets.
* Good, because a POU live twice at once, under preemptive tasks or a future
  extension that allows recursion, would get a frame of its own.
* Bad, because the VM would need a frame base and frame-relative addressing
  for the instructions that reach structures, arrays and strings, and the
  container a field for the stack's size.
* Bad, because it overlaps with removing the VM's copy of an instance's fields
  ([issue 2120](https://github.com/ironplc/ironplc/issues/2120)), and would
  want designing with it.

## More Information

Revisit this decision if tasks become preemptive, or if the data region of
programs for small targets outgrows them; a data stack is the option to
take then.

### Postscript (2026-12-15): string fields of a function block

A `STRING` or `WSTRING` field of a function block instance had the same gap a
structure or array field had: the layout reserved one run for the field per
block, shared by every instance, wrote no header into it, and a caller kept
the index of a temporary buffer in the field's slot, so the block's body
trapped on the field and a value passed in never reached it
([issue 1753](https://github.com/ironplc/ironplc/issues/1753)).

The decision above holds for them unchanged, and now covers them: each string
field of each instance has a run of the data region of its own, laid out
after the instance's fields as a structure or array field's is, sized by the
field's capacity, and the setup block stores its offset in the field's slot
and writes its header. The body reaches the string through its copy slot, as
the one element of a one-element array of strings, so no VM or container
change was needed (REQ-LOW-codegen-235, REQ-LOW-codegen-229 in
[Lowered Program](../design/lowered-program.md)). A structure or array field
that holds a string still has no run of its own.

### Postscript (2026-12-17): function block instances of a body

A function block instance that a function or method declares in `VAR` or
`VAR_TEMP`, or that a function block declares in `VAR_TEMP`, starts again on
every call, as IEC 61131-3 and TwinCAT have every such variable do. It had
only a slot, which held no instance, so a call of it was not supported
(P9999).

The decision above holds for them unchanged, and now covers them: each such
instance has a static run of the data region of its own, laid out as a
program's instance is, its fields followed by the runs of the instances,
strings, structures and arrays they hold. The prologue starts it in its
initial state on every call (REQ-LOW-codegen-202, REQ-LOW-codegen-206 in
[Lowered Program](../design/lowered-program.md)). No VM or container change
was needed.

The cost the decision names grows with them: every such instance keeps its
run for the life of the program, one per declaration, whether or not its POU
is running. A method that declares a block holding large tables, as
AstroBROT's test suites do with blocks that hold eleven
`ARRAY[1..77] OF LREAL` tables, keeps that run for each method that declares
one, about 23 KB for each of its `FB_EQ2HOR` instances. That cost is accepted
for now; a data stack remains the option to take if it outgrows small
targets.
