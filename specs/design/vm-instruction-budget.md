# Design: VM Instruction Budget

status: implemented
date: 2026-12-12

## Overview

The VM's only execution limit today is the task watchdog. It measures wall
time through the `Clock` the host passes to `run_round`
([Runtime Execution Model](runtime-execution-model.md), `vm/src/clock.rs`), so
whether a program trips it depends on the machine: a scan that fits on a
laptop can overrun on a loaded CI runner. That undercuts the promise IronPLC
makes to anyone testing with it, that the same inputs at the same times give
the same run on every machine (Design Goal 1 of the runtime execution model).

This design adds a second, independent limit: an **instruction budget**, a
count of instructions the VM may still execute. It is off unless the host turns
it on. While it is on, every instruction the VM executes spends one unit, and
when none are left the VM stops with a trap of its own. The count depends only
on the program and its inputs, never on how fast the machine is, so the same run
stops at the same instruction everywhere.

The hosts that need a bound of this kind, and what each bounds:

| Host | What it bounds | Today |
|------|----------------|-------|
| MCP `run` tool | A whole invocation: `max_fuel` (REQ-ARC-mcp-030, REQ-ARC-mcp-033 in [MCP Server](mcp-server.md)) | Approximated between rounds from `InstructionProfile::total()`, which needs the `profiling` feature and cannot stop a round that never ends |
| OIP controller modules | One scan | The host abandons a scan after 2 s of wall time |
| Playground | One step | An endless loop freezes the browser tab |

The watchdog is unchanged by this design (§5).

### Scope

In scope: the budget's unit, what it applies to, how a host sets, tops up and
reads it, the trap that ends a run that spends it, and its cost on the dispatch
loop.

Not in scope: moving any host onto the budget. Each host adopts it in its own
change, and chooses its own limits.

## 1. What the budget applies to

The budget is **one running total that the host owns and tops up**. The VM
never resets or refills it: it only spends it. Every instruction executed
through the VM's dispatch loop spends from the same total, whichever round,
task, program instance or entry point (`start`, `run_round`,
`run_round_debug`) executes it.

A host turns that one shape into the bound it needs by choosing when to set
the total:

| Bound | The host |
|-------|----------|
| A whole run (MCP's `max_fuel`) | sets the budget once, before the first round |
| Each scan (OIP) | sets the budget before each `run_round` |
| Each step (playground) | sets the budget before each step's rounds |

A per-round or per-task budget the VM refilled itself would serve OIP and
nothing else: MCP would have to add the rounds up itself, which is the
bookkeeping a VM limit is meant to remove, and the playground's step can span
several rounds. A total serves all three, and a per-scan bound costs the host
one call per scan.

**REQ-IB-vm-001** A VM whose host has not set a budget has none: `instruction_budget()` returns `None`, and no number of executed instructions makes it trap with `InstructionBudgetExhausted`.

**REQ-IB-vm-002** The budget is one total across rounds: a budget set before the first `run_round` is spent by every later round, and the VM does not restore it between rounds.

**REQ-IB-vm-003** The budget is one total across tasks and program instances: the instructions every task and every program instance executes in a round are spent from the same budget.

**REQ-IB-vm-004** The init functions `VmReady::start` runs spend from a budget the host set on the `VmReady`, and the remainder carries into the `VmRunning` that `start` returns.

**REQ-IB-vm-005** `run_round_debug` spends from the same budget as `run_round`, and an instruction before which the debug hook pauses is spent once, when it executes after the resume, not when the hook pauses before it.

## 2. The unit

One unit is one instruction the dispatch loop executes: one opcode with its
operands, the same unit the `profiling` feature's `InstructionProfile` counts.
Every opcode costs one, including `CALL`, `FB_CALL`, `RET`, `BUILTIN` and the
jumps. A body that ends without a `RET` returns without executing an
instruction (ADR-0044), so that return costs nothing.

An opcode's own work is bounded: a string opcode is bounded by the string's
`max_length`, and an intrinsic function block call by the intrinsic. Every
loop and every recursion executes at least one instruction per pass, so a
finite budget ends any program, however it fails to terminate.

The count is a property of the bytecode, not of the source program: a compiler
change that emits different instructions for the same program changes how many
it spends. A host that sets a limit for a person to read, such as MCP's
`max_fuel`, says so.

**REQ-IB-vm-010** Each executed instruction spends exactly one unit: a run that executes `N` instructions, including `CALL`, `RET` and jumps, leaves a budget of `B` at `B - N`.

**REQ-IB-vm-011** A body that ends without a `RET` returns without spending from the budget.

## 3. Running out

Before executing an instruction, the VM checks the budget. If it is zero, the
instruction does not execute: the VM traps with `InstructionBudgetExhausted`
instead. So a budget of `N` lets exactly `N` instructions execute, and a run
that needs exactly `N` completes with a budget of zero left.

The trap goes through the ordinary fault path, so `run_round` returns
`Err(FaultContext)` naming the task and program instance that were executing,
and the host moves the VM to `VmFaulted`. The VM cannot resume the interrupted
scan, as for any trap, and the outputs keep their last completed values
([Runtime Execution Model, Trap Handling](runtime-execution-model.md#trap-handling)).
A host that wants the run to continue after a budget it set for one scan runs
out treats it as a scan overrun, as a PLC does a watchdog trip.

The trap is the host's limit, not a fault in the program, and a host tells
them apart by the variant: `Trap::InstructionBudgetExhausted` is its own
variant with its own code, `V4010`. It is in the `V4xxx` range, with the
watchdog's `V4003`, because like the watchdog it says the program ran longer
than it was allowed to, and `ironplcvm` exits with code 1 for it.

**REQ-IB-vm-020** With a budget of `N`, a round whose instructions number exactly `N` completes, and `instruction_budget()` then returns `Some(0)`.

**REQ-IB-vm-021** With a budget of `N`, a round that would execute more than `N` instructions traps with `Trap::InstructionBudgetExhausted` before executing instruction `N + 1`, so that instruction's effects do not happen.

**REQ-IB-vm-022** A trap for an exhausted budget returns `Err(FaultContext)` from `run_round`, naming the task and program instance that were executing.

**REQ-IB-vm-023** `Trap::InstructionBudgetExhausted` has the V-code `V4010` and the exit code 1.

## 4. Setting and reading the budget

| Call | On | Does |
|------|----|------|
| `set_instruction_budget(Some(n))` | `VmReady`, `VmRunning` | Sets the remaining budget to `n` instructions |
| `set_instruction_budget(None)` | `VmReady`, `VmRunning` | Turns the budget off |
| `instruction_budget()` | `VmReady`, `VmRunning`, `VmStopped`, `VmFaulted` | Returns the remaining budget, or `None` when it is off |

Setting replaces the remainder rather than adding to it. A host tops up by
reading the remainder and setting the sum, so the arithmetic, and what to do
when it would overflow, stays with the host. A host that wants to know how much
a run spent subtracts the remainder from what it set: MCP's `fuel_consumed` is
`max_fuel` minus `instruction_budget()`.

The budget is the host's to set, like the watchdog's limit: no instruction in
the program reads or changes it. It is a property of a running VM, not of the
container, so the same container runs under any budget.

**REQ-IB-vm-030** `set_instruction_budget(Some(n))` replaces the remaining budget with `n`, whatever remained before.

**REQ-IB-vm-031** `set_instruction_budget(None)` turns the budget off, after which the VM runs without a limit and `instruction_budget()` returns `None`.

**REQ-IB-vm-032** A faulted VM reports the budget that remained when it trapped, and a stopped VM the budget that remained when it stopped.

## 5. Determinism and the watchdog

The budget spends one unit per executed instruction and reads no clock, so it
depends only on the container, the values the host writes into the VM and the
uptime it passes to each round. The same run traps at the same instruction, or
leaves the same remainder, on every machine and under any `Clock`.

The budget and the watchdog are independent limits, and either can end a
round. Setting a budget changes nothing about when the watchdog trips: the
watchdog still measures each task's wall time once the task returns and traps
with `WatchdogTimeout` when it exceeds `watchdog_us`. A budget that runs out in
the middle of a task traps before the task returns, so the watchdog does not
measure that task.

**REQ-IB-vm-040** Two runs of the same container with the same budget, the same written values and the same uptimes spend the same number of instructions, whatever the `Clock` reads.

**REQ-IB-vm-041** A task that completes within its budget and exceeds its watchdog limit still traps with `WatchdogTimeout`.

## 6. Cost

The check is on the dispatch loop, the VM's hot path, and runs before every
instruction whether or not the budget is on: one comparison with zero and one
decrement. Making the check free when the budget is off would need a second
copy of the dispatch loop, specialised by a type parameter as the debug hook
is, which would double the loop's machine code, already the largest pressure
on the instruction cache ([VM Performance, item 4b](vm-performance.md)). An
off budget is held as `u64::MAX` while a run executes; at a billion
instructions a second, spending it would take over 500 years, so the check
never fires.

Measured with the criterion benchmarks in `compiler/benchmarks`: time per
`run_round`, the median of five runs that alternated between the code before
the budget and the code with it, in release builds on one 4-core cloud
container (2026-12-12). "Budget on" is the `st_budget` group, which sets a
budget too large to run out.

| Benchmark | Before (µs) | Budget off (µs) | Change | Budget on (µs) |
|-----------|-------------|-----------------|--------|----------------|
| `st_counter_loop/10000` | 411 | 454 | +11% | 414 |
| `st_diverse_opcodes/10000` | 9093 | 10292 | +13% | 9997 |
| `st_for_loop/10000` | 832 | 889 | +7% | — |
| `st_arithmetic_i32/1000` | 233 | 248 | +6% | — |
| `st_branching/50` | 4.74 | 5.10 | +8% | — |

The runs within each cell spread by 10–15%, so a single figure is not
reliable, but every benchmark moved the same way: the check costs roughly
5–10% of dispatch time on this machine. Turning the budget on costs nothing
measurable beyond that, since the check runs either way.

The benchmark group `st_budget` runs the counter loop and the diverse-opcode
loop with a budget set, so a later change to the dispatch loop can measure the
budget's cost again.
