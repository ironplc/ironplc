# Each Vendor's Tests Run as Written

status: proposed
date: 2027-01-02

## Context and Problem Statement

IronPLC compiles code written in another vendor's tool with no change to it
(*The Portability Promise* in
[Compatibility Libraries](../design/compatibility-libraries.md)). Projects also
hold tests, and no standard says how an IEC 61131-3 test is written: each
toolchain has its own way, or a framework its users adopted.

`ironplcc test` has to say whether a project's tests passed. What is a test to
it, and how does it learn the result?

The first answer, decided on 2026-12-05 as D2 of
[Using TcUnit with IronPLC](../design/tcunit-support.md), was a command that
knows no framework: it runs a program for a given time and prints what the
program logs. A failed test then exits 0, and the caller has to search the log.
The maintainer rejected that in review of pull request #3147.

## Decision Drivers

* Tests written for a vendor's tool run in IronPLC with no change
* The exit status is the result of the tests, as in other test runners
* No vendor is the general case
* IronPLC defines no language of its own ([ADR-0036](0036-no-ironplc-dialect.md))

## Considered Options

* **A** — Run the formats that real toolchains have. IronPLC knows each one, and
  all of them give the same kind of result
* **B** — Know no framework: run a program and print what it logs
* **C** — Know no framework, and read a JUnit report that the program writes
* **D** — A test format of IronPLC's own

## Decision Outcome

Chosen option: **A**, decided by the maintainer on 2027-01-02.

* `ironplcc test` discovers the project, finds the tests in it, runs them, and
  exits with their result.
* What is specific to a toolchain is how its tests are found, run and read: a
  **test format**. The command line, the output and the exit status are the same
  for every format, and name none.
* IronPLC accepts a test format only when a real tool does.

This reverses D2. [The Test Command](../design/ironplcc-test.md) is the design.

### Consequences

* Good, because a project's tests need no change, no option and no script
* Good, because CI and a coding agent need only the exit status
* Good, because a second format adds no second command or kind of output
* Bad, because IronPLC follows each format: a new release of a framework can need
  a change in IronPLC
* Bad, because a project whose toolchain has no test format has no tests to run

### Confirmation

Each `REQ-TC-*` requirement of the design has a conformance test. A test that
runs the shared behavior against two formats confirms that it depends on
neither.

## Pros and Cons of the Options

### B — Print what the program logs

* Good, because it works for any program
* Bad, because the exit status says nothing about the tests
* Bad, because the log is each vendor's own. TcUnit writes its summary at error
  severity when every test passes, so even the severity does not tell

### C — Read a report the program writes

* Good, because the report is a format CI systems know
* Bad, because the user has to turn it on, name it and give it a place
* Bad, because only a framework that writes one works

### D — A format of IronPLC's own

* Good, because it could suit every project
* Bad, because such a test runs nowhere else, which ADR-0036 rules out
