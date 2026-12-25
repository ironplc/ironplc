# Design: OIP Controller Module Output

status: proposed
date: 2026-12-24

## Overview

The Open Industry Project (OIP) simulator runs a controller as a WebAssembly
module that follows its [controller module interface][oip-interface],
version 1, which OIP marks experimental. `ironplcc compile` can write such a
module and its manifest instead of a `.iplc` container. OIP loads the pair
directly.

The module wraps IronPLC's VM ([ADR-0080](../adrs/0080-the-oip-controller-module-wraps-the-vm.md)).
A prebuilt wrapper, built from this workspace when `ironplcc` is built, holds
the VM. `ironplcc` adds the compiled container and a table of the variables'
addresses to it, and writes the manifest from its own model of the program.

[oip-interface]: https://github.com/Open-Industry-Project/Open-Industry-Project/blob/main/docs/controller-module.md

### Scope

In scope:

- The compile option, and the two files it writes.
- The module's exports, imports and memory.
- How the module runs a task, moves values in and out, and faults.
- The manifest: tasks from the configuration, and the program variables and
  globals of elementary type, `STRING`, `WSTRING` and enumeration type, with
  `dir` and `address`.

Strings and enumerations are in scope by Garret's decision. OIP has no
enumeration type, so an enumeration is shown as the number its storage holds
for the member, which the variable access API reads and writes
(REQ-VA-vm-variables-067, REQ-VA-vm-variables-069).

Not in scope: `oip_force`, arrays, structures, function block instances,
names deeper than `Instance.Variable`, OIP's live link, and the playground. A variable of a type not in scope is not listed in the
manifest. The output is documented as experimental, as OIP's interface is.

### Crates

| Crate | Built for | Holds |
|-------|-----------|-------|
| `ironplc-oip-module` | `wasm32-unknown-unknown` (the module), and the host (its tests, and the payload format) | The exports, the scan, the payload format |
| `ironplc-oip` | the host | Building the wrapper, composing the module, writing the manifest |
| `ironplc-cli` | the host | The compile option |

The module's boundary with OIP, its exports, its imports and the two regions
of §2.2, is `compiler/oip-module/src/ffi.rs`, the one module in IronPLC allowed
`unsafe` ([ADR-0081](../adrs/0081-the-oip-module-wrapper-may-use-unsafe-in-its-ffi-module.md)).
It holds thin shims over the safe code, which decides everything and is tested
on the host.

`ironplc-oip`'s build script builds `ironplc-oip-module` for
`wasm32-unknown-unknown` in its own target directory and embeds the `.wasm`,
so the wrapper and the compiler always come from one build. The payload format
(§3) is defined once, in `ironplc-oip-module`, which `ironplc-oip` also links
for the host.

### Naming variables

OIP names a program variable `Instance.Variable` (`Line.Eye`) and a global by
its own name. The container does not record a program instance's name, and
its debug section records a program variable under its own name (`Eye`). The
module therefore identifies a program variable by the program instance's
position in the task table and its own name, which
[`Variables::find_in`](vm-variable-access.md) looks up within that instance
only (REQ-VA-vm-variables-061), and a global by its own name, which
`Variables::find` looks up. `ironplcc` knows each instance's name from its own
model and writes it in the manifest.

This keeps the `.iplc` and every surface that shows names (`ironplcvm
--dump-vars`, the playground, the debugger, MCP) unchanged, and stays correct
once a configuration can run more than one instance of a program
([issue 1613](https://github.com/ironplc/ironplc/issues/1613)): `Line.Eye` and
`Line2.Eye` are the same name in different instances, not one name. Recording
instance names in the container is left to the change that lifts that limit.
Decided by Garret.

### Requirements and conformance

Testable claims carry `REQ-OIP-<crate>-NNN` identifiers per
[Development Standards — Design Requirement](../steering/development-standards.md#design-requirement).

## 1. The compile option

**REQ-OIP-cli-001** `ironplcc compile --output-format oip -o <path>` writes the module to `<path>` with the extension `.wasm` and the manifest beside it with the extension `.json`, and writes no `.iplc`.

**REQ-OIP-cli-002** Without `--output-format`, or with `--output-format iplc`, `ironplcc compile` writes the `.iplc` to `<path>` as it does today.

**REQ-OIP-cli-003** A program that fails to compile writes neither file.

**REQ-OIP-cli-004** `--oip-fuel-per-scan <N>`, with `--output-format oip`, makes the module give each scan `N` units of fuel (§2.5); `N` is at least 1, and the option without `--output-format oip` is refused.

The manifest names its module by the module's file name, so the two must keep
one stem; OIP finds the manifest by it.

## 2. The module

### 2.1 Exports and imports

| Export | Type | Does |
|--------|------|------|
| `memory` | memory | Holds the payload, the I/O image and the VM's buffers |
| `oip_interface` | `() -> i32` | Returns the interface version |
| `oip_init` | `() -> ()` | Loads the program and runs its initialization |
| `oip_run_task` | `(i32) -> ()` | Runs one scan of one task |

**REQ-OIP-oip-030** The module exports `memory`, `oip_interface`, `oip_init` and `oip_run_task` with the types above, and no `oip_force` and no `_initialize`.

**REQ-OIP-oip-031** `oip_interface` returns 1.

**REQ-OIP-oip-032** The module imports only `now_ns: () -> i64` and `fault: (i32, i32, i32) -> ()` from `oip`, and nothing from any other module.

The VM computes its mathematical functions itself, so the module needs none
of OIP's math imports, and a program's arithmetic is the same in OIP as in
`ironplcvm`.

### 2.2 Memory

OIP's memory never grows: `memory.grow` returns -1. The module declares its
memory with equal initial and maximum sizes, and everything it allocates
comes from that memory. Rust's allocator for `wasm32-unknown-unknown` uses the
memory above the static data before it asks to grow, so an allocation fails,
and the module traps, only when the memory is full.

**REQ-OIP-oip-033** The module's memory is 64 MiB, its initial size equals its maximum, and no export grows it.

The memory holds two fixed regions the wrapper reserves as zeroed statics, so
their addresses are fixed when the wrapper is linked and cost nothing in the
`.wasm` file:

| Region | Size | Holds |
|--------|------|-------|
| Payload | 16 MiB | The payload (§3), written by a data segment `ironplcc` adds |
| I/O image | 1 MiB | The variables OIP reads and writes, at the manifest's `at` |

The module reads both through atomic loads and stores, so nothing in the
wrapper assumes their contents. The wrapper exports each region's address as
an exported global, which `ironplcc` reads from the embedded `.wasm`.

### 2.3 Starting

**REQ-OIP-oip-module-005** `oip_init` decodes the payload, finds each listed variable, a program variable with `Variables::find_in` and a global with `Variables::find`, loads the container in the VM, runs the program's initialization, and then writes every listed variable's value into the I/O image.

**REQ-OIP-oip-module-006** A payload that does not decode, a container the VM refuses to load, and a trap during initialization each call `fault`, and `oip_run_task` called afterwards calls `fault` again without running anything.

The VM borrows its container and buffers. The wrapper moves them to memory it
never frees when `oip_init` runs, which OIP calls once per instance, so the
running VM lives as long as the instance does.

### 2.4 Running a task

OIP numbers a module's tasks by their position in the manifest's `tasks`
array. The manifest lists the VM's tasks in task-table order (§4.1), so OIP's
index `i` is the VM's task index `i`.

**REQ-OIP-oip-module-010** `oip_run_task(i)` runs the VM's task `i` once with `VmRunning::run_task`, at an uptime of `now_ns()` nanoseconds.

**REQ-OIP-oip-module-011** `oip_run_task(i)` with an `i` that is not a task's index calls `fault` with code 101.

Before each scan, OIP writes the inputs into the I/O image; after it, OIP
reads the outputs. OIP may also write a variable without a `dir` when its
wiring makes it an input. The module therefore keeps a shadow of each
variable's bytes as it last wrote them, and writes a variable to the VM only
when OIP changed it. A variable OIP did not touch keeps exactly the value the
program left, even where the image's encoding is coarser than the VM's.

**REQ-OIP-oip-module-012** Before the scan, each writable variable whose bytes in the image differ from what the module last wrote there is written to the VM with `Variable::write`; no other variable is written.

**REQ-OIP-oip-module-013** After the scan, every listed variable is read with `Variable::read` and written into the image and its shadow.

**REQ-OIP-oip-module-014** A `BOOL` whose byte in the image is not 0 is written to the VM as `TRUE`.

**REQ-OIP-oip-module-015** An enumeration is stored in the image as the number its storage holds for the member the variable reads as, and a number OIP writes there is written to the VM as `Value::Int`, which stores the member that holds it.

Values move only through `ironplc-vm-variables`; the wrapper never reads the
VM's slots or data region itself.

### 2.5 Fuel and the clock

OIP ends a scan that does not return within 2 s of wall time, and a start that
does not complete within 8 s. Wall time depends on the machine, so the module
bounds a scan by fuel instead ([VM Instruction Budget](vm-instruction-budget.md)):
a program that loops forever traps with `V4010` the same way on every machine,
and OIP reports the fault the module raises.

**REQ-OIP-oip-module-020** The module sets the VM's fuel to the payload's budget (§3) before initialization and before each scan.

A unit of fuel is a jump or a call, not a measure of time, so how long a
budget takes depends on how much work the program does between jumps. The
default is measured rather than derived: in Node (V8), a tight loop spends
about 10 million units a second, and a loop whose body holds 18 assignments
between 0.44 and 0.75 million. The default keeps that heavier loop to about
0.6 s at the slowest rate measured, a third of OIP's 2 s, which leaves room for
a slower machine. A program that needs more, or less, sets its own budget with
the compile option (REQ-OIP-cli-004), which the payload carries; the `.iplc`
does not change. Decided by Garret.

**REQ-OIP-oip-035** Without `--oip-fuel-per-scan`, the payload carries a budget of 250,000 units.

**REQ-OIP-oip-module-021** A scan or an initialization that runs out of fuel calls `fault` with code 4010 and text that names `V4010`.

The VM uses its `Clock` only to time a task for the watchdog. OIP's simulated
time does not advance during a scan, so the only clock OIP could supply would
always measure a scan as taking no time. The module's `Clock` returns zero
every time it is read, which turns the watchdog off; fuel is the limit OIP
relies on.

**REQ-OIP-oip-module-022** The module's `Clock` returns zero every time it is read, so a task with a watchdog never traps with `V4003`.

### 2.6 Faults

OIP defines fault code 1 as division by zero and 2 as an array index out of
bounds, and leaves the other codes to the module.

**REQ-OIP-oip-module-030** A trap calls `fault` with code 1 for `Trap::DivideByZero`, 2 for `Trap::ArrayIndexOutOfBounds`, and otherwise the number of the trap's V code (4010 for `V4010`).

**REQ-OIP-oip-module-031** The fault's text is UTF-8 and holds the trap's V code, its message, and the task and program instance it occurred in, written as `ironplc_vm::FaultLocation` writes them (`task 0 Fast, instance 0`), as `ironplcvm` and the playground report a trap.

The module raises three faults of its own, which are not traps:

| Code | Raised when |
|------|-------------|
| 100 | The payload does not decode, its container does not parse, it lists a variable the container does not have, or `oip_run_task` is called before `oip_init` |
| 101 | `oip_run_task(i)` names no task |
| 102 | OIP wrote bytes that encode no value of the variable's type, or a value `Variable::write` refuses: a date before 1970, a time of day outside one day, a string longer than the variable's capacity or with a character it cannot hold, or a number no member of an enumeration holds |

**REQ-OIP-oip-module-032** A value OIP wrote that the variable does not take calls `fault` with code 102 and text that names the variable; the scan does not run.

### 2.7 Determinism

OIP expects the same inputs at the same times to give the same run. The VM's
results depend only on the program, its inputs and the uptime it is given,
the clock reads zero, and fuel counts jumps and calls rather than time.

**REQ-OIP-oip-module-040** Two instances given the same inputs before the same scans at the same `now_ns` write the same bytes to the image after every scan.

**REQ-OIP-oip-034** A module `ironplcc` writes, run in a WebAssembly runtime with OIP's imports, holds in its image after every scan the values the same program holds run in the VM, given the same inputs before each scan at the same uptimes; and a program that loops forever faults through the `fault` import with code 4010.

## 3. The payload

The payload is the module's own format: OIP never reads it, and it can change
in any release, because the wrapper that reads it is always the one built with
the `ironplcc` that wrote it.

| Field | Type | Holds |
|-------|------|-------|
| magic | 4 bytes | `IOPL` |
| version | u16 | 1 |
| fuel | u64 | The budget each scan gets (§2.5) |
| container length | u32 | Byte length of the container that follows |
| container | bytes | The `.iplc` container, as `ironplcc` would write it |
| variable count | u16 | |
| variables | entries | One per listed variable, in manifest order |

Each variable entry holds:

| Field | Type | Holds |
|-------|------|-------|
| scope | u16 | The program instance's position in the task table, or `0xFFFF` for a global |
| name | u16 length, UTF-8 | The variable's own name, which `Variables::find_in` (in the instance) or `Variables::find` (a global) accepts |
| offset | u32 | The offset of its bytes in the I/O image |
| encoding | u8 | How its value is stored in the image (§5) |
| length | u16 | For a string, the `length` of §5; otherwise 0 |

**REQ-OIP-oip-module-050** A payload encoded and then decoded gives back the same container bytes and the same variable entries.

**REQ-OIP-oip-module-051** Decoding a payload with the wrong magic, another version, or a length past its end fails.

**REQ-OIP-oip-module-052** A payload entry with a scope other than `0xFFFF` names the program variable `Variables::find_in(scope, name)` returns, and one with scope `0xFFFF` names the global `Variables::find(name)` returns.

A name's length is held in 16 bits, so the 255-byte limit of the debug
section's short strings does not apply here.

## 4. The manifest

The manifest is JSON. It carries the fields OIP's version 1 defines, and no
others.

**REQ-OIP-oip-001** The manifest's `oip` is 1, its `module` is the lowercase hexadecimal SHA-256 of the `.wasm` file written beside it, its `producer` is `IronPLC` and the compiler's version, and its `source.sha256` is the SHA-256 of the container in the payload.

### 4.1 Tasks

**REQ-OIP-oip-010** `tasks` holds one entry for each task in the container's task table, in task-table order.

**REQ-OIP-oip-011** A task's `name` is the name the container records for it, as `TaskInfo::name` reports it (REQ-RTK-vm-007); a task the container records no name for, which is the implicit task a program without a configuration runs under, is named `Default`.

**REQ-OIP-oip-012** A cyclic task has `kind` `periodic`, `intervalNs` its interval in nanoseconds, and its `priority`.

**REQ-OIP-oip-013** A freewheeling task, the implicit task included, has `kind` `step`, its `priority`, and no `intervalNs`.

**REQ-OIP-oip-014** A task's `programs` lists the names of the program instances that run under it, in task-table order, each as REQ-OIP-oip-015 names it.

**REQ-OIP-oip-015** The program instance at position `p` of the task table is named after the `p`-th instance of the compiler's execution model (`ExecutionModel::instances`): its declared name, or, for the implicit instance a program without a configuration runs as, its program's name.

OIP schedules a `periodic` task by its interval. A freewheeling task has none:
it runs as fast as the target allows. OIP's `step` kind runs a task once per
simulation step, after the other tasks, which is the fastest a task can run in
OIP and what a freewheeling task asks for. Event tasks (`SINGLE`) do not reach
OIP output: the compiler reports them before any output is written.

### 4.2 Variables

**REQ-OIP-oip-020** `variables` lists, of those whose `value_type` is `BOOL`, an integer or bit string type, `REAL`, `LREAL`, `TIME`, `LTIME`, a date or time-of-day type, `STRING`, `WSTRING` or an enumeration: first each program instance's variables, instance by instance in task-table order, as `Variables::iter_in` yields them; then the globals, in the order `Variables::iter` yields them; and no other.

**REQ-OIP-oip-021** A program variable's `name` is its instance's name (REQ-OIP-oip-015), a dot, and the variable's own name; a global's `name` is its own name.

**REQ-OIP-oip-022** A variable's `type` is the IEC name of its `value_type`, so a subrange is listed as its base type, and an enumeration is listed as `DINT`.

**REQ-OIP-oip-023** A variable's `at` is the address of its bytes in the I/O image, even for a string and otherwise a multiple of its size, and no two variables' bytes overlap.

**REQ-OIP-oip-024** A variable located at `%I` has `dir` `in`, one located at `%Q` has `dir` `out`, and an unlocated one has `dir` `in` when declared in `VAR_INPUT` and `out` when declared in `VAR_OUTPUT`; any other variable has no `dir`.

**REQ-OIP-oip-025** A located variable's `address` is its location as IEC 61131-3 writes it, with its size letter, such as `%IX0.3`; an unlocated variable has no `address`.

**REQ-OIP-oip-026** Every variable has `hold` `false`, because the module exports no `oip_force`.

**REQ-OIP-oip-027** A variable the program alone may write has `constant` `true`.

**REQ-OIP-oip-028** A `STRING` has `length` twice its capacity, and a `WSTRING` has `length` its capacity; neither carries `form`, so OIP takes its default, `length`.

**REQ-OIP-oip-029** Listing a string whose `length` would pass 32,767, the most OIP takes, fails; the compiler reports it rather than leave the variable out.

A `STRING` holds one byte per character, from U+0000 to U+00FF, and OIP stores
it as UTF-8, which writes such a character in one or two bytes. A `length` of
twice the capacity fits every value the program holds; a longer value OIP
writes is refused (code 102). A `WSTRING` holds characters from U+0000 to
U+FFFF, one UTF-16 unit each, as OIP stores it.

The location comes from the compiler's model when `ironplcc` writes the
manifest; the debug section does not record it, and this output does not add
it. The location decides `dir` before the declaring section does, because it
is where the simulator wires the variable.

## 5. Encodings in the image

Each variable is encoded as OIP's version 1 defines for its type, little-endian.

| Types | Bytes | Encoding |
|-------|-------|----------|
| `BOOL` | 1 | 0 or 1 |
| `SINT`, `USINT`, `BYTE` | 1 | two's complement or unsigned |
| `INT`, `UINT`, `WORD` | 2 | two's complement or unsigned |
| `DINT`, `UDINT`, `DWORD` | 4 | two's complement or unsigned |
| `LINT`, `ULINT`, `LWORD` | 8 | two's complement or unsigned |
| `REAL` | 4 | IEEE 754 binary32 |
| `LREAL` | 8 | IEEE 754 binary64 |
| `TIME` | 4 | signed milliseconds |
| `LTIME` | 8 | signed milliseconds |
| `TOD` | 4 | milliseconds since midnight |
| `LTOD` | 8 | milliseconds since midnight |
| `DATE`, `LDATE` | 8 | days since 1970-01-01 |
| `DT`, `LDT` | 8 | seconds since 1970-01-01 00:00 |
| an enumeration | 4 | the number its storage holds for the member, two's complement |
| `STRING` | 2 + `length` | the UTF-8 byte count (u16), then the text, then zeros to `length` |
| `WSTRING` | 2 + 2 × `length` | the UTF-16 unit count (u16), then the units, then zeros to `length` |

A string starts at an even address. Every other variable's address is a
multiple of its size.

**REQ-OIP-oip-module-060** Each type is written to the image as the table above encodes it, and a value read back from those bytes is the value written.

The time and date types are in the units the VM holds them in
([ADR-0021](../adrs/0021-time-32bit-ltime-64bit.md), REQ-VA-vm-variables-015
to REQ-VA-vm-variables-023), which the manifest declares with OIP's `unit` and
`size` fields, so every value OIP can write is one the VM holds exactly. Only a
value outside the type's range, such as a date before 1970, is refused
(code 102). A date and a date and time take 8 bytes because OIP's 4-byte size
is signed and would end in 2038. Decided by Garret.

**REQ-OIP-oip-036** A time or date variable has the `unit` and `size` of the table above: `TIME` `ms` and 4, `LTIME` `ms` and 8, `TOD` `ms` and 4, `LTOD` `ms` and 8, `DATE` and `LDATE` `d` and 8, `DT` and `LDT` `s` and 8; any other variable has neither.
