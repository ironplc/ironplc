# A Library Keeps Log Messages in the Program's Memory

status: accepted
date: 2027-01-01

## Context and Problem Statement

`ironplcc test` prints the messages a program logs, such as those of TwinCAT's
`ADSLOGSTR`. The program runs in the VM, and the command is the VM's host. How
does a message get from a library function's body to the host?

[Using TcUnit with IronPLC](../design/tcunit-support.md) expected a
`__`-prefixed compiler intrinsic that the host supplies
([ADR-0042](0042-library-functions-over-compiler-intrinsics.md)). The VM has no
way to call its host during a scan, so that needs a new operation in the VM.

## Decision Drivers

* The VM crate runs on embedded targets and in production, and a test command
  is no reason to change it
* `ironplcvm` runs an `.iplc` file built by another release of the compiler
* A message is never lost without a word
* A future WebAssembly backend offers the same command

## Considered Options

* A log operation in the VM, with an optional receiver that the host passes as
  it passes the clock
* A buffer in the program's memory, which the library's function writes and the
  host reads between scans

## Decision Outcome

Chosen option: "A buffer in the program's memory". Garret Fick decided on
2027-01-01 that the VM crate stays as it is.

The library declares the buffer as global variables and its function writes to
it in Structured Text. [The Test Command](../design/ironplcc-test.md), *The
Message Buffer*, defines the variables.

### Consequences

* Good, because neither the VM, the container format nor the compiler changes.
  An `.iplc` file that logs runs on every `ironplcvm` of its format version
* Good, because the function's body is Structured Text, which ADR-0042 prefers
* Good, because a WebAssembly backend needs nothing new: its host reads the
  same variables
* Bad, because the buffer has a fixed size. A scan that logs more than 128
  messages loses the oldest, and the command says how many
* Bad, because every program that references the library carries the buffer,
  about 67 KB, and the variables show where a tool lists the globals
* Bad, because a host sees a message only after the scan that logged it

### Confirmation

The conformance tests of `ironplcc-test.md` (`REQ-TC-*`) run programs that log
in order, in a scan that traps, and more than the buffer holds.

## Pros and Cons of the Options

### A log operation in the VM

* Good, because a message reaches the host at once, and none is lost
* Good, because a program that does not log carries nothing
* Bad, because the VM gains an operation that is there for one host
* Bad, because an `.iplc` file that logs stops with an unknown-function trap on
  an older `ironplcvm`

## More Information

ADR-0042 still decides which mechanism a library function uses. Logging turned
out to be expressible in Structured Text, so its rule 2 applies and not its
rule 3.
