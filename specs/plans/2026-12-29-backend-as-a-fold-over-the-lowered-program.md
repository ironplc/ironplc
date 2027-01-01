# Plan: Make the bytecode backend a fold over the lowered program (second pass)

This is a proposal, written to be agreed before code. It repeats, on `main`
at 0.267.0, the analysis first made on 2026-10-26: can `ironplc-codegen` be
made smaller in a way that makes a WebAssembly backend simpler to write and
unable to disagree with the bytecode backend? 429 commits landed in between.
The October version of this file is in the branch's history.

## Summary

- **The seam held.** The IR is almost the same as in October: one new
  expression kind, ten more intrinsics, and an `Index` that carries its
  array's shape. Every language feature added since (unions aside, which
  are proposed) reached the backend through nodes that already existed.
- **The backend did not hold.** `ironplc-codegen` grew by 35%, about 5,900
  lines, and none of that is instruction encoding. All of it is in the three
  places the October analysis named: accommodating the VM, recognizing
  patterns in the lowered program, and addressing.
- **One cause now dominates.** The VM still copies a function block's fields
  into shared slots around every body
  ([issue 2120](https://github.com/ironplc/ironplc/issues/2120)). The code
  that works around the copy has grown from about 1,000 lines in 6 modules to
  about 3,200 in 14, and the workaround now compiles an inherited method
  again for each block that inherits it and calls it on its own instance.
  Three language features already wait on the issue.
- **A divergence exists already, inside the one backend.** Which subscripts
  of an array trap depends on how the array is nested, because the position
  of an element is computed in three places by two rules
  ([Finding 3](#3-three-implementations-of-an-elements-position-and-two-rules)).
  I ran both cases to confirm it. A WebAssembly backend written from the IR
  would follow a third reading.
- **The pointer design moves the goalposts.** The approved design
  [Pointers and the Bytes of a Value](../design/pointer-memory-model.md)
  makes the bytes of a value, the address a pointer holds and the table of
  objects a reference can name part of what a program means. Nothing
  target-neutral computes any of them yet, and the bytecode backend has not
  built its table yet. This is the moment to put them in the right crate.
- **There is a larger lever than the October plan had.** The VM's built-in
  operations are about 3,700 lines of Rust. The OIP work already compiles a
  Rust crate to WebAssembly and embeds it in `ironplcc`. A WebAssembly
  backend can therefore call the same Rust functions the VM calls, and the
  133 intrinsics and the standard function blocks stop being a place where
  two backends can differ.

The proposal keeps October's direction, a backend is a fold over the IR, and
changes its order: fields in place first, because everything else in the
backend is now built on the copy.

## Measurements

Non-test lines (`wc -l` of `src/**/*.rs`, leaving out `tests.rs`,
`*_tests.rs`, `tests/`, `spec_conformance*` and `test_support*`). October is
commit `445abf55`, the merge of
[pull request 2507](https://github.com/ironplc/ironplc/pull/2507),
re-measured with the same filter. The October file used a looser filter, so
its totals are not comparable with these.

| Crate | October | Now | Change |
|---|---|---|---|
| `ironplc-ir` | 6,668 | 6,991 | +5% |
| `ironplc-lowering` | 6,589 | 9,740 | +48% |
| `ironplc-codegen` | 16,769 | 22,625 | +35% |
| `ironplc-vm` | 10,137 | 13,252 | +31% |

Lowering's growth is the healthy kind: `SEL` and `MUX` of aggregates, edge
inputs, `EN` and `ENO`, comparison chains and omitted inputs are each
desugared once, for every backend.

`ironplc-codegen` by area:

| Area | Files | October | Now |
|---|---|---|---|
| Emission of lowered bodies | `body/*.rs` | 4,479 | 6,462 |
| Layout | `layout/*.rs` | 2,807 | 4,400 |
| Addressing a place | `access.rs`, `compile_place.rs`, `compile_array.rs`, `compile_array_struct.rs`, `compile_struct.rs`, `compile_struct_init.rs`, `compile_string_place.rs`, `compile_subscript.rs`, `compile_partial_access.rs`, `compile_element_region.rs`, `instance_arrays.rs` | 2,400 | 3,202 |
| Context, drivers, calls | `compile.rs`, `compile_*.rs` not listed above, `held_instances.rs`, `body_order.rs`, `method_calls.rs`, `function_directory.rs`, `debug_names.rs` | 2,827 | 4,211 |
| Instruction encoding and its checks | `emit.rs`, `optimize/*.rs`, `stack_balance.rs`, `call_graph.rs`, `source_lookup.rs` | 3,794 | 3,816 |
| Capability checks | `execution.rs` | 380 | 436 |

Other counts:

| Measure | October | Now |
|---|---|---|
| Expression kinds, statement kinds in the IR | 13, 13 | 14, 13 |
| `Intrinsic` variants | 123 | 133 |
| Standard function block ids the VM runs natively | 19 | 29 |
| Sites in the backend that raise a diagnostic | 133 | 162 |
| ...of which P9998 (`internal_error`) | 67 | 90 |
| Predicates that ask "can this be emitted?", and their call sites | 19, 70 | 23, 99 |
| `same_span` comparisons in `body/` | 8 | 10 |
| Fields of `CompileContext` | 27 | 30 |
| `REQ-LOW-codegen-*` requirements in the Lowered Program design | 42 | 67 |
| End-to-end test files, all in `codegen/tests/it` | 181 | 276 |

## What became of October's proposals

| October | Proposal | Now |
|---|---|---|
| A1 | Remove `NarrowWidth::B32` | Not done |
| A2 | The flat position of an array element in the IR | Started: an `Index` now carries its array's element type and bounds (REQ-LOW-ir-207). The position and its check are still the backend's, now three times over (Finding 3) |
| A3 | Trap codes in `ironplc-ir` | Not done. The VM gained six trap kinds |
| A4 | One debug classification of a type | Half done: every surface, the test harness included, now reads values through `ironplc-vm-variables`. That crate depends on the VM, so it is one decoder, not one a second backend shares |
| B1 | Delete the predicate walk | Not done; it grew |
| B2 | Output and result temporaries have storage | Not done. The program that trapped now runs another way: the caller reads the callee's slot through a reference made from a constant slot number (REQ-LOW-codegen-234). Temporaries lowering keeps for a `Store` do have storage (REQ-LOW-lowering-219) |
| B3 | Setup first, then `init` in the IR's order | Not done; the regrouping grew from 550 lines to about 1,600 (Finding 4) |
| B4 | One type vocabulary | Started: the store that narrowed by its target's type is gone from `Assign`. `untruncated` in `body/fb_call.rs`, `VarTypeInfo` (53 uses) and `ParamPassing` (22) remain |
| B5 | One address model | Not done. `ArrayShape` and `field_slots` each centralised one piece; two more addressing modules were added |
| B6 | Scratch for string operands in the layout | Not done; a second site now extends the data region after the layout is installed (`body/template.rs`) |
| C1 | Lowering generates the standard blocks ([issue 2288](https://github.com/ironplc/ironplc/issues/2288)) | Not done; the native set grew by ten |
| C2 | Fields in place ([issue 2120](https://github.com/ironplc/ironplc/issues/2120)) | Not done; three features wait on it |
| C3 | A body's aggregates get storage | Done ([ADR-0068](../adrs/0068-a-bodys-structures-and-arrays-have-static-storage.md)). `body/slot_copy.rs` survives for one case |
| C4 | Size each temporary string buffer ([issue 2118](https://github.com/ironplc/ironplc/issues/2118)) | Not done |
| D1 to D3 | The suite in a neutral crate, with expected failures | Not done. `compile_on_every_backend` is still a stub |

## Findings

### 1. The IR is still close to its minimum

Two months of features changed the IR by one node (`Store`, which keeps a
value used twice in a temporary), ten intrinsics, and behaviour policies on
variants that already existed. That is the design working: lowering absorbed
the features. The October conclusion stands. The IR does not need to lose
anything; it needs the additions in the [Architecture](#architecture), most
of which give back information lowering already has and discards.

### 2. The field copy is now the dominant cost

The VM copies an instance's fields into slots that belong to the block
before a body runs and back after. A body can reach only its own block's
slots. Every feature involving an instance has been built around those two
facts:

| Module | Lines | What it does because of the copy |
|---|---|---|
| `held_instances.rs`, `layout/field_storage.rs`, `body/nested_instance.rs` | 657 | A field must fit one slot to be copied, so an instance, structure, array or string a field holds lives elsewhere and the slot holds its offset |
| `layout/copies.rs`, `method_calls.rs` | 533 | A method a block inherits reaches fields in the declaring block's slots, which the inheriting block's body cannot reach. So the backend compiles the method's body again for each inheriting block that calls it on its own instance (REQ-LOW-codegen-222) |
| `body/static_place.rs` | 470 | A prologue cannot reach a nested instance through slots, so it stores starting values at data offsets it works out when it compiles |
| `body/instance_path.rs` | 141 | `init` runs in no body, so it fills in a block's copy slot by hand to reach a nested place |
| `body/template.rs` | 251 | The template itself would stay. What the copy adds: after a template is copied over an instance, every offset its fields hold points into the template and is stored again |
| `body/instance_copy.rs`, `body/slot_copy.rs` | 321 | Copying an instance field by field, following the offsets |
| `compile_fb_call.rs`, `body/fb_call.rs`, `body/method.rs` | 670 | Pushing the instance once, storing inputs through it, and a second calling convention for `THIS^` and `SUPER^` that copies nothing |
| `instance_arrays.rs` | 111 | Arrays of instances, laid out only where a slot can reach them |

That is about 3,200 lines in 14 modules that exist for the copy or are
shaped by it, against about 1,000 in 6 in October. It leaves out the parts
of `layout/region.rs`, `layout/calls.rs`, `body/prologue.rs` and
`body_order.rs` that serve it.

A WebAssembly backend needs none of it. A body takes the address of its
instance, a field is at an offset from it, a nested instance is inline, and
an inherited method runs on any instance whose type begins with its block's
fields (REQ-LOW-ir-176).

Three things follow.

- **It is where the two backends will differ most.** The differences
  [ADR-0062](../adrs/0062-a-body-works-on-its-instances-fields-in-place.md)
  lists (a reference to a field, writes before a trap) are joined by
  programs the bytecode backend now refuses on purpose and a WebAssembly
  backend would run: a method called through a pointer, `THIS` as a value,
  a call of an instance through a pointer (the comments on issue 2120, and
  `end_to_end_method_call_receivers.rs`, `end_to_end_this_value.rs`,
  `end_to_end_deref_fb_call.rs`).
- **It compounds.** Each feature of the last two months added a module to
  the table, and the next gap is already marked: an inherited method whose
  variables or result are not elementary values or strings has no copy laid
  out, so a call of it on the calling body's own instance is P9999
  (`layout/copies.rs`).
- **The pointer design depends on it.** The design says a pointer to a
  field of a function block "names a copy that every instance shares" and
  leaves that to issue 2120. The table of objects it requires records where
  each variable is stored, so building that table before the storage of a
  field changes means building it twice.

### 3. Three implementations of an element's position, and two rules

REQ-LOW-codegen-099 says an `Index` traps when the position its subscripts
give lies outside its array. The backend computes that position in three
places:

| Site | Used for | What is checked |
|---|---|---|
| `compile_array.rs::emit_flat_index` | A load or store of an element | For an array of arrays, the subscripts of every `Index` on the path together, against the whole flattened array (REQ-LOW-codegen-215) |
| `compile_element_region.rs::emit_checked_position` | A copy of a structure or array inside another | Each array against its own length (REQ-LOW-codegen-218) |
| `body/static_place.rs::position` | A starting value at constant subscripts | Each `Index` against its own dimensions |

I ran three programs on 0.267.0, each reading an element one past an inner
bound through a variable subscript:

| Declaration | Read | Result |
|---|---|---|
| `rows : ARRAY[1..3] OF Row`, `Row : ARRAY[1..4] OF INT` | `rows[1][5]` | The value of `rows[2][1]`; no trap |
| `grid : ARRAY[1..3, 1..4] OF INT` | `grid[1, 5]` | The value of `grid[2, 1]`; no trap |
| `recs : ARRAY[1..2] OF Rec`, `Rec.m : ARRAY[1..2] OF INT` | `recs[1].m[3]` | Trap V4005, array index out of bounds |

The second row is what
[ADR-0023](../adrs/0023-array-bounds-safety.md) chose: one check of the flat
position, which it calls enough for memory safety and admits lets a wrong
combination of subscripts land inside the array. The first row extends that
choice across two `Index` projections (REQ-LOW-codegen-215). The third
does not, and for a copy of an aggregate the design requires that it does
not (REQ-LOW-codegen-218). Both are written as requirements of the bytecode
backend.

A WebAssembly backend that reads the IR finds two `Index` projections on
`rows[1][5]`, each carrying its own bounds, and would most naturally check
each: a third answer. And the first row is not a fold. To check
`rows[1][5]` against the whole array, a backend must gather the subscripts
of a chain of projections and treat them together, which is recognizing a
pattern.

This is the hazard October's A2 described, arrived. Which rule is right is
a decision for a person ([Decisions](#decisions)); that there is one rule,
in one place, is the architecture.

### 4. Lowering discards two structures and the backend rebuilds them

**Starting values.** Lowering reads each completed initializer into a tree
(`lowering::initial_value::InitialValue`: scalars, strings, references,
arrays, structures, and expressions where the source wrote one) and then
flattens it into one `Assign` per element. The backend then works backwards:

- `body/init.rs` and `body/prologue.rs` regroup the statements by the
  declaration each stores into, to interleave them with setup;
- `body/static_place.rs` decides which stores have a constant value at
  constant subscripts;
- `body/template.rs` groups instances by block and by those constant values,
  to build one image of each initial state
  ([ADR-0076](../adrs/0076-a-restarting-instance-is-copied-from-a-template.md));
- `kept` and its relatives decide which zero stores to drop.

Those four modules are 1,583 lines, most of them spent recovering a tree
lowering held. ADR-0076 exists because the blocks that hold one library
type took about 22 KB of stores to start. A WebAssembly
backend wants the same thing the template is: an image, which for it is a
data segment and costs no code at all.

**Source statements.** Lowering holds each body as a list of source
statements, each with its span and the lowered statements it became
(`Statements::Lowered`), and flattens it when it finishes the program. The
backend re-derives the groups by comparing spans: to label a P9999
(`emit_body`), to find a call and its output stores (`fn_call.rs`), to find
a function block call and its input stores (`fb_call.rs`), and since the
debugger learned to step by line, to tell a source `IF` from an `If`
lowering made for an assignment (`encloses_statements` in `body/stmt.rs`).
REQ-LOW-lowering-063 gives every statement its source span so that a backend
can build a line map; the span is now also the only record of which
statements belong together. Every backend that produces a line map needs
the same answer.

### 5. Calls are still reconstructed, now with two conventions

`body/fn_call.rs` (643 lines) still recovers a call from a run of statements
and reads each output from the callee's own slot, because the temporaries
the IR passes have no storage. The program that trapped in October was
fixed by reading that slot through a reference built from a constant slot
number, which the VM checks against the program's scope and not the body's.
So an output is now read through a reference that names the callee's
variable, the pointer design has to list every output in its table of
objects for that reason, and the IR's meaning (the callee writes through
the reference the call passes) is still not what runs.

The predicate walk is unchanged in kind and larger: 23 predicates, 99 call
sites, each unsupported case still coded once as `false` and once as an
internal error.

### 6. The native surface a second backend must reproduce grew

- **Standard function blocks.** The VM ran 19 natively in October and runs
  29 now: counters at `INT` and `WORD`, timers that count a signed or an
  unsigned `TIME`, and `F_TRIG` with or without a first-call edge.
  `vm/src/intrinsic.rs` went from 705 lines to 970. A behaviour policy that
  selects a standard block now selects a second native implementation.
- **Intrinsics.** 133, of which the string conversions, BCD and signed
  `SHR` carry policies: `STRING_TO_*` alone reserves a block of 128
  function ids.
- **Where a policy is defined.** The canonical enum of each behaviour
  policy is in `ironplc-container`, the bytecode file format, because its
  discriminant is an offset into a block of function ids. The parser, the
  analyzer and lowering depend on that crate to name a policy, and the IR
  holds a second copy. A rule of the language is defined by one target's
  encoding of it.

The October plan called the intrinsics "the irreducible per-backend
surface". That was wrong: see
[One runtime library](#one-runtime-library-for-both-targets).

### 7. Bytes, addresses and the object table are meaning now

[ADR-0089](../adrs/0089-every-access-through-a-reference-is-checked-when-it-runs.md),
[ADR-0090](../adrs/0090-a-pointer-names-a-variable-and-a-byte-in-it.md),
[ADR-0091](../adrs/0091-a-pointer-to-a-calls-variable-is-checked-when-it-is-followed.md)
and [ADR-0073](../adrs/0073-a-union-is-a-type-of-the-lowered-program.md)
(proposed) decide that:

- each value has bytes, laid out by rules the design states (packing, the
  zero after a string, padding that reads 0);
- a pointer is a variable and a 32-bit address, a program can subtract two
  pointers, compare them, and store one in a `DWORD`;
- every access through a reference is checked against a table of the
  objects a reference can name.

All three are observable by a program, so two backends must agree on them
exactly: the size and offsets of every type, the address of every object
whose address is taken, and which objects are in the table. The design says
so: "A backend must also give each value the bytes above, whatever its own
layout is."

Today:

- the size of a type is computed in lowering for `SIZEOF`
  (`lowering/src/sizeof.rs`), which refuses a structure;
- the table's format and load-time check are in `ironplc-container` and the
  VM, in terms of slots and runs of the data region;
- the backend does not build a table yet;
- the IR has no pointer arithmetic, no typed access through a pointer and
  no byte copy, which the design says it needs.

If the bytecode backend computes the bytes, the addresses and the table from
its own layout, a WebAssembly backend must reproduce that computation from a
different layout and arrive at the same numbers. If `ironplc-ir` computes
them from the type table and the lowered program, both backends read them.

There is a second consequence. The design keeps every element and field in
an 8-byte slot in the VM and translates each access through a pointer to the
slot that holds the byte (ADR-0090, point 4). WebAssembly would hold the
bytes as the design lays them out, with no translation. So the two backends
agree on byte-level behaviour only as far as the VM's translation is exact,
for every type, including the open questions the design lists (what the
bytes after a string's first zero read as). That is a decision already made
this month; it is raised again under [Decisions](#decisions) only because
issue 2120 must choose the VM's storage for instances anyway.

### 8. The contract document is absorbing one backend's accommodations

[Lowered Program](../design/lowered-program.md) is what a backend author
reads to learn what a node means. Its `codegen` requirements went from 42 to
67. 26 were added, and 21 of those begin "The bytecode backend...". They sit
beside the rules every backend must follow (REQ-LOW-codegen-214, 217, 233
and 236 are such rules, with the same slug). A reader cannot tell a rule of
the language from a workaround for the copy, and Finding 3 shows a
workaround changing what a rule means.

### 9. The suite is larger and no more shareable

276 end-to-end files, all still under `codegen/tests/it`. The harness reads
values through `ironplc-vm-variables`, which is right as an idea (find a
variable by name, read a value) and VM-bound as a crate. 15 of the files
assert a P9999 from the bytecode backend and 14 match the VM's `Trap` enum;
several of the P9999s are the deliberate refusals of Finding 2, which a
second backend must not copy.

## Architecture

### The principle is October's

A backend is three functions: a layout computed once, a fold that emits one
node at a time with no lookahead and no predicate twin, and a check of the
execution model. A target optimization may recognize a shape; the suite must
pass with it off. What is new is what has to be true of the VM and the IR
before the bytecode backend can be that.

### Fields in place first, decided with the object table

Issue 2120 is the keystone. It deletes the modules of Finding 2, unblocks
the three features that wait on it, and is the storage decision the object
table records. It should be designed together with the table, and it should
land before another feature is built on copy slots.

With fields in place:

- a body receives its instance; a field is at an offset from it;
- an instance, structure, array or string a field holds is inline, so
  `held_instances`, the offsets stored again after a template copy, and the
  field-by-field instance copy go: a copy of an instance is a copy of its
  run;
- an inherited method is compiled once;
- `init` and a prologue reach any place the way a body does;
- `FbCall` is "push the instance, call", and the stores of its inputs are
  the `Assign`s they are in the IR.

### One runtime library for both targets

The operations behind the intrinsics and the standard blocks are Rust in
the VM: `builtin.rs`, `string_ops.rs`, `str_to_num.rs`, `str_to_real.rs`,
`num_to_str.rs`, `temporal_to_str.rs`, `bcd.rs` and `intrinsic.rs`, 3,694
lines. Most are already functions of values and byte slices (`bcd::decode`,
`scan_f64`, `num_to_str`, `ton(instance, time, count)`); `builtin::dispatch`
is the part that knows the operand stack.

[ADR-0080](../adrs/0080-the-oip-controller-module-wraps-the-vm.md) already
builds a Rust crate for `wasm32-unknown-unknown`, embeds it in `ironplcc`,
and adds a program to that module with `wasmparser`. The same mechanism
gives a WebAssembly backend a runtime:

- a `no_std` crate, `ironplc-runtime`, holds each operation as a function of
  values and byte slices, with no interpreter state;
- the VM calls it natively;
- the WebAssembly backend emits calls to the same functions, compiled to
  WebAssembly once and merged into each module as the OIP wrapper is.

Then the string functions, the parsing and printing of numbers, every
policy alternative, `EXPT` and BCD run the same source on both targets.
Until issue 2288 lands, the standard blocks agree the same way, which
removes October's rule that WebAssembly must wait for 2288 before it
supports a function block.

The real functions are the one exception. The VM takes `SIN`, `LN` and the
rest from the platform's maths library through `std`, and the same Rust
source compiled to WebAssembly takes them from another. The tolerance of
REQ-LOW-codegen-132 stays, unless the runtime crate uses one portable
implementation (the `libm` crate) on both targets. That would make the two
backends agree to the bit and would change the last bit of some results the
VM gives today.

Each backend still owns the mapping from an `Intrinsic` to a call, and may
inline a cheap one (`ABS`, `MIN`) when the suite shows it agrees.

### What the IR gains

Each item replaces something the backend computes or recovers today.

| Addition | Replaces | Finding |
|---|---|---|
| The position of an `Index` and the total it is checked against, as an expansion beside `expand_for` | Three implementations and two rules | 3 |
| Starting values as data: for each declaration, the tree lowering already reads, with statements only for an initializer that is an expression | `static_place.rs`, the regrouping in `init.rs` and `prologue.rs`, and the grouping half of `template.rs` | 4 |
| Source statements as groups: a body is a list of (span, lowered statements), as lowering holds it | Ten `same_span` comparisons and `encloses_statements` | 4 |
| The bytes of a type: size, alignment, the offset of each field and the stride of an array, by the rules of the pointer design | `SIZEOF`'s own table; a second table in each backend | 7 |
| The objects a reference can name, each with its address range | The table each backend would build from its own layout | 7 |
| Pointer addition, difference and comparison, a typed load and store through a pointer, and a byte copy, each with a rule in §3.10 | Operations the design requires and no node expresses | 7 |
| Trap kinds | The codes living in `compiler/vm` | October A3 |
| Behaviour policy enums defined once, in `ironplc-ir` or a crate of their own | The definition in `ironplc-container` and the copy in the IR | 6 |

`NarrowWidth::B32` is removed (October A1).

### What stays the backend's

Where each object's storage starts, which instruction expresses a node, the
operand stack and its checks, the peephole optimizer, the container and its
debug section, and the capability checks. For the bytecode backend that is
the 3,800 lines of encoding, a layout that assigns slots and run starts from
the IR's sizes, and a fold.

## Order of work

The October groups A to D are kept where they still apply; the order is new.

1. **Decide and land fields in place** (issue 2120), with the object table's
   storage model in the same design. Until it lands, a feature that needs a
   new module in the table of Finding 2 stops and says so.
2. **Extract the runtime crate** from the VM. Behaviour-preserving: the VM
   calls the same functions through a crate boundary.
3. **Give the IR what Findings 3, 4 and 7 list.** Each is a prefactor with
   its consumer in the bytecode backend: position (and the one rule), source
   statement groups, starting values as data, the bytes of a type, the
   object set.
4. **Make the backend a fold** (October's B1, B2, B4, B6). B5, one address
   model, is now mostly a consequence of step 1 and of the IR's byte layout,
   and is done last.
5. **Move the suite** (October's D1 to D3), with the variable-access API of
   `ironplc-vm-variables` split into a trait every backend's runtime
   implements and the VM's implementation of it. Tests that assert one
   backend's P9999 or the VM's `Trap` enum move to that backend's tests.
6. **Split the contract.** Requirements that begin "The bytecode backend"
   move to a design of the bytecode backend; Lowered Program keeps what a
   node means. Rules for every backend that carry the `codegen` slug are
   proven by the shared suite.
7. **Then the WebAssembly backend**, written as a fold from its first
   commit, on the runtime crate, the IR's layout and the shared suite.

Steps 2, 3, 5 and 6 do not depend on step 1 and can proceed beside it.
Issues 2288 and 2118 keep their place after the backend exists; with the
runtime shared, neither is needed for agreement.

A rough size for the result, from reading and not from building. The
modules of Finding 2 are 3,150 lines. The call reconstruction and the
predicate walk are about 1,200. `body/init.rs` and `body/prologue.rs` are
860 and would shrink, not go. That puts the backend near 17,500 non-test
lines from 22,625 before addressing is touched. Addressing is 4,240 lines
today (the addressing modules, `body/place.rs` and `body/aggregate.rs`);
if one address model over the IR's layout halves it, the backend is near
15,000. The encoding, 3,800 lines, does not change.

## Decisions

Each is a choice about what IronPLC promises, or a departure from recorded
text, so a person makes it.

1. **Fields in place before further instance features.** Options: do issue
   2120 now and hold features that would add to the copy's workarounds; or
   keep adding and pay later. The accommodation grew by about 2,200 lines in
   two months. *Recommendation: now.*
2. **How the VM stores what a field holds, and aggregates generally.**
   Issue 2120 must choose. Options: (a) keep 8-byte slots
   ([ADR-0026](../adrs/0026-structure-memory-layout.md)) with instances
   inline, and translate on access through a pointer, as ADR-0090 point 4
   decided; (b) hold each run of the data region as the bytes the pointer
   design defines, laid out by the IR, with loads and stores that state a
   width. Under (b) the VM and WebAssembly have one layout, no translation
   exists to get wrong, and an array of `BYTE` stops taking 8 bytes an
   element; it costs a container version and new instructions, and it
   supersedes ADR-0026 and that point of ADR-0090. *Recommendation: (b), as
   the long-term shape; if (a) stands, drive the translation from the IR's
   layout tables so it is not written by hand per type.*
3. **One rule for the position of an element.** Options: (a) each `Index`
   is checked against its own array, with ADR-0023's single flat check kept
   inside one multi-dimensional `Index`; (b) one flat check across every
   `Index` on a path, everywhere; (c) every subscript against its own
   dimension, which supersedes ADR-0023. Under (a), `rows[1][5]` traps where
   it reads a neighbouring row today. Under (b), `recs[1].m[3]` stops
   trapping. Under (c), `grid[1, 5]` traps too. *Recommendation: (a). It is
   what each node of the IR says, so a backend checks one projection at a
   time, and it is what REQ-LOW-codegen-218 already does.* What CODESYS and
   TwinCAT do in each case was not checked for this plan.
4. **A runtime crate shared by the VM and the WebAssembly backend.** For the
   intrinsics this is within what a backend decides. For the standard
   function blocks it is a fifth option
   [ADR-0060](../adrs/0060-lowering-generates-the-standard-function-blocks.md)
   did not weigh: one native implementation that every backend links. It
   meets "one implementation" and "no backend implements a block"; it does
   not make hidden state named fields. Options: use it as a bridge until
   issue 2288; or adopt it in place of 2288. *Recommendation: the crate now,
   as a bridge; decide 2288 afterwards on the debugger's needs alone.*
   Whether the crate also fixes one implementation of the real functions,
   which changes the last bit of some results, is part of this decision.
5. **Starting values are data in the IR.** The design says `init` stays a
   list of statements until `RETAIN` is designed. ADR-0076 already rebuilds
   the data in one backend. *Recommendation: amend the design; keep
   statements for initializers that are expressions.*
6. **The bytes of a type, and the objects a reference can name, are
   computed in `ironplc-ir`.** This amends REQ-LOW-lowering-027 (the type
   table holds no size): the byte size is the language's since ADR-0090;
   where a backend stores a value stays its own. *Recommendation: yes,
   before the bytecode backend builds its table.*
7. **Output and result temporaries have storage, and a callee writes through
   the reference the call passes** (October's decision 2). It now also
   retires REQ-LOW-codegen-234. *Recommendation: yes.*
8. **`compile` returns every diagnostic** (October's decision 4).
   *Recommendation: yes.*
9. **The suite and the variable-access trait move to a crate no backend
   owns** (October's decision 5). *Recommendation: before the WebAssembly
   crate exists.*
10. **Behaviour policies are defined outside the bytecode container.**
    *Recommendation: in `ironplc-ir`; the container maps each to its
    encoding.*

## Design doc references

- [Lowered Program](../design/lowered-program.md): §3.2 (starting values),
  §3.4 and §3.10 (`Index`, REQ-LOW-codegen-099, 215, 218), §3.8 (in-place
  calls, REQ-LOW-codegen-175 and 234), REQ-LOW-lowering-027 and 063, and the
  bytecode-backend requirements to move.
- [Pointers and the Bytes of a Value](../design/pointer-memory-model.md):
  the bytes of a value, the object table, "Other backends".
- [Value-Level Variable Access](../design/vm-variable-access.md): §1, the
  API to split into a trait.
- [OIP Controller Module](../design/oip-controller-module.md): the module
  shell a WebAssembly backend keeps.
- [End-to-End Test Observation](../design/end-to-end-test-observation.md),
  "Backends"; [Backend Guide](../steering/backend-guide.md).
- ADR-0023, ADR-0026, ADR-0060, ADR-0062, ADR-0068, ADR-0073, ADR-0076,
  ADR-0080, ADR-0089, ADR-0090, ADR-0091.

## File map

| File | Change | Step |
|---|---|---|
| `compiler/vm/src/vm.rs`, `frame_stack.rs`, `indirect.rs`; `compiler/container/src/object_table.rs` | Fields in place; the storage the table records | 1 |
| `compiler/codegen/src/held_instances.rs`, `method_calls.rs`, `compile_fb_call.rs`, `instance_arrays.rs`, `layout/copies.rs`, `layout/field_storage.rs`, `body/static_place.rs`, `body/instance_path.rs`, `body/nested_instance.rs`, `body/instance_copy.rs`, `body/slot_copy.rs` | Deleted, or reduced to pushing an address | 1 |
| `compiler/runtime/` (new); `compiler/vm/src/builtin.rs` and the seven modules beside it | The operations move; `dispatch` stays | 2 |
| `compiler/ir/src/lowered/` | Position expansion, source statement groups, starting values, type bytes, object set, pointer operations, trap kinds, policies; `NarrowWidth::B32` removed | 3 |
| `compiler/lowering/src/program.rs`, `init.rs`, `sizeof.rs` | Stop flattening; read sizes from the IR | 3 |
| `compiler/codegen/src/body/init.rs`, `prologue.rs`, `template.rs`, `mod.rs`, `fn_call.rs`, `stmt.rs` | Consume the data and the groups; predicates and reconstruction deleted | 3, 4 |
| `compiler/codegen/src/compile_array.rs`, `compile_element_region.rs` and the other addressing modules | One address model over the IR's layout | 4 |
| `compiler/test/` or `compiler/e2e/` | The end-to-end files, the harness, the variable-access trait, the expectation lists | 5 |
| `specs/design/bytecode-backend.md` (new), `specs/design/lowered-program.md`, `specs/steering/backend-guide.md` | The split | 6 |

## Tasks

- [ ] Agree the [Decisions](#decisions); record each in the design or an ADR
- [ ] Step 1: a VM design for issue 2120 that states the storage model and
      the object table together; then the VM, the backend deletions, and the
      tests in `end_to_end_method_call_receivers.rs`,
      `end_to_end_this_value.rs` and `end_to_end_deref_fb_call.rs` turned
      from P9999 into results
- [ ] Step 2: `ironplc-runtime`, with the VM's built-in tests moved onto it
- [ ] Step 3: one prefactor per IR addition, each with its conformance tests
      in `ironplc-ir` and its consumer in the bytecode backend; the program
      for `rows[1][5]` added to the suite under the rule chosen
- [ ] Step 4: delete the predicate walk; temporaries get storage; one type
      vocabulary; scratch in the layout; one address model
- [ ] Step 5: move the suite; expected-failure and expected-disagreement
      lists that fail when a listed test starts passing
- [ ] Step 6: split the requirements; `cd specs && just`
- [ ] Each step: `cd compiler && just`

## Alternatives considered

**Keep adding features and simplify before the second backend starts.** The
last two months measure what that costs: every instance feature added a
module to Finding 2, and one of them changed which subscripts trap. The
simplification gets larger and riskier the later it starts.

**Write the WebAssembly backend now and let it show what to share.** It
would expose the same list, at the cost of a second copy of each item
first, and it could not agree with the bytecode backend on the programs of
Finding 2 whatever it did.

**A shared backend driver.** As in October: the control flow of the targets
differs in kind, and the exhaustive match in each backend is the guard the
Backend Guide requires. The runtime crate and the IR's expansions share what is
common without it. Revisit once two folds exist to compare.

**Have the WebAssembly backend reproduce the copy.** It would agree with
the VM and carry the three differences ADR-0062 exists to remove.

## Not in this plan

Calls through an interface, sequential function charts, `RETAIN`, unions
beyond ADR-0073, and the WebAssembly backend itself.
