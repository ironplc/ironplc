# The OIP Module Wrapper May Use `unsafe` in Its FFI Module

status: accepted
date: 2026-12-25

## Context and Problem Statement

IronPLC is free of `unsafe` Rust. The workspace sets `unsafe_code = "deny"`,
and [Compiler Standards](../steering/compiler-standards.md) forbids
`#[allow(unsafe_code)]` and says to raise any feature that appears to need it.

The OIP controller module ([ADR-0080](0080-the-oip-controller-module-wraps-the-vm.md),
[OIP Controller Module](../design/oip-controller-module.md)) is a WebAssembly
module that `ironplc-oip-module` builds for `wasm32-unknown-unknown`. OIP calls
it through named exports (`oip_interface`, `oip_init`, `oip_run_task`) and it
calls OIP through imports from the module `oip` (`now_ns`, `fault`). In Rust an
export needs an unmangled symbol, `#[unsafe(no_mangle)]` or
`#[unsafe(export_name)]`, and calling a foreign function is an `unsafe`
operation. The workspace lint rejects both; this was checked by building them.

How does the wrapper get its exports and imports?

## Decision Drivers

* **IronPLC stays free of `unsafe` everywhere else.** The exception, if any,
  must not spread.
* **A reviewer can see all of it at once.** Whatever is `unsafe` should be
  small and in one place.
* **One toolchain.** The wrapper is built by Cargo from a build script, with
  the compiler that builds everything else.

## Considered Options

* Allow `unsafe_code` in the wrapper crate's FFI module only.
* Keep the crate lint-clean by taking the shims from a third-party proc macro
  that wraps the `unsafe`, as `ctor` does.
* Write the shims in WAT or C and link them with a safe Rust core.

## Decision Outcome

Chosen option: "Allow `unsafe_code` in the wrapper crate's FFI module only",
because it keeps the `unsafe` small, in one file, and in Rust. Decided by
Garret.

* `compiler/oip-module/src/ffi.rs` opens with `#![allow(unsafe_code)]`. It is
  the only module in IronPLC with that allowance, and it is compiled only for
  `wasm32`.
* It holds thin shims and nothing else: the exports, the import
  declarations, and the two statics whose addresses the module exports. Each
  `unsafe` item carries a `SAFETY` comment. Every decision is made in the safe
  code the shims call (`controller::Instance`), which is tested on the host.
* The workspace lint, and the rule against `#[allow(unsafe_code)]`
  everywhere else, are unchanged.

### Consequences

* Good, because the module's boundary with OIP is visible in one short file.
* Good, because nothing outside that file changes, and the rest of the crate
  is tested on the host without Wasm.
* Bad, because IronPLC is no longer entirely free of `unsafe`; the exception
  has to be policed in review, since the lint cannot tell this module from
  any other that adds the same allowance.

### Confirmation

`ironplc-oip`'s tests check the composed module's exports, imports and memory
(REQ-OIP-oip-030 to REQ-OIP-oip-033) and run it in a WebAssembly runtime
against the VM (REQ-OIP-oip-034). A search for `allow(unsafe_code)` in
`compiler/` finds only `oip-module/src/ffi.rs`.

## Pros and Cons of the Options

### Allow `unsafe_code` in the FFI module only (chosen)

* Good, because it is a handful of lines in one file.
* Bad, because it is an exception to a rule that had none.

### A third-party proc macro that wraps the `unsafe`

* Good, because the crate would keep the lint as it is.
* Bad, because no maintained crate emits raw named Wasm exports and imports
  without wasm-bindgen's command-line post-pass, so IronPLC would write or
  adopt one, and the `unsafe` would only move out of sight.

### Shims in WAT or C

* Good, because the Rust would stay free of `unsafe`.
* Bad, because the build would need a second toolchain and a link step
  between two languages.
