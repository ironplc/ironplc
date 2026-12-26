# The OIP Controller Module Wraps the VM

status: accepted
date: 2026-12-21

## Context and Problem Statement

The Open Industry Project (OIP) simulator runs a controller as a WebAssembly
module that follows OIP's controller module interface (version 1,
experimental). The module exports `memory`, `oip_interface`, `oip_init` and
`oip_run_task`. Its imports come only from `oip` and `wasi_snapshot_preview1`.
A JSON manifest beside it lists the module's tasks, and the module's variables
by name, address in linear memory and direction. OIP writes the inputs before
each scan and reads the outputs after it.

IronPLC compiles a program to a bytecode container (`.iplc`) that its VM runs.
A prototype outside IronPLC wrapped the whole VM in a module, filled a fixed
512 KB slot with the `.iplc`, and built the manifest with a regular expression
over the source. It relied on VM internals and broke between releases: a
wrapper built for 0.254 faults on bytecode from 0.257.

Two ways lead from an IronPLC program to an OIP module. Which one does
IronPLC take first?

## Decision Drivers

* **Wrapper and bytecode from the same build.** Whatever runs the program in
  the module has to match the compiler that produced it, which is what the
  prototype could not guarantee.
* **One meaning for a program.** A program should compute the same thing in
  OIP as in `ironplcvm`, the playground and the debugger.
* **The interface outlives the inside.** OIP loads the module and reads the
  manifest; how the module runs the program is invisible to it.
* **Size of the change.** A first version that reuses what exists reaches
  users sooner.

## Considered Options

* A module that wraps the VM, built by IronPLC and embedded in `ironplcc`.
* A WebAssembly backend that compiles the lowered program to Wasm functions
  ([issue 2306](https://github.com/ironplc/ironplc/issues/2306)).
* No IronPLC target: users keep building the prototype wrapper themselves.

## Decision Outcome

Chosen option: "A module that wraps the VM", because it runs the same VM
every other surface runs, and needs no new backend.

* The wrapper is a workspace crate built for `wasm32-unknown-unknown` and
  embedded in `ironplcc` when `ironplcc` is built, so the wrapper and the
  bytecode it runs always come from the same build.
* `ironplcc` writes the module and its manifest when it compiles, from the
  compiler's own model of the program. The `.iplc` format does not change.
* The module's interface and its manifest are specified on their own
  ([OIP Controller Module](../design/oip-controller-module.md)). A WebAssembly
  backend, when one exists, would change only how the module runs the program
  inside, not its exports, its imports or the manifest.

### Consequences

* Good, because the wrapper is rebuilt with every release, so a module never
  pairs a wrapper with bytecode from another version.
* Good, because a program means the same in OIP as in `ironplcvm`: the same
  VM runs it, and the same variable access API reads and writes its values.
* Good, because a later backend can replace the inside without changing what
  OIP sees.
* Bad, because the VM's interpreter runs inside a Wasm interpreter or JIT, so
  a scan costs more than compiled Wasm would.
* Bad, because every module carries the VM, which makes the `.wasm` larger
  than the program alone.

### Confirmation

An end-to-end test compiles a program to OIP output, loads the module in a
WebAssembly runtime with stub imports, runs its tasks, and compares the
outputs with the same program run in `ironplcvm`.

## Pros and Cons of the Options

### A module that wraps the VM (chosen)

* Good, because it reuses the VM, its task API, its fuel and the variable
  access API, all of which exist.
* Good, because the module and the bytecode come from one build.
* Bad, because a scan interprets bytecode inside Wasm.

### A WebAssembly backend

The backend would translate the lowered program into Wasm functions, one per
POU, with the program's variables at fixed addresses in linear memory.

* Good, because a scan would run as compiled Wasm.
* Good, because the variables would already sit where the manifest says, with
  no copy before and after a scan.
* Bad, because it is a second backend, with its own meaning for every
  operation, to test against the bytecode backend
  ([Backend Guide](../steering/backend-guide.md)).
* Bad, because none of it exists yet.

### No IronPLC target

* Good, because IronPLC builds nothing.
* Bad, because the wrapper and the bytecode come from different builds, which
  is what broke the prototype.
