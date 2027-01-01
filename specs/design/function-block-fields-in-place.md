# Design: Function Block Fields in Place

status: approved
date: 2026-12-31

## Overview

A function block body, and a method's, works on the fields of its instance
where they are
([ADR-0062](../adrs/0062-a-body-works-on-its-instances-fields-in-place.md),
REQ-LOW-codegen-037 and REQ-LOW-codegen-038 in
[Lowered Program](lowered-program.md#instance-fields)). The bytecode VM does
not do that. It copies an instance's fields into slots that belong to the
block before a body runs, and back after. This document is the VM and
backend design that removes the copy
([issue 2120](https://github.com/ironplc/ironplc/issues/2120)).

It has four parts:

- **An instance is one run of the data region.** Its fields, and whatever
  they hold, lie in that run, each at an offset its block's type fixes.
- **A body receives a reference to its instance,** and reaches a field at an
  offset from it. That reference is the value of `THIS` and equals
  `ADR(inst)`.
- **The VM checks an instance once, when a call binds it,** against the
  object table, which records each run that holds an instance.
- **The backend reaches every place one way:** an address, then offsets and
  subscripts. The modules that exist for the copy go.

Several choices here are [decisions a person
makes](../steering/development-standards.md#decisions-a-person-makes). They
are listed first, with what the maintainer decided for each, between
2026-12-29 and 2026-12-31. Three have an ADR:
[ADR-0095](../adrs/0095-an-instance-is-one-run-and-a-body-receives-a-reference-to-it.md),
[ADR-0096](../adrs/0096-an-instance-is-checked-when-a-call-binds-it.md) and
[ADR-0097](../adrs/0097-each-field-of-an-instance-is-a-variable-of-its-own.md).

This document has no requirement IDs. Each rule gets one together with its
conformance test, in the pull request that builds it, as in
[Pointers and the Bytes of a Value](pointer-memory-model.md#open-questions).

## Decisions

| | Decision | Outcome |
|---|---|---|
| 1 | How wide a value is in the data region | **Decided 2026-12-29: 8-byte slots stay.** Packing is a separate decision, to make before the VM's translation for pointers is written |
| 2 | An instance is one run, a body receives a reference to it, and `ADR(inst)` is that reference | Yes ([ADR-0095](../adrs/0095-an-instance-is-one-run-and-a-body-receives-a-reference-to-it.md)) |
| 3 | An instance is checked when a call binds it, and not again at each field | Yes ([ADR-0096](../adrs/0096-an-instance-is-checked-when-a-call-binds-it.md)) |
| 4 | Which variable a pointer to a field of an instance names | **Decided 2026-12-30: each field is a variable with a number of its own, and a reference has 24 bits for the variable** ([ADR-0097](../adrs/0097-each-field-of-an-instance-is-a-variable-of-its-own.md)) |
| 5 | Whether a call through a pointer runs the body of the instance's own block | Not in this change: trap unless the instance is of the pointer's block |
| 6 | Whether two instances may have the same address | Accept it for an instance and the instance its first field holds |
| 7 | What happens to containers of version 7 | Refused, as every earlier version is |

### 1. How wide a value is in the data region

Today every array element, structure field and function block field takes
an 8-byte slot of the data region
([ADR-0026](../adrs/0026-structure-memory-layout.md)).
[ADR-0090](../adrs/0090-a-pointer-names-a-variable-and-a-byte-in-it.md),
point 4, decided on 2026-12-27 that this stays, and that an access through a
pointer maps each byte to the slot that holds it. That ADR weighed storing
arrays and structures as their bytes and set it aside, because "every load
and store of an element or a field changes, not only those through a
pointer".

This change touches every load and store of a field of an instance anyway,
so the question comes back. Three options:

- **(a) Slots.** An instance's fields, and the structures, arrays and
  instances they hold, are inline in the instance's run, each elementary
  value in an 8-byte slot. Pointers translate, as ADR-0090 decided.
- **(b) Bytes.** Every run of the data region holds the bytes the pointer
  design defines. A load or store states a width. ADR-0026 and point 4 of
  ADR-0090 are superseded.
- **(c) Slots for an instance's own fields, bytes for arrays and
  structures.** An elementary field of an instance keeps its 8-byte slot. An
  array or a structure is stored as its bytes wherever it is: a variable, a
  field, an element.

What I found when I tested the case for (b):

- **This change does not need it.** Everything issue 2120 asks for depends
  on where a field is, not on how wide it is. The sections below are the
  same under all three options, except those marked.
- **"One layout for the VM and WebAssembly" is weaker than it sounds for an
  instance.** A function block instance has no bytes a program can read
  (ADR-0090, point 2). Only each field has. A program cannot tell whether an
  `INT` field takes 2 bytes of the run or 8, so a slot for it is not a
  translation that can be wrong: the value's bytes are the low bytes of the
  slot, at the slot's own address.
- **The translation does not go away under (b).** A store through a pointer
  must still find what it writes to: a `BOOL` stores 1 for any byte that is
  not 0, an enumeration or subrange traps on a value it does not have, a
  padding byte drops the write, and a reference or an instance has no bytes.
  So the VM walks the variable's record on such an access under every
  option. What (b) removes is the mapping from a byte offset to a slot
  inside an array or a structure, and the widening of the value.
- **What (b) gains is real:** an array of `BYTE` takes an eighth of the
  memory, `MEMCPY` between variables of one type is one copy, the object
  table holds one offset for each field where (a) needs the byte offset and
  the slot offset, and the backend has one layout where (a) has a slot
  layout beside the byte layout `SIZEOF` and addresses use.
- **What (b) costs is also real:** every instruction that reads or writes an
  element or a structure field changes (`LOAD_ARRAY`, `STORE_ARRAY`, their
  `DEREF` forms, `REF_ELEM`, `COPY_REGION`), with the peephole optimizer's
  patterns for them; the 29 standard function blocks the VM runs natively
  read their instance as 8-byte slots (`vm/src/intrinsic.rs`); the debugger
  reads slots; and a decision two days old is reversed. Under (c) the
  standard blocks and every access to a field of an instance stay as (a)
  has them, and the rest of the cost remains.

| | (a) Slots | (b) Bytes | (c) Slots for fields, bytes for aggregates |
|---|---|---|---|
| Needed for issue 2120 | Yes | No | No |
| Recorded decisions changed | None | ADR-0026, ADR-0090 point 4 | ADR-0026, ADR-0090 point 4 |
| Access to a scalar field of an instance | One 8-byte load | One load that states a width | One 8-byte load |
| Access to an array element or structure field | Unchanged | Changes everywhere | Changes everywhere |
| Standard blocks the VM runs natively | Unchanged | Rewritten to read widths | Unchanged |
| Pointer into an array or structure | Byte offset mapped to a slot | Direct | Direct |
| Memory of `ARRAY OF BYTE` | 8 bytes an element | 1 | 1 |
| Layouts the backend holds | Slots, and bytes for `SIZEOF` and addresses | Bytes | Bytes, and a slot for each scalar field |

**Decided by the maintainer on 2026-12-29: (a).** ADR-0026 and point 4 of
ADR-0090 stand, so this decision needs no ADR of its own. It was the
recommendation: it is the smaller step, it reverses nothing, and none of it
is thrown away if aggregates are packed later, because the layout is one
function, and an instruction names a field by a byte offset, not by a field
number.

Packing is still worth deciding, as a decision of its own, and the time to
decide it is before the VM's translation of ADR-0090 point 4 is written,
because that translation is the code packing deletes. If it is decided then,
my lean is (c): it removes the hard half of the translation and the memory
cost, and leaves the standard blocks and field access alone.

[If aggregates are packed later](#if-aggregates-are-packed-later) lists what
that would change in this design.

### 2. An instance is one run, and a body receives a reference to it

Today an instance variable has a slot that holds the data offset of its
fields, and `ADR(inst)` is the index of that slot. A structure, an array, a
string or an instance that a field holds lives after the instance's fields,
and the field's slot holds its offset.

Proposed: a field holds its value, whatever the value is, inside the
instance's run. A body receives a reference to the run. `ADR(inst)` is that
reference: it names the run, not a slot. See
[An instance is one run](#an-instance-is-one-run) and
[A body receives its instance](#a-body-receives-its-instance).

What changes for a program: two pointers to one instance still compare
equal, and a call or a field reached through one gives what it gave. The
number a pointer to an instance holds changes. A program sees that only by
arithmetic on the pointer or by viewing it as a number, both of which
ADR-0090 gives a new meaning anyway. This is of ADR weight because it fixes
the layout of an instance and the meaning of `ADR(inst)` for the VM.

*Decided 2026-12-31: yes.* It is the constraint the issue's comments of
2026-12-16 and 2026-12-25 state, and the only form in which a body can
produce a value that equals `ADR(inst)`.

### 3. An instance is checked when a call binds it

[ADR-0089](../adrs/0089-every-access-through-a-reference-is-checked-when-it-runs.md)
point 3 says the references the compiler makes for itself are checked where
they are followed. A body's instance parameter is such a reference, and a
body follows it at every field. Checking each of those against the object
table would put a table lookup in every field access.

Options:

- **Check each field access** against the table.
- **Check once, when the call binds the instance.** The VM checks that the
  reference names an instance of the callee's block, or of a block that
  extends it, before the body runs. It then holds the instance in the frame,
  where no program value can change it. A field access is an offset from
  what the frame holds, checked against the data region and no more.

*Decided 2026-12-31: check once.* The instance cannot change during the call,
and the offset is an operand the compiler wrote, which the pointer design
already leaves to verification ("an access that uses no reference is not
judged"). This reads ADR-0089 for one kind of reference; it needs recording
as such.

### 4. Which variable a pointer to a field names

The pointer design says "a field of a function block is a variable of its
own", and that arithmetic never changes the variable a pointer names. A
reference has 16 bits for the variable.

One body runs for every instance of its block, so it has to make `ADR(x)`
for its field `x` from the reference it was given. Two ways:

- **(i) A reference names the run, and the field is found from the
  address.** `ADR(x)` is the instance's reference with the field's offset
  added. Every run has one entry in the object table. An access is checked
  against whichever field its address lies in.
- **(ii) Each field is a variable with a number of its own.** The variables
  of an instance are numbered in a fixed order, so `ADR(x)` adds a constant
  to the variable part as well as to the address. An access is checked
  against the field the reference was made for.

Neither lets an access leave the data region, split across two fields, or
read or write the bytes of a reference or an instance. They differ in what
happens to a pointer that is wrong but still inside the run. A run can be
large: `axes : ARRAY[1..100] OF FB_Axis` is one run.

| A program does this | (i) | (ii) |
|---|---|---|
| Walks one byte at a time past the end of a field | Traps, if the layout leaves an unused address after every field. Without that, it writes the next field when the first field fills its slots | Traps |
| Adds a wrong number to a pointer, which lands at the start of another field of the same instance | Followed, if the access fits that field. The other field is changed and nothing reports it | Traps |
| The same, landing in a field of another element of an array of instances, or of a nested instance | Followed, if it fits | Traps |
| A reference the compiler made wrongly, inside the right run | Followed, if it fits | Traps unless the address lies in the field its number names |
| Moves between the elements or fields of one array or structure | Followed | Followed: the pointer design makes a whole array or structure one variable |

So **(ii) is the safer option**. Under (i) the VM can run a program whose
pointer arithmetic is wrong and change a variable the pointer was never
bound to, without a trap. Under (ii) it stops.

What (ii) costs:

- **Numbers.** The variable part of a reference must count every instance
  and every field of an instance that a reference can name. Which fields
  those are is known for each block when the program is compiled: the ones
  some code takes a reference to. With 16 bits, a program is refused
  (P9997) when the count passes 65,536: for example 10,000 instances of a
  block with seven such fields. The split of a reference's 64 bits is
  [ADR-0090](../adrs/0090-a-pointer-names-a-variable-and-a-byte-in-it.md)'s,
  which is not built, so the variable part can be widened before it is, by
  narrowing the address: 24 bits each for the variable and the address
  gives 16 million variables and a data region of 16 MB.
- **No table rows.** The table still has one entry for each run. A field's
  number is the run's first number plus a constant of the block's type, so
  the VM finds the field by arithmetic on the record of the run.
- **Speed.** About the same. Both walk the record of the run on an access
  through a reference, (i) by address and (ii) by number.
- **Every backend numbers an instance's variables the same way.**

**Decided by the maintainer on 2026-12-30: (ii), with the variable part of a
reference widened to 24 bits and the address narrowed to 24**
([ADR-0097](../adrs/0097-each-field-of-an-instance-is-a-variable-of-its-own.md)).
Safety comes first
([ADR-0005](../adrs/0005-safety-first-design-principle.md)), and (ii) is
the option under which a wrong pointer stops the program.
[The object table](#the-object-table) has the numbering.

### 5. Which body a call through a pointer runs

`p^()` with `p : POINTER TO Base`, bound to an instance of a block that
extends `Base`, runs that block's body in CODESYS and TwinCAT. Which body it
runs here is the second phase of
[ADR-0041](../adrs/0041-staged-method-and-interface-dispatch.md), which is
not decided. With this design the VM knows the instance's own block when it
binds the call, so both are possible:

- **Trap** unless the instance is of exactly the pointer's block.
- **Run the body of the instance's own block.** This is what TcUnit needs.
  It also means the callee is not known when the program is compiled, so
  the lowered program has to list the blocks it can be, as it does for a
  call through an interface, and the call-depth bound has to cover them.

Running `Base`'s body on an instance of an extending block is not an option:
no real target does it ([ADR-0036](../adrs/0036-no-ironplc-dialect.md)).

*Decided 2026-12-31: trap, in this change.* The second option is ADR-0041's
phase 2 and wants its own design. A method call through a pointer is not
affected: it is a call of one method, and the analyzer already refuses it
(P9999) when a block that extends the pointer's block overrides that method
(`rule_method_call_declared.rs`).

### 6. Two instances with one address

An instance, and the instance its first field holds, start at the same
byte, so `ADR` of each is the same address, as in C. In CODESYS and TwinCAT
they differ, because a function block instance starts with hidden data.

- **Accept it.**
- **Start every user-defined instance with a hidden slot.** It costs 8 bytes
  an instance. It could hold the block's type, which ADR-0041 phase 2 might
  use.

*Decided 2026-12-31: accept it.* A program is affected only if it compares a
pointer to an instance with a pointer to the instance in that instance's
first field. The layout is one function, so a hidden slot can be added with
phase 2 if that design wants it.

### 7. Containers of version 7

The container format gains instructions and loses others, so its version
becomes 8. Every earlier bump made the reader refuse the older version, on
the ground that the compiler and the VM ship together and no container is
deployed
([Variable Inspection Model](variable-inspection-model.md#the-link-lives-on-varnameentry-not-in-a-separate-table)).

*Decided 2026-12-31: the same.* A version 7 container is refused with
`UnsupportedVersion` and is compiled again from its source.

### What changes for existing programs

These follow from ADR-0062, which is decided. They are listed so the facts
are in front of whoever approves the change.

- **A trap inside a body keeps the writes the body made.** Today they are
  lost.
- **A reference to a field taken inside a body names that instance's
  field.** Today it names a slot every instance of the block shares.
- **A debugger stopped inside a body shows the instance's fields as they
  are.** Today the data region holds the values from before the call.
- **Programs the backend refuses today compile:** see
  [Tests that turn](#tests-that-turn).
- **A block with more than 255 fields compiles.** Today it is P9997
  (REQ-LOW-codegen-191).
- No program that compiles and runs without a trap today gives another
  result, apart from the second bullet. That is the intent, and the
  end-to-end suite is what shows it.

## Today

I read the code for each of these.

- **The copy.** `FB_CALL` and `METHOD_CALL` copy `num_fields` 8-byte fields
  from the instance's data offset into the block's slots of the variable
  table, and push a frame that records where they came from.
  `handle_frame_return` copies them back (`vm/src/vm.rs`,
  `FbCallReturn::copy_out` in `vm/src/frame_stack.rs`).
- **A body reaches only its own block's slots.** The frame's
  `VariableScope` covers the shared globals and one run of slots.
- **A field fits one slot.** So a structure, array, string or instance that
  a field holds has a run of its own after the instance's fields, and the
  field's slot holds its offset (`codegen/src/held_instances.rs`).
- **A reference is one of three forms** (`container/src/reference.rs`):
  null, a slot index, or `2^32 + offset` for a byte of the data region. The
  form of the pointer design (a call, a variable and an address) is not
  built.
- **The object table has a format and a load-time check**
  (`container/src/object_table.rs`, `vm/src/load_check.rs`). No crate builds
  one. It has no kind for an instance.
- **Every instance is static.** A program's, a global's, and those a
  function, method or block declares for itself
  ([ADR-0068](../adrs/0068-a-bodys-structures-and-arrays-have-static-storage.md))
  each have a run the layout places when it compiles. Nothing is allocated
  when the program runs.
- **Lowering covers every statement,** so the ordering constraint in the
  issue is met: no body mixes two routes.

What the copy bought: a field in a body is a variable-table slot, read by
the same `LOAD_VAR` as a local, and the VM needed no instruction that
addresses the data region relative to an instance.

## An instance is one run

An instance of a function block is one run of the data region. For a block
`B`:

- If `B` extends a block, the run begins with that block's run, laid out as
  that block lays it out (REQ-LOW-ir-176). So a field of the base is at the
  same offset in every block that extends it.
- Then each field of `B`, in the order of its lowered type
  (REQ-LOW-lowering-170), holds its value in the run:

| A field that is | Takes |
|---|---|
| An elementary value, an enumeration, a subrange | One slot |
| A reference, a pointer, an interface value | One slot |
| A structure or an array | The run a variable of that type takes, inline: a slot for each elementary field and element ([ADR-0026](../adrs/0026-structure-memory-layout.md)) |
| A `STRING` or `WSTRING` | Its header and its capacity, inline, padded to a whole number of slots |
| A function block instance | That block's run, inline |
| An array of instances | The elements' runs one after another, each the size of the block's run |

- A standard block's run is the fields the VM's native block uses, the
  hidden ones included, as today.
- The size of a run is a whole number of slots, and every field starts at
  a multiple of 8 bytes.
- An offset is 32 bits. A block has no limit on its number of fields.

One function of the layout gives the size of a type's run and the offset of
each field. Nothing else in the backend computes either.

No field holds an offset. So:

- **A nested place is at a constant offset** from its instance: `a.b.c` is
  the offset of `b` in `a`'s block plus the offset of `c` in `b`'s.
- **Every instance the layout places has an address the compiler knows.**
  `init`, a prologue and the program's body reach such an instance, and any
  place in it at constant subscripts, by a constant.
- **A copy of an instance is a copy of its run.**

An instance variable no longer needs a slot of the variable table: nothing
reads an offset from one.

Where the runs are does not change: a program's and a global's instances for
the life of the program, and a function's, method's or block's own at the
static run ADR-0068 gives them.

## A body receives its instance

Each frame of the VM holds an **instance**: the reference the call was given,
or none for a function's frame. It replaces `fb_return` in `Frame`. Nothing
a program does changes it during the call.

In the lowered program a body's own field is
`Place { root: this, path: [Deref, Field(x)] }` (REQ-LOW-lowering-034). The
backend emits `this^` as "the frame's instance", and the field as an offset
from it.

| Body | Its instance |
|---|---|
| A function block's body | The reference `FB_CALL` was given |
| A method's body | The reference `METHOD_CALL` was given: the method's first argument (REQ-LOW-lowering-076) |
| A call through `THIS^` or `SUPER^` | The calling frame's instance, passed again |
| `init` | None. Every place it stores into is at a constant address |
| A prologue | Its body's. An instance of the body's own that starts again is at a constant address |
| The program's body | None in the VM. A program's variables stay in slots, as today |

**`THIS` is the frame's instance** (REQ-LOW-lowering-233). It equals
`ADR(inst)` because both are the same reference, however the instance was
reached:

| The instance is | The caller passes |
|---|---|
| A variable | A constant: the reference to its run |
| A field of the instance the caller runs on | The caller's instance, plus the field's offset |
| An element of an array of instances | The array's reference, plus the element's position times the size of a run, after the bounds check |
| What a pointer refers to | The pointer |

A reference to an instance that
[lives only during a call](pointer-memory-model.md#a-pointer-to-a-variable-that-lives-only-during-a-call)
carries that call's count. The instance's body receives the reference whole,
so `THIS` and `ADR(x)` taken inside it carry the count too.

## Reaching a place

The backend reaches a place by one fold over its path:

| Step | Emits |
|---|---|
| The root is `this^` | The frame's instance |
| The root is a variable with a run | Its address, a constant |
| `Field(f)` of an instance or a structure | Add the field's offset |
| `Index` | Check the position against the array, and add it times the stride |
| `Deref` of a pointer to an instance | Check the reference (below), and take its address |

Then one instruction reads or writes what is there: a slot, a string, or a
run copied whole. The same fold makes a reference: it starts from a
reference, and each step changes the address and keeps the rest.

The instructions this needs. Names and numbers are settled in
[Bytecode Instruction Set](bytecode-instruction-set.md) by the pull request
that adds them.

| Instruction | Stack | Does |
|---|---|---|
| `LOAD_SELF off`, `STORE_SELF off` | `[] → [v]`, `[v] → []` | Read or write the slot at `off` from the frame's instance |
| `SELF_REF` | `[] → [ref]` | Push the frame's instance: `THIS`, and the start of any place under `this^` that is not one slot |
| `LOAD_CELL off`, `STORE_CELL off` | `[at] → [v]`, `[v, at] → []` | Read or write the slot at `off` from an address |
| `OFFSET n` | `[at] → [at']` | Add `n` to the address |
| `FIELD_REF vars, n` | `[ref] → [ref']` | Add `vars` to the variable of a reference and `n` to its address: the reference to a field, from the reference to its instance |
| `INDEX desc` | `[at, i] → [at']` | Trap unless `i` is a position of the array `desc` describes (V4005); add `i` times its stride |
| `STR_LOAD_AT`, `STR_STORE_AT` | `[at] → [buf]`, `[buf, at] → []` | Read or write the string whose header is at the address |
| `COPY_BYTES n` | `[from, to] → []` | Copy `n` bytes; the two may overlap |
| `INSTANCE type` | `[ref] → [at]` | Make the [binding check](#the-binding-check) for block `type` |

`OFFSET` and `INDEX` change the address and keep the rest, so they work on
an address and on a reference alike: a place inside one variable keeps that
variable's number. For an array of instances, `INDEX` on a reference also
adds the position times the number of variables an element has. `LOAD_SELF` and `STORE_SELF`
are `SELF_REF`, `LOAD_CELL` fused, so the common access is one instruction,
as `LOAD_VAR` is today.

Every one of them checks the bytes it touches against the data region and
traps with `DataRegionOutOfBounds` otherwise, as `FB_LOAD_PARAM` does today.

`FB_LOAD_INSTANCE`, `FB_LOAD_PARAM` and `FB_STORE_PARAM` go: `LOAD_CELL` and
`STORE_CELL` do what they did, with an offset where they had a field number
of one byte.

The instructions that reach an array or a string through a variable's slot
(`LOAD_ARRAY`, `STR_LOAD_VAR` and the rest) stay for variables that have a
slot. Moving those onto the same fold is a later simplification this design
allows and does not require.

## Calls

**`FB_CALL type`** takes a reference and leaves it, as today.

1. It makes the [binding check](#the-binding-check) for `type`.
2. For a standard block, the native code runs on the instance's bytes, as
   today.
3. For a user-defined block, it pushes a frame whose instance is the
   reference and runs the body. It copies nothing, before or after.

**`METHOD_CALL function, params`** pops the arguments into the method's
parameter slots, takes the reference beneath them, makes the binding check
for the method's block, and pushes a frame whose instance is the reference.
Its operands for the block's slots and field count go.

**Inheritance.** A method is compiled once. Its body reaches a field at the
field's offset in the method's own block, and every block that extends that
block has the field at the same offset. So the one body runs on an instance
of any of them. The backend's copies of inherited methods
(REQ-LOW-codegen-222) go, and so does the limit on which methods can be
copied.

**`THIS^` and `SUPER^`.** `THIS^.m()` and `SUPER^.m()` are calls of the
method lowering resolved (REQ-LOW-lowering-221), with `SELF_REF` as the
instance. There is no second calling convention.

**A frame's own variables.** A block's body keeps its `VAR_TEMP` and
temporaries in slots of its own, and a method its parameters, variables and
result, each as a function does
([ADR-0046](../adrs/0046-flat-variable-table-for-function-calls.md)). A
block's bodies no longer share one run of slots. Those slots are still one
set for each body, not for each call, which holds while a body is never
live twice (ADR-0068).

**A call's inputs and outputs** are the stores the lowered program has:
an `Assign` to `inst.x` before the `FbCall`, and a read of `inst.q` after.
The backend emits each as any other store, so it no longer gathers a call's
input stores to emit them with the call.

### The binding check

Given a reference and a block `T`:

1. The null reference traps (V4004).
2. The reference's variable is one the object table has, or it traps.
3. That variable is an instance whose block is `T` or extends `T`, and the
   reference's address is where the instance starts, or it traps.

The traps of steps 2 and 3 are those the pointer design gives a reference
that names no entry and an access that does not fit.

A call through a pointer to a block's body also traps unless the block is
exactly `T` ([decision 5](#5-which-body-a-call-through-a-pointer-runs)).

The cost is finding the variable: a binary search of the runs by their
first number, then a step for each level of nesting. A reference has to
carry its variable for this, so the pull request that adds the check also
gives a reference the form of
[What a pointer is](pointer-memory-model.md#what-a-pointer-is).

When a container is loaded, the VM also checks that each `LOAD_SELF` and
`STORE_SELF` in the body of a block or a method names an offset inside that
block's run, as it checks each `FB_CALL` today (`vm/src/load_check.rs`). So
an access through the frame's instance cannot leave the instance.

## References into an instance

A field has one storage for the life of its instance, so a reference to it
is good for as long.

- **`REF(x)` and `ADR(x)` in a body** are `SELF_REF`, `FIELD_REF`. Outside it,
  `ADR(inst.x)` is the same reference, built from the instance's.
- **A `VAR_IN_OUT` argument** that is a field, or an element or field
  inside one, is passed the same way. The limits the issue lists go:
  `REF(inst.x)`, `REF(arr[i])` for an array a field holds, and an in-out
  argument that is not a named variable.
- **The callee follows it** with the instructions that follow any reference.
  A reference to a byte of the data region already exists
  (`data_region_reference`), and `LOAD_INDIRECT` and `STORE_INDIRECT`
  already follow it to a slot.
- **The check of ADR-0089** applies to it as to any reference, once it is
  built: the access must fit the field the reference was made for
  ([decision 4](#4-which-variable-a-pointer-to-a-field-names)).
- **The call-lifetime rule of
  [ADR-0091](../adrs/0091-a-pointer-to-a-calls-variable-is-checked-when-it-is-followed.md).**
  A field of an instance that lasts as long as the program is not a call's
  variable, and a pointer to it is never refused for its age. A field of an
  instance that starts again on every call belongs to the call of the
  function or method that declares the instance. A reference to it carries
  that call's count, whether the declaring body made it or the instance's
  own body did, since that body received the count in its instance.
- **A method's own variables** are a call's variables, as a function's are.

`p^.x` with `p` a pointer to a block is `INSTANCE`, then the field's offset.
`p^.M()` and `rf.M()` pass the pointer to `METHOD_CALL`.

An interface value can hold the same reference beside its block. Calls
through an interface are not part of this design.

## Starting values

**`init`** stores each starting value at the constant address of its place.
It no longer writes a block's slots to reach a nested place
(REQ-LOW-codegen-227), and it writes each string's header at the string's
constant address with `STR_INIT`, as today.

**A prologue** starts an instance of the body's own the same way, at
constant addresses.

**A template**
([ADR-0076](../adrs/0076-a-restarting-instance-is-copied-from-a-template.md))
stays, and is the whole of a restart: one `COPY_BYTES` of the template over
the instance's run. Two things in that ADR go:

- The offsets stored again after the copy. No field holds one.
- The limit to runs that are a whole number of slots. Every run is.

What the template still does not hold, a starting value that is not a
constant, is stored after the copy, as today.

A template could later be a part of the container file that the VM copies
into the data region at load, which would remove the functions that fill
templates. That is not part of this design.

## Copying an instance

`f := g` is one `COPY_BYTES` of the size of the block's run. Standard
blocks' hidden fields, strings, structures, arrays and nested instances come
with it, since all are in the run.

## The object table

The table gains a held type for an instance:

| Kind | Layout after the kind byte | Size of a value |
|---|---|---|
| 5 instance | reserved (u8), `block` (u16), `base` (u16), `num_fields` (u16), `size` (u32), then `num_fields` fields of `offset` (u32), `held_type` (u16) | `size` |

- `block` is the block's type id, the operand of `FB_CALL`.
- `base` is the index of the held type of the block it extends, or `0xFFFF`.
- The fields are all of the instance's, the base's first. A standard
  block's are its slots, hidden ones included.
- A scalar or a reference field is a slot of 8 bytes, as the table's scalar
  and reference held types already are.

**Numbering.** Every variable a reference can name has a number, which is
the variable part of a reference (24 bits). A held type says how many
numbers a value of it takes:

| Held type | Numbers |
|---|---|
| Scalar, reference, string, structure, an array of anything but instances | 1 |
| Instance | 1 for the instance, then those of each field, in order |
| Array of instances | Those of one element, times the number of elements |

So inside an instance, the instance is number 0, and each field's first
number is a constant of the block's type. A block that extends another
numbers that block's fields first, as that block does. The objects of the
table are numbered in the table's order, each taking the numbers of its
held type, so the VM finds a variable by a search for its object and then
arithmetic on the held type. Nothing is stored for each field of each
instance.

A reference to a field is checked two ways when it is followed: its
address lies in the field its number names, and the access fits that
field.

A run that holds an instance, or an array of instances, is a run object. So
is the static run of each instance a body declares for itself.

Checks at load, beside those the table has:

- a field of an instance does not start before the end of the field ahead of
  it, or end past `size`;
- `base` is lower than the type's own index, names an instance, and that
  instance's fields are the first of this one's, at the same offsets.

This is the part of the table the bytecode backend builds first: the runs
that hold instances. They are laid out as this design has them, so the
table is built once. The entries for other variables, and a reference that
names its entry, come with the pointer design.

Two notes for that work, which this design does not decide:

- The address of a byte of the data region is its offset, as the table's
  format already implies: a run object records a data offset and no
  separate range of addresses. `NULL` is address 0, so the layout must leave
  offset 0 unused once a pointer can be compared with a number.
- An instance's fields are apart by the layout of its block. If the
  addresses of two variables are to agree between backends, the offsets of
  a block's fields have to come from one place every backend reads.

## The container and the instruction set

- **A data region of at most 16 MB,** which is what 24 bits of address
  reach. The backend reports a larger one as P9997.
- **Version 8.** A reader refuses any other
  ([decision 7](#7-containers-of-version-7)).
- **New instructions:** those under [Reaching a place](#reaching-a-place).
  The instruction set has one free opcode and unused type tags on the
  function block opcodes, which is where they fit.
- **Changed:** `FB_CALL` takes a reference and copies nothing.
  `METHOD_CALL` loses two operands.
- **Removed:** `FB_LOAD_INSTANCE`, `FB_LOAD_PARAM`, `FB_STORE_PARAM`.
- **`UserFbDescriptor`** keeps `type_id`, `function_id` and `var_offset`,
  which now places only the body's own slots. `num_fields` becomes
  reserved.
- **`FbTypeDescriptor`** listed a block's fields by number for the planned
  verifier's check of `FB_LOAD_PARAM`. The instance held type is that
  record now, by offset.
- **Traps.** No new code beyond those the pointer design adds.
  `DataRegionOutOfBounds` stays the trap for an address outside the region.

The rules in [Bytecode Verifier Rules](bytecode-verifier-rules.md) that
name the removed instructions are rewritten for the new ones in the same
pull request.

## The debugger and variable access

The debug section already describes an instance the way this design stores
it: a variable has the static offset of its contents, a `COMPOSITE_TYPE`
gives each field a byte offset, and every field is inline
(REQ-VI-container-028 in
[Variable Inspection Model](variable-inspection-model.md)). Today that last
rule is not true of a structure, array, string or instance a field holds.
After this change it is.

- **Finding a field.** The address of `a.b.c` is the offset of `a`'s run
  plus the byte offsets of `b` and `c`. No slot is read on the way.
- **Reading it.** A scalar is read from its 8 bytes there, as now.
  `ironplc-vm-variables` reads through `VariableView::data_region`, which
  does not change.
- **What codegen emits.** A user-defined block's fields at the layout's
  offsets, in place of `field_index * 8` (REQ-VI-codegen-050), and each
  field's real type, in place of `OTHER` for a field it could not lay out
  (REQ-VI-codegen-051).
- **A frame's variables.** Today a block's fields are listed as the
  variables of its body's function, read from the block's slots
  (`Variables::iter_function`). They are no longer there. A stopped frame
  shows its instance instead: the VM exposes the instance of each frame, and
  the fields are read from it through the block's `COMPOSITE_TYPE`. A
  method's and a body's own variables stay in slots and are listed as now.
- **Forcing and history** write and read a variable where the debug section
  says it is, so they follow.

A value read while a body is running is the current one. Today it is the
value from before the call.

## Performance

What the copy bought is that a field access is a slot load. After the
change:

| | Today | After |
|---|---|---|
| A scalar field in a body | `LOAD_VAR`: a scope check and a slot read | `LOAD_SELF`: an add, a bounds check, and 8 bytes read from the data region |
| A call of a user-defined block or a method | Each field copied in and each copied back, with a bounds check each: two copies a field | The binding check: a step for each level of nesting |
| A field of another instance, `f.x` | `FB_LOAD_INSTANCE`, `FB_LOAD_PARAM`, `POP` | A constant and `LOAD_CELL` |
| A nested instance, `a.b.x` | A load for each level | One constant offset |
| A restart from a template | A copy, then a store for each offset a field holds | A copy |

So a field access costs about what it does now, and a call costs less, by
more the more fields the block has.
[Issue 1870](https://github.com/ironplc/ironplc/issues/1870) notes that the
copy dominates the cost of a call today.

None of this is measured. `compiler/benchmarks` has no benchmark that calls
a user-defined block. The pull request that switches the backend adds one,
for a block with few fields and one with many, and reports both before and
after.

## If aggregates are packed later

Storing arrays and structures as their bytes stays open as a decision of
its own ([decision 1](#1-how-wide-a-value-is-in-the-data-region)). This
design is written so that it would change these parts and no others:

| Part | Change |
|---|---|
| The layout function | An array or a structure field takes its bytes, aligned to a slot. A scalar field of an instance can keep its slot |
| `LOAD_CELL`, `STORE_CELL` | Gain forms that state a width, for an element or a structure field |
| `INDEX` | Its stride is in bytes already |
| Structure and array held types | One offset for each field, where slots need a byte offset and a slot offset |
| The debug section | The offsets and sizes it records |

The frame's instance, the calls, the binding check, the instance held type
and the fold over a place do not change.

## What is deleted from `compiler/codegen`

Line counts are of the files today.

| Module | Lines | After |
|---|---|---|
| `held_instances.rs` | 447 | Deleted. The layout function gives each field's offset |
| `layout/field_storage.rs` | 115 | Deleted, with the scratch slot each scope took for a copy into a field |
| `body/nested_instance.rs` | 95 | Deleted. A nested instance is an offset |
| `layout/copies.rs` | 177 | Deleted. An inherited method is compiled once |
| `method_calls.rs` | 356 | Keeps the list of callees `body_order.rs` reads. The part that asks whether a call passes the calling body's instance goes |
| `body_order.rs` | 388 | Keeps the order of bodies. The copies of inherited methods go |
| `body/static_place.rs` | 470 | Deleted. A place at constant subscripts is a constant address from the same fold as any place. Its test for a constant value at a constant place moves to `template.rs`, which groups by it |
| `body/instance_path.rs` | 141 | Deleted. `init` reaches a place by its address |
| `body/template.rs` | 251 | Stays, without the offsets stored again and without the limit on a run's size |
| `body/instance_copy.rs` | 203 | Deleted. A copy of an instance is one `COPY_BYTES` |
| `body/slot_copy.rs` | 118 | Deleted. Every field has storage |
| `compile_fb_call.rs` | 182 | Deleted. A call is the reference, `FB_CALL`, `POP` |
| `body/fb_call.rs` | 283 | Shrinks to that call. The inputs are ordinary stores |
| `body/method.rs` | 205 | Shrinks. Any place is a receiver, and there is one convention |
| `instance_arrays.rs` | 111 | Deleted. An element of an array of instances is `INDEX` |

Parts of `layout/region.rs`, `layout/calls.rs`, `layout/pous.rs` and
`body/prologue.rs` that serve these go with them.

In the VM: the copy in `FB_CALL` and `METHOD_CALL`, `FbCallReturn`, and the
three removed instructions.

### Tests that turn

| File | Today | After |
|---|---|---|
| `end_to_end_method_call_receivers.rs` | `p^.M()`, `ps[i]^.M()` and `rf.M()` are P9999 | Each runs the method on the instance. A null pointer traps V4004 |
| `end_to_end_this_value.rs` | Each use of `THIS` as a value is P9999 | `THIS` is stored, compares equal to `ADR(inst)`, and a method is called through it, for an instance that is a variable, a field and an element |
| `end_to_end_deref_fb_call.rs` | `p^()` is P9999 | It runs the body of the instance, with and without an input |

New end-to-end tests, each of which fails today:

- a write made before a trap in a body is there after the trap
  (REQ-LOW-codegen-038);
- a reference to a field, taken in a body and kept, reads that instance
  after a second instance of the block has run (REQ-LOW-codegen-037);
- a method called on another instance of the calling body's block leaves
  both instances right;
- an inherited method with a structure variable, called on the calling
  body's own instance;
- an array of instances in a function and in a field of a block, and a copy
  of an instance that holds one;
- a block with more than 255 fields.

## What this amends

**Lowered Program.** REQ-LOW-codegen-037 and REQ-LOW-codegen-038 become
met, and the paragraph "The bytecode VM does not do this yet" and the
constraint "One field model per body" are removed. The requirements that
describe the copy and what was built on it are rewritten or retired, each
in the pull request that changes what it describes: REQ-LOW-codegen-178,
191, 196, 202, 206, 219, 220, 221, 222, 227, 229, 231, 232 and 235. Their
IDs are not reused.

**ADRs.**

| ADR | What happens |
|---|---|
| [ADR-0062](../adrs/0062-a-body-works-on-its-instances-fields-in-place.md) | `proposed` becomes `accepted` in the pull request that switches the backend |
| [ADR-0026](../adrs/0026-structure-memory-layout.md) | Stands |
| [ADR-0090](../adrs/0090-a-pointer-names-a-variable-and-a-byte-in-it.md) | Stands, point 4 included |
| [ADR-0068](../adrs/0068-a-bodys-structures-and-arrays-have-static-storage.md) | The decision stands. A postscript says that what a field holds is inline, where the ADR and its two postscripts put it after the instance's fields |
| [ADR-0076](../adrs/0076-a-restarting-instance-is-copied-from-a-template.md) | The decision stands. A postscript says the offsets are no longer stored again and the limit on a run's size is gone |
| [ADR-0089](../adrs/0089-every-access-through-a-reference-is-checked-when-it-runs.md) | Read for an instance parameter by ADR-0096 |

**New ADRs**: ADR-0095 for
decision 2 and ADR-0096 for decision 3. Decision 1 supersedes nothing and
has none. ADR-0097 records decision 4.
[Pointers and the Bytes of a Value](pointer-memory-model.md) now shows a
reference with 24 bits each for the variable and the address. Its sentence
that a pointer to a field "names a copy that every instance shares" goes
when the backend switches. Decisions 5 and 6 are recorded in this
document.

**Other documents.**
[Bytecode Instruction Set](bytecode-instruction-set.md),
[Bytecode Container Format](bytecode-container-format.md),
[Bytecode Verifier Rules](bytecode-verifier-rules.md),
[Variable Inspection Model](variable-inspection-model.md) §2.4, and
[VAR_IN_OUT Parameters](var-in-out-parameters.md). The Common Mistakes
bullet about the copy in the
[Backend Guide](../steering/backend-guide.md#common-mistakes) is removed, as
the issue asks.

## Sequence of pull requests

Each leaves `main` working. Prefactors change no behaviour, and the tests
that exist pass unchanged.

**Prefactors**

1. **One layout function.** The size of a block's run and the offset of
   each field come from one function of the layout. `held_instances.rs`,
   `layout/field_storage.rs` and `instance_arrays.rs` read it. The numbers
   are today's.
2. **One seam for an instance's fields.** Every place in `body/` that reads
   a block's copy slot, or loads an instance to reach a field, asks one
   module for "this field of the body's instance" and "this field of that
   instance". It emits what is emitted today.
3. **One seam for calls.** `compile_fb_call.rs`, `body/fb_call.rs` and
   `body/method.rs` ask one function for "the instance of this place".

**Core changes**

4. **The VM and the container gain the new form, beside the old.** The
   instance in `Frame`, the instructions of
   [Reaching a place](#reaching-a-place), forms of `FB_CALL` and
   `METHOD_CALL` that copy nothing, the instance held type, the binding
   check and the load-time check of `LOAD_SELF`. The compiler emits none of
   it yet. VM tests build containers by hand.
5. **The backend switches.** The layout of prefactor 1 gives inline
   offsets. The seams of 2 and 3 emit the new instructions. The backend
   builds the object table's entries for the runs that hold instances. The
   modules in [What is deleted](#what-is-deleted-from-compilercodegen) go.
   The debug section follows. The version becomes 8, and the old
   instructions and the copy leave the VM. REQ-LOW-codegen-037 and
   REQ-LOW-codegen-038 get their tests, ADR-0062 becomes `accepted`, and
   the benchmark is added. This is one pull request because a block's
   layout is shared by every body that reaches an instance of it: no body
   can use the new layout while another uses the old.
6. **Calls through a pointer and `THIS`.** The three test files turn.
7. **What else waited:** references and in-out arguments to fields, arrays
   of instances wherever a variable may be, inherited methods with any
   variables. One pull request for each where they are separate in the
   backend.
8. **Cleanup.** The Backend Guide bullet, the postscripts on ADR-0068 and
   ADR-0076, and an issue for anything not delivered.

Pull request 5 is large. The prefactors exist to make most of it deletion.

## Open questions

- What a call costs with the binding check, and whether a call of a
  variable the compiler names needs it. It is made for every call here, as
  [ADR-0005](../adrs/0005-safety-first-design-principle.md) prefers.
- Whether adjacent fields of an instance need an unused address between
  them. The pointer design says two variables always have one, so that the
  address one past the end of a variable is never the start of another.
  Two 8-byte fields of an instance have none here. No check depends on it:
  the two fields have different numbers. It only means a pointer one past
  the end of a field compares equal to a pointer to the next. Keeping the
  rule costs a slot after each field that fills its slots.
- Whether a variable that holds an array, a structure or a string keeps its
  slot once every place is reached by the fold. This design leaves them.
- Whether a program's variables become fields of a run, as the lowered
  program has them. Nothing here needs it.
