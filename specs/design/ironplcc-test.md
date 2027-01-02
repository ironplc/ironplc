# Design: The Test Command

status: proposed
date: 2027-01-02

## Overview

`ironplcc test` finds the tests in a project, runs them, and exits with the
result. The tests are those the project already has, in the format of the tool
they were written for, unchanged
([ADR-0098](../adrs/0098-each-vendors-tests-run-as-written.md)).

```text
$ ironplcc test counter.st test_counter.st
test_counter.st
  PASS  increments on each call
  FAIL  reset clears count
        test_counter.st:15: ASSERT_EQ(c.count, 0): 3 is not 0

1 passed, 1 failed
$ echo $?
1
```

### Terms

- **Test format**: how one toolchain writes tests, and how IronPLC finds, runs
  and reads them. This document specifies two: [STruC++](#struc-tests) and
  [TcUnit](#tcunit-tests).
- **Test run**: one program that the VM runs to get results. It gives one test's
  result or several, as its format says.

### What other runners do

| Runner | Knows each test | A test fails when | Exit status is the result |
|---|---|---|---|
| [STruC++](https://github.com/Autonomy-Logic/STruCpp/blob/development/docs/TESTING.md) | Yes, `TEST` blocks | an assertion fails | Yes |
| [Node](https://nodejs.org/api/test.html) | Yes | its function throws | Yes |
| [CODESYS Test Manager](https://content.helpme-codesys.com/en/CODESYS%20Test%20Manager/_tm_command_line_noui.html) | Yes, test tables and POUs | a test step fails | Yes, 23 |
| [TcUnit](https://github.com/tcunit/TcUnit/blob/master/docs/introduction-user-guide.md) | Inside the program only | an assertion fails | No runner of its own |

In each that has a runner, the result is data the runner holds, and text is for
people. This design does the same.

### Building On

- [TwinCAT Project Discovery](twincat-project-discovery.md): what a path means.
- [ADR-0095](../adrs/0095-a-projects-options-are-in-a-file-every-tool-reads.md):
  a project's options come from its file or its type.
- [Advancing the VM to a Host-Given Time](vm-advance-to.md) and
  [VM Fuel](vm-instruction-budget.md).
- [Value-Level Variable Access](vm-variable-access.md): reading results.

> **Requirement markers.** `REQ-TC-*` (**T**est **C**ommand). The crate slugs
> are proposals. Each crate lists this document in its `build.rs` in the change
> that implements its requirements.

## Goals

- `ironplcc test <PATH>` is enough for a project whose tests IronPLC knows.
- The exit status is the result.
- Tests run with no PLC, no license and no waiting, and give the same result each
  time on every computer.
- Nothing the formats share depends on one of them.

## Non-Goals

- A test format of IronPLC's own.
- Tests against hardware or other devices.
- In the first version: mocks, coverage, running tests in parallel, and a VS Code
  Test Explorer.

## The Command

```text
ironplcc test [OPTIONS] [PATHS]...
```

- **REQ-TC-cli-001** The paths and the options that decide what a program means
  are those of `ironplcc compile`, with the same meaning.
- **REQ-TC-cli-002** No option is required to run a project's tests, except where
  the project itself does not say something a run needs (REQ-TC-cli-021).

| Option | Meaning |
|---|---|
| `--timeout <DURATION>` | The simulated time a test run may take. Default `10m` |
| `--freewheeling-interval <DURATION>` | The time between scans of a task that declares no interval |
| `--fuel-per-scan <COUNT>` | The jumps and calls one scan may make. Default 100000000 |

### Steps

1. **Discover the project**, as `check` and `compile` do.
2. **Find the tests.** Each format looks at the project and gives its test runs.
3. **Compile and run** each test run on its own.
4. **Report** every result, then the totals, and exit.

- **REQ-TC-cli-003** Every format looks at every project. A project with tests in
  two formats runs both.
- **REQ-TC-cli-004** Test runs are independent. Each starts with a new VM, so no
  variable, global or time carries over from one to the next, and one that traps
  or does not compile does not stop the others.

Each test run is a container of its own, with one program instance. The limit of
one `PROGRAM` in a container
([issue 1613](https://github.com/ironplc/ironplc/issues/1613)) therefore does not
limit how many tests a project has.

### Exit status

- **REQ-TC-cli-010** The exit status is:

  | Status | Meaning |
  |--------|---------|
  | 0 | At least one test ran, and none failed |
  | 1 | A test failed, or the command could not get a result: the project does not compile, a run trapped or timed out, or no test was found |
  | 2 | An option is missing or not valid, or the output cannot be written |

- **REQ-TC-cli-011** A project in which no format finds a test exits 1, and the
  message names the formats it looked for. A wrong path must not look like a pass
  in CI.
- **REQ-TC-cli-012** A skipped test does not fail the command. When every test is
  skipped, none ran, and the status is 1.

### Time

- **REQ-TC-cli-020** Time is simulated. The command never waits for it, and
  nothing in a run reads the computer's clock.
- **REQ-TC-cli-021** A run whose task declares no interval needs
  `--freewheeling-interval` (decision D9).
- **REQ-TC-cli-022** A run that has not finished when `--timeout` of simulated
  time has passed fails. The results it gave before that are reported.
- **REQ-TC-cli-023** A scan that spends its fuel fails its run (decision D10).
  Simulated time stands still during a scan, so the timeout cannot end an endless
  loop.

### Results

Every format gives the same data, and the output is made from that alone:

| Field | Holds |
|---|---|
| Group | What holds the test: a file, or a suite |
| Name | The test's name as its author wrote it |
| Outcome | Passed, failed or skipped |
| Failures | For each: the message, and the expected and actual values and source position where the format gives them |
| Duration | Simulated time, where the format gives it |

- **REQ-TC-cli-030** Each test is one line with its outcome and name, under its
  group. The lines of its failures follow it.
- **REQ-TC-cli-031** The last line gives how many tests passed, failed and were
  skipped.
- **REQ-TC-cli-032** A run that gave no result is reported as a failure that says
  why: its problems for one that does not compile, the V-code and position for a
  trap, or the timeout.
- **REQ-TC-cli-033** Results are in the order the formats give them, which is the
  same each time.

What a program logs is not a result. Showing it is not part of this design.

## Test Formats

A format answers three questions, and the command asks nothing else of it:

1. **Find.** Which test runs does this project have?
2. **Run.** What does a run need from its host while it runs, and when is it done?
3. **Read.** What are the results?

A new format is a new answer to these. It changes neither the command line nor
the output.

| Project | Format | Status |
|---|---|---|
| Loose `.st` files | STruC++ | This design, first |
| TwinCAT | TcUnit | This design, second. Waits for TcUnit to compile |
| CODESYS | CoUnit, a fork of TcUnit | Later. IronPLC does not read CODESYS projects |
| Siemens AX | AxUnit, `{Test}` methods | Later. IronPLC reads neither the project nor its language |
| Beremiz | None known | "No test found" |

## STruC++ Tests

[STruC++](https://github.com/Autonomy-Logic/STruCpp) is the OpenPLC project's
Structured Text compiler. Its tests are Structured Text, and nothing in them
belongs to a PLC vendor. It is the first format because nothing else has to be
built before it, and because starting with a format that is not TwinCAT's keeps
the shared parts neutral.

```text
SETUP
  VAR c : Counter; END_VAR
  c(reset := TRUE);
END_SETUP

TEST "increments on each call"
  c(reset := FALSE);
  ASSERT_EQ(c.count, 1);
END_TEST
```

**The guide is the only input.** What follows is from STruC++'s public testing
guide. IronPLC's implementation is written from that and from what the tool does
when it is run, never from its source.

### Test files

- **REQ-TC-sources-001** A Structured Text file whose first declaration is
  `TEST`, `SETUP` or `TEARDOWN` is a STruC++ test file.
- **REQ-TC-parser-001** A test file holds at most one `SETUP`, at most one
  `TEARDOWN`, and one or more `TEST` blocks, each closed by its `END_` keyword.
  `SETUP` and `TEST` may start with `VAR` sections.
- **REQ-TC-parser-002** The words of the test format are keywords in a test file
  only. In any other file they are names, as they are today.

A test file is a **source format**, like a `.TcPOU` file, and not an extension of
a dialect: no option turns it on. No program IronPLC accepts today starts with
one of these words, so none changes meaning. The statements in it are in the
project's dialect.

- **REQ-TC-cli-040** `check` checks test files, and `compile` leaves them out of
  the container.

### Running a test

- **REQ-TC-cli-041** Each `TEST` is one test run. It executes the file's `SETUP`,
  the `TEST` and then the file's `TEARDOWN`, once.
- **REQ-TC-cli-042** The variables of `SETUP` are visible in every block of the
  file. Each test starts with new ones.
- **REQ-TC-cli-043** The project's `PROGRAM`s do not run. A test calls functions
  and function blocks of the project.

### Assertions

- **REQ-TC-analyzer-001** The assertions are `ASSERT_EQ`, `ASSERT_NEQ`,
  `ASSERT_TRUE`, `ASSERT_FALSE`, `ASSERT_GT`, `ASSERT_LT`, `ASSERT_GE`,
  `ASSERT_LE` and `ASSERT_NEAR`, each with an optional message last.
- **REQ-TC-analyzer-002** The values an assertion compares follow the rules of the
  matching operator, such as `=` for `ASSERT_EQ`.
- **REQ-TC-lowering-001** A failed assertion ends its test: no later statement of
  the `TEST` runs.
- **REQ-TC-cli-044** A failed assertion is reported with its source position, its
  text, the values it compared and its message.

A test program stores what each assertion compared in hidden variables of the
values' own types, and the number of the assertion that failed. The command reads
them after the run through `ironplc-vm-variables`, which already shows a value of
every type. The VM needs no new operation (decision D11).

### Time in a test

`ADVANCE_TIME(ns)` moves the time that timers see, between two statements of a
test.

- **REQ-TC-cli-045** After `ADVANCE_TIME(n)`, the rest of the test runs at a time
  `n` nanoseconds later. Time does not move in any other way during a test.

The VM gives a scan one time. It can, however, pause before an instruction and
resume the scan at a later time: `run_round_debug`, which the debugger uses, takes
the time at each call. This was tried on 2027-01-02. A program that calls one
`TON` twice in a scan was paused before the second call. Resumed 100 ms later,
the `TON` with `PT := T#100ms` ended; 99 ms later, it did not. The command
pauses at each `ADVANCE_TIME` and resumes at the new time, with no change to the
VM.

Two limits follow. The VM counts whole microseconds, so a smaller step has no
effect. And the uptime variables a program can read (`__SYSTEM_UP_TIME`) are set
only at the start of a scan, so they do not move with `ADVANCE_TIME`.

### Mocks

`MOCK`, `MOCK_FUNCTION`, `MOCK_VERIFY_CALLED` and `MOCK_VERIFY_CALL_COUNT` are not
in the first version.

- **REQ-TC-analyzer-003** A test that uses a mock is reported as not implemented
  and fails. The file's other tests run.

### To confirm with the tool

The guide does not say these. Each is to be settled by running STruC++, before
the change that depends on it:

| Question | What this design assumes |
|---|---|
| Do `SETUP`'s variables start new for each test? | Yes (REQ-TC-cli-042) |
| Does `TEARDOWN` run after a failed assertion? | Yes |
| Does a test start at time zero, whatever earlier tests advanced? | Yes |
| May a test file also declare POUs? | No |
| Is `ASSERT_NEAR`'s tolerance inclusive, and absolute? | Both |
| Can a test reach a project's global variables? | Yes, as a function block would |

## TcUnit Tests

[Using TcUnit with IronPLC](tcunit-support.md) describes TcUnit and what it needs
from IronPLC. This section covers how the command finds, runs and reads its
tests. It cannot be built until TcUnit 1.3.1 compiles.

### Finding

- **REQ-TC-project-001** A TwinCAT PLC project is a test project when one of its
  own function blocks extends `TcUnit.FB_TestSuite`, directly or through others.
  Each is one test run.
- **REQ-TC-project-002** A test run compiles the test project and the projects it
  references, and no other project of the solution.

So `ironplcc test MySolution path/to/TcUnit` runs every test project of a
solution and does not run the application's programs.

### Running

- **REQ-TC-cli-050** The project's own program runs under its own task, as in
  TwinCAT. The command does not call a suite itself.

Which suites run, in which order, and across how many scans are TcUnit's to
decide. This is what makes a test give the result it gives in TwinCAT.

### Reading

TcUnit can write an XML report once every suite has finished. It names each test,
says whether it passed, failed or was skipped, and gives the message of a failure.
It is the one output of TcUnit that is both documented and complete.

- **REQ-TC-cli-051** The command turns the report on for the run, by giving
  TcUnit's library parameter `xUnitEnablePublish` the value `TRUE`. The project
  and TcUnit's source do not change.
- **REQ-TC-cli-052** The report goes to the command and never to a disk. Any other
  file operation of the program fails.
- **REQ-TC-cli-053** The run is done when the program closes the report.
- **REQ-TC-cli-054** Results come from the report's `testcase` elements. Its
  totals are not used: TcUnit's `tests` attribute counts only the tests that
  passed.
- **REQ-TC-cli-055** A suite that the project declares and the report does not hold
  is named in the output as not run. It does not fail the command, because TwinCAT
  does not run it either.

The log is not read.

### What is not proven

- How the report gets from the program to the command. TcUnit writes it through
  `SysFile`, which IronPLC does not have. The pause that `ADVANCE_TIME` uses is
  the first candidate: pause at the call, read its arguments, and resume.
- Giving a library parameter a value. IronPLC reads none today.

## Delivery

Each step is one or more pull requests, and each leaves a command that tells the
truth about what it ran.

1. **The command and STruC++ tests**, without `ADVANCE_TIME`. A test that uses it
   is reported as not implemented and fails.
2. **`ADVANCE_TIME`.**
3. **TcUnit**, when it compiles: library parameters, `SysFile`, then the format.
4. **Mocks.**

Later, in no order: a JUnit file made from the results (`--report`), choosing
tests by name, a test tool in the MCP server, and CODESYS and Siemens AX.

Pull request #3147 is replaced. Its simulated-time run, fuel limit, duration
parsing and option checks are used again. Its message buffer, the change to
`Tc2_System` and the documentation that tells users to search the log are
dropped.

The website's pages on testing are about the command. What is particular to a
vendor goes in that vendor's pages.

## Alternatives Considered

- **Run a program for a time and leave the result to its log.** See ADR-0098.
- **Call TcUnit's suites directly**, one run for each. It would isolate them, but
  TcUnit's runner decides when a suite is finished, and a test would not run as it
  does in TwinCAT.
- **Read TcUnit's variables** for its results. Needs neither `SysFile` nor a
  library parameter, but the variables are internal to TcUnit and can change in
  any release.
- **An `--allow-*` option for `TEST` blocks.** The user would have to know about it
  to run tests the command can recognize by itself.
- **Exit 0 when there are no tests.** Kinder to a project that has none yet, but a
  wrong path in CI would pass for ever.
