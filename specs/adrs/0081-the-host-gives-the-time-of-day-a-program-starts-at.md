# The Host Gives the Time of Day a Program Starts At

status: accepted
date: 2026-12-25

## Context and Problem Statement

RuSTy documents its function `TIME()` as the time since midnight
([time-function.md](../design/library-interfaces/time-function.md)). To
provide it, a program needs the time of day. The VM knows only the uptime the
host passes with each scan: it reads no clock of the operating system
([ADR-0010](0010-no-std-vm-for-embedded-targets.md)), and several hosts
simulate time, so that a run gives the same result every time. How does a
program get the time of day?

## Decision Drivers

- Same program, same inputs and same times give the same result.
- Every read in one scan gives one value, as for an input.
- Hosts that do not care about the time of day need no change.
- The mechanism matches the uptime's
  ([ADR-0030](0030-dual-uptime-system-variables.md)).

## Considered Options

- The host sets the time of day at uptime zero once, and the VM adds the
  scan's uptime.
- The host passes the time of day with every scan, beside the uptime.
- The VM reads a wall clock through a trait, as it reads the clock that times
  tasks.
- `TIME()` returns the uptime under `rusty` too.

## Decision Outcome

Chosen option: the host sets the time of day at uptime zero, with
`VmRunning::set_start_time_of_day`. Before each scan the VM writes that time
plus the uptime, modulo 24 hours, to the global `__SYSTEM_TIME_OF_DAY`, of type
`TIME_OF_DAY`. Until a host sets it, it is midnight.

The global is declared by `--allow-system-time-of-day-global`, which the
`rusty` dialect turns on, and by a base set whose sources read it. The `rusty`
base set's `TIME()` is written on it.

The time of day is UTC. RuSTy's manual names no time zone for `TIME()`, and
counts its dates and times from 1970-01-01 UTC. A local time needs a time zone
database and jumps twice a year where clocks change.

### Consequences

- Good, because a host that simulates time stays deterministic without a
  change: it starts at midnight.
- Good, because the time of day and the uptime advance together, so an
  interval measured with either is the same, except across midnight.
- Bad, because a program that runs while the computer's clock is adjusted
  keeps the old time of day until it restarts.
- Bad, because an interval across midnight measured with RuSTy's `TIME()` is a
  day short. That is what a time since midnight gives.

### Confirmation

REQ-CF-container-007 pins the header flag, REQ-EM-lowering-041 the global's
place, and REQ-BSD-codegen-007 what `TIME()` returns.

## Pros and Cons of the Options

### The host passes the time of day with every scan

- Good, because an adjustment of the computer's clock is seen at once.
- Bad, because every host and every call that runs a scan changes, and
  `advance_to`, which runs many scans in one call, would need a function from
  a time to a time of day.

### The VM reads a wall clock through a trait

- Bad, because hosts that simulate time would each supply a fake one, and one
  that supplied a real one by mistake would lose its determinism.

### `TIME()` returns the uptime under `rusty`

- Good, because it needs no time of day.
- Bad, because it is not what RuSTy documents
  ([ADR-0036](0036-no-ironplc-dialect.md)).
