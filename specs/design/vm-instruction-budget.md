# Design: VM Fuel (Instruction Budget)

status: implemented
date: 2026-12-16

## Overview

The VM's only execution limit today is the task watchdog. It measures wall
time through the `Clock` the host passes to `run_round`
([Runtime Execution Model](runtime-execution-model.md), `vm/src/clock.rs`), so
whether a program trips it depends on the machine: a scan that fits on a
laptop can overrun on a loaded CI runner. That undercuts the promise IronPLC
makes to anyone testing with it, that the same inputs at the same times give
the same run on every machine (Design Goal 1 of the runtime execution model).

This design adds a second, independent limit: **fuel**, a count the host sets
and the program spends as it runs. It is off unless the host turns it on.
While it is on, every jump the program takes and every call it makes spends
one unit, and when none is left the VM stops with a trap of its own. The count
depends only on the program and its inputs, never on how fast the machine is,
so the same run stops at the same point everywhere.

The hosts that need a bound of this kind, and what each bounds:

| Host | What it bounds | Today |
|------|----------------|-------|
| MCP `run` tool | A whole invocation: `max_fuel` (REQ-ARC-mcp-030, REQ-ARC-mcp-033 in [MCP Server](mcp-server.md)) | Approximated between rounds from `InstructionProfile::total()`, which needs the `profiling` feature and cannot stop a round that never ends |
| OIP controller modules | One scan | The host abandons a scan after 2 s of wall time |
| Playground | One step | An endless loop freezes the browser tab |

The watchdog is unchanged by this design (§5).

### Scope

In scope: what spends fuel, what it applies to, how a host sets, tops up and
reads it, the trap that ends a run that spends it, and its cost on the
dispatch loop.

Not in scope: moving any host onto fuel. Each host adopts it in its own
change, and chooses its own limits.

## 1. What fuel applies to

Fuel is **one running total that the host owns and tops up**. The VM never
resets or refills it: it only spends it. Everything executed through the VM's
dispatch loop spends from the same total, whichever round, task, program
instance or entry point (`start`, `run_round`, `advance_to`, `run_task`,
`run_round_debug`) executes it.

A host turns that one shape into the bound it needs by choosing when to set
the total:

| Bound | The host |
|-------|----------|
| A whole run (MCP's `max_fuel`) | sets the fuel once, before the first round |
| Each scan (OIP) | sets the fuel before each `run_round` |
| Each step (playground) | sets the fuel before each step's rounds |

A per-round or per-task limit the VM refilled itself would serve OIP and
nothing else: MCP would have to add the rounds up itself, which is the
bookkeeping a VM limit is meant to remove, and the playground's step can span
several rounds. A total serves all three, and a per-scan bound costs the host
one call per scan.

**REQ-FU-vm-001** A VM whose host has not set fuel has no limit: `fuel()` returns `None`, and however long the program runs it does not trap with `OutOfFuel`.

**REQ-FU-vm-002** Fuel is one total across rounds: fuel set before the first `run_round` is spent by every later round, and the VM does not restore it between rounds.

**REQ-FU-vm-003** Fuel is one total across tasks and program instances: the jumps and calls of every task and every program instance in a round spend from the same fuel.

**REQ-FU-vm-004** The init functions `VmReady::start` runs spend from fuel the host set on the `VmReady`, and the remainder carries into the `VmRunning` that `start` returns.

**REQ-FU-vm-005** `run_round_debug` spends from the same fuel as `run_round`, and a jump or call before which the debug hook pauses spends once, when it executes after the resume, not when the hook pauses before it.

**REQ-FU-vm-006** `advance_to` and `run_task` spend from the same fuel as `run_round`, and fuel running out in either ends it with the trap, as any other trap does.

## 2. What spends fuel

Two kinds of instruction spend one unit each:

- a **taken jump**: `JMP`, and `JMP_IF_NOT` or `CMP_BR_*` when the branch is
  taken;
- a **call**: `CALL`, `FB_CALL` and `METHOD_CALL`, including an `FB_CALL` to a
  standard function block such as `TON`.

Every other instruction spends nothing, and neither does a conditional jump
that is not taken or a return.

That is enough to end any program, however it fails to terminate. A loop
repeats only by jumping back, so every pass spends at least one unit, and a
recursion spends one unit per call. Between two jumps or calls the VM runs
straight-line code, which is no longer than the function body, and each
instruction's own work is bounded: a string opcode by the string's
`max_length`, a standard function block by its definition.

Fuel is therefore not a count of instructions. It counts the points where
control moves, which for a loop is close to the number of passes. A host that
reports fuel to a person, as MCP's `run` does in `fuel_consumed`, says so. The
count is a property of the bytecode, not of the source program: a compiler
change that emits different jumps for the same program, such as fusing a
comparison into `CMP_BR`, can change how much it spends.

Counting only these points rather than every instruction is what keeps fuel
cheap (§6).

**REQ-FU-vm-010** Each taken jump spends exactly one unit: a `JMP`, and a `JMP_IF_NOT` or `CMP_BR_*` whose branch is taken.

**REQ-FU-vm-011** Each call spends exactly one unit: a `CALL`, an `FB_CALL` (to a user or a standard function block) and a `METHOD_CALL`.

**REQ-FU-vm-012** No other instruction spends fuel: a program with no taken jump and no call runs to completion with no fuel left, and a conditional jump that is not taken spends nothing.

## 3. Running out

Before taking a jump or making a call, the VM checks the fuel. If it is zero,
the jump or call does not happen: the VM traps with `OutOfFuel` instead. So
fuel of `N` lets exactly `N` jumps and calls happen, and a run that needs
exactly `N` completes with no fuel left.

The trap goes through the ordinary fault path, so `run_round` returns
`Err(FaultContext)` naming the task and program instance that were executing,
and the host moves the VM to `VmFaulted`. The VM cannot resume the interrupted
scan, as for any trap, and the outputs keep their last completed values
([Runtime Execution Model, Trap Handling](runtime-execution-model.md#trap-handling)).
A host that wants the run to continue after fuel it set for one scan runs out
treats it as a scan overrun, as a PLC does a watchdog trip.

The trap is the host's limit, not a fault in the program, and a host tells
them apart by the variant: `Trap::OutOfFuel` is its own variant with its own
code, `V4010`. It is in the `V4xxx` range, with the watchdog's `V4003`,
because like the watchdog it says the program ran longer than it was allowed
to, and `ironplcvm` exits with code 1 for it.

**REQ-FU-vm-020** With fuel of `N`, a round whose taken jumps and calls number exactly `N` completes, and `fuel()` then returns `Some(0)`.

**REQ-FU-vm-021** A jump or call that finds no fuel left traps with `Trap::OutOfFuel` and does not happen: the instructions before it have run, and the code it would have reached has not.

**REQ-FU-vm-022** A trap for fuel running out returns `Err(FaultContext)` from `run_round`, naming the task and program instance that were executing.

**REQ-FU-vm-023** `Trap::OutOfFuel` has the V-code `V4010` and the exit code 1.

## 4. Setting and reading fuel

| Call | On | Does |
|------|----|------|
| `set_fuel(Some(n))` | `VmReady`, `VmRunning` | Sets the remaining fuel to `n` units |
| `set_fuel(None)` | `VmReady`, `VmRunning` | Turns the limit off |
| `fuel()` | `VmReady`, `VmRunning`, `VmStopped`, `VmFaulted` | Returns the remaining fuel, or `None` when the limit is off |

Setting replaces the remainder rather than adding to it. A host tops up by
reading the remainder and setting the sum, so the arithmetic, and what to do
when it would overflow, stays with the host. A host that wants to know how much
a run spent subtracts the remainder from what it set: MCP's `fuel_consumed` is
`max_fuel` minus `fuel()`.

Fuel is the host's to set, like the watchdog's limit: no instruction in the
program reads or changes it. It is a property of a running VM, not of the
container, so the same container runs under any limit.

**REQ-FU-vm-030** `set_fuel(Some(n))` replaces the remaining fuel with `n`, whatever remained before.

**REQ-FU-vm-031** `set_fuel(None)` turns the limit off, after which the VM runs without one and `fuel()` returns `None`.

**REQ-FU-vm-032** A faulted VM reports the fuel that remained when it trapped, and a stopped VM the fuel that remained when it stopped.

## 5. Determinism and the watchdog

Fuel is spent by the program's jumps and calls and reads no clock, so it
depends only on the container, the values the host writes into the VM and the
uptime it passes to each round. The same run traps at the same point, or
leaves the same remainder, on every machine and under any `Clock`.

Fuel and the watchdog are independent limits, and either can end a round.
Setting fuel changes nothing about when the watchdog trips: the watchdog still
measures each task's wall time once the task returns and traps with
`WatchdogTimeout` when it exceeds `watchdog_us`. Fuel that runs out in the
middle of a task traps before the task returns, so the watchdog does not
measure that task.

**REQ-FU-vm-040** Two runs of the same container with the same fuel, the same written values and the same uptimes spend the same fuel, whatever the `Clock` reads.

**REQ-FU-vm-041** A task that completes within its fuel and exceeds its watchdog limit still traps with `WatchdogTimeout`.

## 6. Cost

The dispatch loop is the VM's hot path. The check, one comparison with zero
and one decrement, sits only in the arms of the instructions that spend fuel,
and in a conditional jump only on the taken branch; every other instruction
runs exactly as it did before. The check runs whether or not the limit is on:
an off limit is held as `u64::MAX` while a run executes, and at a billion
jumps a second spending it would take over 500 years, so it never fires. That
avoids a second copy of the dispatch loop specialised for "off", which would
double the loop's machine code, already the largest pressure on the
instruction cache ([VM Performance, item 4b](vm-performance.md)).

Charging every instruction instead was measured first and rejected: with the
check before every instruction, the benchmarks below ran 6–13% slower than
before fuel, with the limit off as well as on.

Measured with the criterion benchmarks in `compiler/benchmarks`: time per
`run_round`, the median of five runs that alternated between the code before
fuel and the code with it, in release builds on one 4-core cloud container
(2026-12-16). "Fuel on" is the `st_fuel` group, which sets more fuel than the
loop can spend.

| Benchmark | Before (µs) | Fuel off (µs) | Change | Fuel on (µs) |
|-----------|-------------|---------------|--------|--------------|
| `st_counter_loop/10000` | 326 | 325 | −1% | 332 |
| `st_diverse_opcodes/10000` | 7661 | 7782 | +2% | 8109 |
| `st_for_loop/10000` | 686 | 670 | −2% | — |
| `st_arithmetic_i32/1000` | 204 | 200 | −2% | — |
| `st_branching/50` | 4.6 | 4.3 | −5% | — |

Every change is within the spread of the runs in its cell, a few percent on
this machine, so the cost of fuel is not measurable with these benchmarks.

The benchmark group `st_fuel` runs the counter loop and the diverse-opcode
loop with fuel set, so a later change to the dispatch loop can measure its
cost again.
