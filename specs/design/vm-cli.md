# Spec: VM CLI and Variable Dump

## Overview

This spec defines the `ironplcvm` command-line executable and the variable dump output format. The executable loads a bytecode container file and runs it on the VM. The variable dump provides observable output to verify the VM executed correctly.

This spec builds on:

- **[Bytecode Container Format](bytecode-container-format.md)**: The container file that `ironplcvm` reads
- **[Runtime Execution Model](runtime-execution-model.md)**: The VM lifecycle and scan cycle that `ironplcvm` drives
- **[Bytecode Instruction Set](bytecode-instruction-set.md)**: The instructions the VM executes

## Design Goals

1. **Observable execution** — the variable dump provides proof that the VM ran and computed correct results, without polluting stdout
2. **Silent success** — a successful run produces no terminal output; the exit code signals success or failure
3. **Consistent CLI patterns** — follows the same argument structure and conventions as `ironplcc`

## CLI Interface

### Binary Name

`ironplcvm`

### Global Options

| Option | Short | Description |
|--------|-------|-------------|
| `--verbose` | `-v` | Increase logging verbosity. Repeatable up to 4 times (error → warn → info → debug → trace). |
| `--log-file <path>` | `-l` | Write log output to a file instead of stderr. |

### Subcommands

#### `run`

Loads a bytecode container file and executes it.

```
ironplcvm run [OPTIONS] <FILE>
```

**Arguments:**

| Argument | Description |
|----------|-------------|
| `<FILE>` | Path to the bytecode container file (`.iplc`). |

**Options:**

| Option | Description |
|--------|-------------|
| `--dump-vars [PATH]` | After the VM stops, write all variable values to `PATH`. If `PATH` is omitted or `-`, write to stdout. |
| `--scans <N>` | Run exactly `N` scheduling rounds then stop. When omitted, runs continuously until SIGINT (Ctrl+C). |
| `--error-format <FORMAT>` | How to report errors: `text` (the default) or `sarif` (see [Error format](#error-format)). |

**Behavior:**

- **REQ-VC-vm-cli-001** `run` opens the container file at `<FILE>`. If the file cannot be opened, the command exits with code 2 and emits V6001 to stderr.
- **REQ-VC-vm-cli-002** `run` decodes the container. If the bytes are not a valid container (bad magic, truncated, unsupported version), the command exits with code 2 and emits V6002 to stderr.
- **REQ-VC-vm-cli-003** `run --scans N` executes exactly `N` scheduling rounds then exits 0.
- **REQ-VC-vm-cli-004** When execution traps (divide by zero, stack overflow, invalid instruction, etc.), `run` exits with code 1 and emits the trap's V-code to stderr.
- **REQ-VC-vm-cli-011** When no `--scans` value is given, `run` loops until SIGINT (Ctrl+C). On SIGINT it requests a clean stop and exits 0 after the current round.
- **REQ-VC-vm-cli-012** Between rounds, `run` sleeps until the next cyclic task is due (based on `next_due`) to avoid busy-looping.

#### `benchmark`

Measures execution timing by running a container for a fixed number of rounds.

```
ironplcvm benchmark [OPTIONS] <FILE>
```

**Options:**

| Option | Default | Description |
|--------|---------|-------------|
| `--cycles <N>` | 10000 | Number of measured scan rounds. |
| `--warmup <M>` | 1000 | Number of unmeasured warmup rounds before measurement. |
| `--error-format <FORMAT>` | `text` | How to report errors: `text` or `sarif` (see [Error format](#error-format)). |

**Behavior:**

- **REQ-VC-vm-cli-013** `benchmark` prints a single JSON object to stdout containing `program`, `opt_level`, `cycles`, `warmup`, a `scan_us` object with `mean`, `stddev`, `p99`, and `max` in microseconds, and a `tasks` array with per-task metadata.
- **REQ-VC-vm-cli-014** `benchmark --cycles N --warmup M` executes `M` unmeasured warmup rounds followed by `N` measured rounds.
- **REQ-VC-vm-cli-015** For each cyclic task with `interval_us > 0`, the JSON `tasks[*]` entry includes a `budget_pct` object with `mean`, `p99`, and `max` expressed as a percentage of the task's interval.
- **REQ-VC-vm-cli-016** File-open (V6001) and container-read (V6002) errors behave identically to `run`: exit code 2 with the V-code on stderr.
- **REQ-VC-vm-cli-017** If a trap occurs during either the warmup or measured phase, `benchmark` exits with code 1 and emits the trap's V-code to stderr.

#### `version`

Prints the version string.

```
ironplcvm version
```

Output: `ironplcvm version <VERSION>` followed by a newline on stdout.

### Error format

`run` and `benchmark` report errors as `ironplcc` does
([ADR-0099](../adrs/0099-problems-are-reported-to-programs-as-sarif.md)). The
requirements above that name stderr describe the default, `text`.

- **REQ-VC-vm-cli-018** With `--error-format sarif`, an error of `run` or `benchmark` is written to stdout as a SARIF 2.1.0 log with one result, whose `ruleId` is the V-code. Nothing is written to stderr, and the exit code is the same as with `text`.
- **REQ-VC-vm-cli-019** With `--error-format sarif`, a run without an error writes no log.
- **REQ-VC-vm-cli-020** `--error-format sarif` with a `--dump-vars` that writes to stdout is a usage error: the command exits with code 2 and runs nothing.

A result has no location, because the error does not say which source line
raised it.

## Variable Dump Format

The `--dump-vars [PATH]` option writes all variable slot values after the VM stops (successfully or from a fault).

### Behavior

- **REQ-VC-vm-cli-005** After a successful run, `--dump-vars <PATH>` writes one variable per line, newline-terminated.
- **REQ-VC-vm-cli-006** If `--dump-vars` is specified without a `PATH`, or with `PATH` equal to `-`, the dump is written to stdout.
- **REQ-VC-vm-cli-007** If a runtime trap occurs and `--dump-vars` is set, the dump of the current variable state is written before the command exits non-zero.
- **REQ-VC-vm-cli-008** When the container's debug section names a variable, the line uses `<name>: <value>`. Otherwise the line uses `var[<index>]: <raw_i32>`.
- **REQ-VC-vm-cli-009** `<value>` is rendered by
  `ironplc_container::debug_format::VariableRenderer` per
  [Variable Value Rendering](variable-value-rendering.md), so a variable reads
  the same in the dump, in the debugger and in the playground:

```
msg: 'hello'
flag: TRUE
n: 42
span: T#1500ms
day: D#2024-01-15
```

  The rendering table itself is owned by that document
  (`REQ-VR-container-*`) rather than restated here — the dump is one of four
  surfaces showing the same values, and a second copy of the table is a copy
  that drifts.

- **REQ-VC-vm-cli-010** If the dump file cannot be created (e.g., parent directory missing), the command exits with code 2 and emits V6004 to stderr.

### Format

One line per variable, zero-indexed, newline-terminated (no debug info):

```
var[0]: 10
var[1]: 42
```

With debug info:

```
Buzzer: TRUE
Counter: 42
```

### Rules

1. **Variable count** comes from `container.header.num_variables`.
2. **Variable order** is ascending by index, 0 through `num_variables - 1`.
3. **File creation**: the dump file is created or overwritten (not appended).
4. **Empty programs**: if `num_variables` is 0, the dump file is created but empty.

### Example

For a program `x := 10; y := x + 32;` with two variables:

```
var[0]: 10
var[1]: 42
```

## Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Success — program loaded and execution completed without traps. |
| 1 | Runtime trap — a VM trap occurred during execution. |
| 2 | IO or container error — file could not be opened, read, created, or written. |

## Future Extensions

- Type-aware variable dump for richer IEC types (arrays, structs) once the container type section covers them.
