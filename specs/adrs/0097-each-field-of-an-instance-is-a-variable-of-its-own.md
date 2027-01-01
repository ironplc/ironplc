# Each Field of an Instance Is a Variable of Its Own

status: proposed
date: 2026-12-30

## Context and Problem Statement

A reference names a variable and an address in it, and arithmetic changes
the address and never the variable
([ADR-0090](0090-a-pointer-names-a-variable-and-a-byte-in-it.md)). Every
access through a reference is checked against the variable the reference
names
([ADR-0089](0089-every-access-through-a-reference-is-checked-when-it-runs.md)).

A function block instance is one run of the data region, and one compiled
body runs for every instance of a block
([ADR-0095](0095-an-instance-is-one-run-and-a-body-receives-a-reference-to-it.md)).
So a body makes the reference to its field `x` from the reference to its
instance, and cannot name an entry of the object table that is particular
to one instance unless the entries of every instance are numbered the same
way.

A run can be large. `axes : ARRAY[1..100] OF FB_Axis` is one run, and so
is an instance with the instances its fields hold.

Which variable does a reference to a field of an instance name?

## Decision Drivers

* **Safety first**
  ([ADR-0005](0005-safety-first-design-principle.md)): the VM does not rely
  on the program or the compiler being right. A wrong pointer stops the
  program; it does not change another variable.
* **Speed and space come after safety.**
* **One body for every instance of a block.**

## Considered Options

* **A — the run.** A reference names the run that holds the instance, and
  the field is found from the address when the reference is followed.
* **B — the field, numbered with 16 bits.** Each field of each instance is
  a variable with a number of its own.
* **C — the field, numbered with 24 bits.** As B, with the variable part of
  a reference widened to 24 bits and the address narrowed to 24.

## Decision Outcome

Chosen option: **C**, decided by the maintainer on 2026-12-30.

1. **Each field of a function block instance is a variable of its own.** So
   is the instance. A reference to a field names that field, and an access
   through it is checked against that field: the address must lie in it,
   and the access must fit it.
2. **The variables of an instance are numbered in a fixed order**: the
   instance, then each field in turn, with the variables of an instance a
   field holds, or of each element of an array of instances, in their place.
   A block that extends another numbers that block's fields first. So the
   number of a field is the number of its instance plus a constant of the
   block's type, and a body makes the reference to its field by adding
   constants to the variable and to the address of the reference it was
   given.
3. **A reference has 24 bits for the variable and 24 for the address.** The
   call keeps 16.

```
 63            48 47                    24 23                     0
+----------------+------------------------+------------------------+
|      call      |        variable        |     24-bit address     |
+----------------+------------------------+------------------------+
```

4. **The object table stores nothing for each field of each instance.** It
   has one entry for each run, and the VM finds a field from its number by
   arithmetic on the record of the run's type.

[Function Block Fields in Place](../design/function-block-fields-in-place.md#the-object-table)
holds the numbering.

### Consequences

* Good, because a pointer that arithmetic has moved onto another field of
  the same instance, of a nested instance or of another element of an array
  of instances traps when it is followed. Under option A it would be
  followed if the access fit.
* Good, because a reference the compiler made wrongly traps unless its
  address lies in the field its number names, so the check has two things
  that must agree.
* Good, because
  [Pointers and the Bytes of a Value](../design/pointer-memory-model.md)
  already says a field of a function block is a variable of its own.
* Bad, because the data region is limited to 16 MB. A larger one is refused
  when the program is compiled (P9997).
* Bad, because a program is limited to about 16 million variables that a
  reference can name, counting every field of every instance.
* Bad, because every backend must number the variables of an instance the
  same way.
* Neutral, because a pointer may still move between the elements and fields
  of one array or structure, which ADR-0090 makes one variable.
* Neutral, because an access through a reference costs about the same: the
  VM walks the record of the run by number where option A walks it by
  address.

### Confirmation

* VM tests follow a reference whose address was moved onto a sibling field,
  onto a field of a nested instance and onto a field of another element of
  an array of instances, and expect a trap for each.
* A VM test follows a reference whose number and address name different
  fields, and expects a trap.
* A compile test of a program whose data region passes 16 MB expects P9997.

## Pros and Cons of the Options

### A — the run

* Good, because a body adds only an offset, and the numbers never run out.
* Bad, because a wrong pointer that lands in another field of the same run
  is followed when the access fits, and nothing reports it.

### B — the field, numbered with 16 bits

* Good, because it is as safe as C and leaves the address 32 bits.
* Bad, because a program with more than 65,536 such variables is refused:
  10,000 instances of a block with seven fields pass it.

### C — the field, numbered with 24 bits (chosen)

* Good, because the limit on variables is one no program is likely to
  reach.
* Bad, because of the limit on the data region.

## More Information

ADR-0090's point 1 gives the address 32 bits. This decision changes that
width and nothing else of ADR-0090, which has a postscript saying so.

The pointer design says two variables always have an unused address between
them. Whether that holds between adjacent fields of one instance is an open
question of the design. No check depends on it.
