# Design: The Test Command

status: implemented
date: 2027-01-01

## Overview

`ironplcc test` compiles a program and runs it on simulated time, prints what
the program logs, and says how the run ended. It is for a person, a CI job or a
coding agent that works from a terminal.

[Using TcUnit with IronPLC](tcunit-support.md) defines the experience and holds
the decisions behind it (D2, D3 and D8). This document designs the first pass:
what the command does today. The report of test results, and an exit status
that reflects them, are that document's second pass and are not built.

**A failed test does not change the exit status.** The command knows no test
framework, so it cannot tell that a test failed. The help text and the
documentation say so.

The requirements are owned by the CLI crate (`REQ-TC-cli-*`; `TC` is **T**est
**C**ommand) and by the `codegen` crate, whose end-to-end tests run the
library's function with no host reading its messages (`REQ-TC-codegen-*`).

### Building On

- [Advancing the VM to a Host-Given Time](vm-advance-to.md): the time line.
- [VM Fuel](vm-instruction-budget.md): the limit on a scan.
- [Value-Level Variable Access](vm-variable-access.md): reading the messages.
- [ADR-0098](../adrs/0098-a-library-keeps-log-messages-in-the-programs-memory.md):
  why the messages are in the program's memory.

## The Command Line

```text
ironplcc test [OPTIONS] <FILES>... --duration <DURATION>
```

- **REQ-TC-cli-001** `ironplcc test` takes the paths, compiler options,
  `--library` and `--ignore-library` of `ironplcc compile`, with the same
  meaning.
- **REQ-TC-cli-002** `--duration`, the simulated time to run for, is required.
- **REQ-TC-cli-003** A duration is one or more whole numbers, each followed by
  a unit: `us`, `ms`, `s`, `m` or `h`, such as `1m30s`. Any other text, and a
  duration of zero, is refused.

## What Runs

The command compiles the project as `ironplcc compile` does and runs the
container in the VM, in the same process. It writes no file.

- **REQ-TC-cli-004** A project that does not compile is reported as
  `ironplcc compile` reports it, and nothing runs.
- **REQ-TC-cli-005** A project with more than one `PROGRAM` is reported as
  P9999 and nothing runs.

A container holds one program instance
([issue 1613](https://github.com/ironplc/ironplc/issues/1613)). The compiler
reports a second `PROGRAM` whether or not a task runs it, so the command never
runs some of a project's programs and leaves out the others. A project with
several test programs runs them one at a time, by naming different files.

## Time

- **REQ-TC-cli-010** Time is simulated. Each scan's time is the time its task
  is due, and the command never waits. Nothing in the run reads the computer's
  clock, so two runs of the same program print the same output.
- **REQ-TC-cli-011** A task runs at each multiple of its interval from 0 up to,
  and not including, the duration.
- **REQ-TC-cli-012** A program with a task that has no interval is refused
  unless `--freewheeling-interval` gives one. The error names the task, when it
  has a name, and the option.
- **REQ-TC-cli-013** `--freewheeling-interval` is the interval of each task
  that has none. A task with an interval keeps it.

A task with no interval runs as often as the hardware allows, so its rate is
not in the program. The command asks for it instead of choosing one, because
the result of a test that uses a timer depends on it. This is the rule of the
MCP server's `run` tool (REQ-TOL-mcp-049). A program with no `CONFIGURATION`
has such a task.

Two things follow from never reading the computer's clock:

- The task watchdog, which compares wall time, does not act in a test run. Fuel
  limits a scan instead.
- The time of day a program reads (`__SYSTEM_TIME_OF_DAY`) starts at midnight.

## Messages

- **REQ-TC-cli-020** Each message the program logs is one line on standard
  output: its severity in brackets, a space, and its text.
- **REQ-TC-cli-021** Messages are printed in the order the program logged them,
  after the scan that logged them. Those of a scan that trapped are printed
  too.
- **REQ-TC-cli-022** A control character in a message, other than a tab, is
  printed as an escape (`\n`), so that a message stays on one line.
- **REQ-TC-cli-023** When one scan logs more messages than the buffer holds,
  the latest ones are printed, after a line that says how many were lost.

### The Message Buffer

The VM has no operation that logs. A library function that logs writes to a
buffer in the program's own memory, and the command reads it after
initialization and after each scan (ADR-0098). The buffer is four global
variables, which the library declares:

| Variable | Type | Holds |
|---|---|---|
| `__LOG_COUNT` | `UDINT` | How many messages were logged, modulo 2^32 |
| `__LOG_SEVERITY` | `ARRAY[0..127] OF STRING[7]` | `error`, `warning`, `hint` or `log` |
| `__LOG_TEXT` | `ARRAY[0..127] OF STRING[255]` | The message |
| `__LOG_ARGUMENT` | `ARRAY[0..127] OF STRING[255]` | What replaces the first `%s` in the message |

Message *n*, counting from 0, is at index *n* modulo 128. The function raises
the count last. The buffer is a ring, so a host that never reads it needs to do
nothing: the function overwrites the oldest message and the program runs on.

Nothing in the buffer names a vendor. The severity is a word, so a vendor's
message types stay in that vendor's library.

The command puts the argument in the message, not the library. Doing so in
Structured Text needs `FIND` and `REPLACE`, and a program compiled with the
`twincat` profile has those only when it references `Tc2_Standard`. A program
that references `Tc2_System` alone has to compile.

`Tc2_System` declares the buffer and its `ADSLOGSTR` writes to it:

- **REQ-TC-cli-024** `ADSLOGSTR` stores the severity of its message type:
  `error`, else `warning`, else `hint`, when `msgCtrlMask` has that type's bit,
  and `log` when it has none of them.
- **REQ-TC-codegen-001** `ADSLOGSTR` called more often than the buffer holds
  messages, with no host reading it, returns 0 and keeps the latest messages.

Costs, accepted with ADR-0098:

- Every program that references `Tc2_System` carries about 67 KB for the
  buffer, whether or not it logs.
- The four variables appear where a tool lists a program's globals, such as
  `ironplcvm run --dump-vars`.

## End

- **REQ-TC-cli-030** The run ends when the duration has passed or when the
  program traps.
- **REQ-TC-cli-031** After the messages, the last line on standard output says
  how the run ended and how much simulated time passed. For a trap it also
  gives the trap's V-code and the task.
- **REQ-TC-cli-032** The exit status is 0 when the program ran for the whole
  duration, 1 when it did not compile or it trapped, and 2 when the output
  cannot be written or an option is missing or not valid, which includes a
  program that needs `--freewheeling-interval` without it. A source file that
  cannot be read is a problem the compiler reports, so its status is 1, as for
  `ironplcc compile`.

### A Scan That Never Finishes

Simulated time does not advance during a scan, so the duration cannot end an
endless loop.

- **REQ-TC-cli-040** Initialization and each scan get fuel of their own:
  100,000,000 taken jumps and calls, or what `--fuel-per-scan` gives. One that
  needs more ends the run as the trap V4010.

Fuel counts the program's own jumps and calls, so the run ends at the same
point on every computer. Spending the default takes a few seconds. The closing
line of such a run names `--fuel-per-scan`.

## Storage

No library declares a file function, so a program that uses one does not
compile. What `tcunit-support.md` says the first pass does with a file
operation applies once `SysFile` exists.

## Decisions

Decided by Garret Fick on 2027-01-01:

- A task with no interval needs an option, and there is no default.
- Fuel limits each scan by default.
- The VM crate does not change, so messages are in the program's memory
  (ADR-0098).
- The second pass is not built yet.
