# A Force Is Applied at the Start and End of Each Scan

status: proposed
date: 2026-12-26

## Context and Problem Statement

Forcing a variable in the debugger holds it at a value from scan to scan until
it is released ([Writing and Forcing Variables](../design/variable-forcing.md)).
The program can assign to a forced variable while a scan runs. What does it
read after that, and how firmly is the value held?

With `hugo` forced to 42, what is `frauke` after this scan?

```iecst
hugo   := hugo + 1;
frauke := hugo;
```

## Decision Drivers

- A person who learned forcing in CODESYS or TwinCAT finds the same behavior.
  What IronPLC does follows a real target
  ([ADR-0036](0036-no-ironplc-dialect.md)).
- A production scan pays nothing for forcing.
- The guarantee holds for every way a program can assign to a variable.
- It extends to inputs and outputs once the process image exists.

## Considered Options

- Apply forces at the start and end of each scan.
- Enforce forces on every store.
- Apply forces at the start of each scan only.

## Decision Outcome

Chosen option: **apply forces at the start and end of each scan**. In the
example `frauke` is 43, and `hugo` is 42 when the scan ends. It is what
CODESYS and TwinCAT document, it needs no change to the VM, and it holds
however the program assigns, because it does not depend on seeing the
assignment. Decided by the project maintainer.

### Consequences

- Good, because the debugger writes forces between scans through the variable
  access API, so neither the production path nor the debug dispatch loop
  changes.
- Good, because a variable the program only reads is held throughout the scan,
  the case of an input.
- Bad, because the value of a variable the program computes is held only at
  the scan's edges. Other variables computed from it in the same scan can show
  results that seem to contradict the force. The Variables view shows both
  values when they differ.

### Confirmation

Conformance tests for REQ-VF-vm-cli-001 to REQ-VF-vm-cli-005 of
[Writing and Forcing Variables](../design/variable-forcing.md).

## Pros and Cons of the Options

### Apply forces at the start and end of each scan

CODESYS
([forcing](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_forcing_values.html))
and TwinCAT
([forcing](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2527602315.html))
both give the order: read inputs, force, run the program, force, write
outputs. Both say the program can change a forced variable within the cycle.

- Good, because it matches both tools.
- Good, because the write before outputs leave means a forced output is what
  leaves the controller.
- Bad, because the program can read a value other than the forced one.

### Enforce forces on every store

The program would always read 42.

- Good, because the value is held everywhere, which is the simplest thing to
  explain.
- Bad, because neither CODESYS nor TwinCAT documents a force that works so.
- Bad, because the VM would have to check every instruction that can change a
  variable: stores to slots, through references, to strings, to array
  elements, and the copies a function block call makes. The `DebugHook` trait
  only observes, so it would have to gain access to the VM's state. The check
  could stay out of the production path.
- Bad, because checking stores is not enough. For a store followed by a load
  of the same variable, the compiler keeps the value on the operand stack and
  drops the load, so the program would not read the forced value back. A
  debug build would have to compile without that optimization.

### Apply forces at the start of each scan only

- Good, because it is one write per scan.
- Bad, because a scan ends with the program's value in a forced variable, so
  the debugger would show 43 for a variable forced to 42 between scans.
- Bad, because the program's value, not the forced one, would reach an output.
