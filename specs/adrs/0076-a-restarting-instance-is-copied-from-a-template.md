# A Restarting Instance Is Copied from a Template of Its Initial State

status: accepted
date: 2026-12-18

## Context and Problem Statement

A function block instance that a function or method declares in `VAR` or
`VAR_TEMP`, or that a function block or program declares in `VAR_TEMP`,
starts again on every call, in its initial state (REQ-LOW-codegen-202). The
bytecode backend gives each one a static run of the data region
([ADR-0068](0068-a-bodys-structures-and-arrays-have-static-storage.md)), and
its prologue zeroed the run and then stored every starting value, one store
for each field and element, at the head of every call.

That code grows with the instance, and is repeated in every POU that
declares one. A block that holds tables makes it large: AstroBROT's
`FB_IAU2000B` holds eleven `ARRAY[1..77] OF LREAL` constant tables, and the
blocks that hold it took about 22 KB of stores to start. A test method that
declares three or more of them passed 64 KB, past which a function's offsets
no longer fit the 16 bits the line map and jumps give them
([issue 2906](https://github.com/ironplc/ironplc/issues/2906)), so 4 of
AstroBROT's 17 test suites failed to compile.

How does a restarting instance reach its initial state without code in
proportion to its size in every POU that declares one?

## Decision Drivers

* **Code once, not once per declaration.** The stores for one initial state
  should be emitted once, whatever number of POUs declare such an instance.
* **No VM or container change.** The existing instructions should do it.
* **Every part of the initial state**, the headers of the strings it holds
  included.
* **Memory**: the data region already holds a run for every restarting
  instance (ADR-0068), which matters on small targets.

## Considered Options

* A template of each initial state, copied over the instance at the head of
  every call.
* A function for each initial state that takes the instance's offset and
  stores its starting values relative to it.
* The stores in each prologue, as before.

## Decision Outcome

Chosen option: "A template of each initial state", because it needs no new
instruction, covers the strings' headers, and makes each call one copy.

* Before any body is compiled, the instances whose run is a whole number of
  slots are grouped by their block and the constant starting values the run
  reaches at a data offset. Each group has one **template**: a run of the
  data region laid out as the instance's run is, after the runs laid out so
  far, and an array descriptor that sizes it.
* Each template has a function of its own, with the function ids after every
  POU's, that writes the headers of the strings the template holds and
  stores its starting values. `init` calls each one once, first.
* At the head of every call, the prologue stores the instance's offset in its
  slot, copies the template over the instance's run with `COPY_REGION`, and
  stores again the offsets of the instances, strings, structures and arrays
  its fields hold, which the copy left pointing into the template. Any
  starting value the template does not hold is stored after the copy.
* An instance whose run is not a whole number of slots, which a string can
  make it, keeps the stores in its prologue: `COPY_REGION`'s descriptor sizes
  a copy in slots.

### Consequences

* Good, because each initial state is stored by one function, so no
  prologue grows with the instance: the largest function in AstroBROT's
  test suites fell from 47 KB to under 9 KB, and all 17 suites compile.
* Good, because a call copies the run instead of running a store for each
  field and element.
* Good, because no VM or container change was needed.
* Bad, because each template is a run of the data region the size of the
  instance, kept for the life of the program: one for each distinct initial
  state, on top of the run of each instance. AstroBROT's largest suite grew
  from 665 KB to 711 KB.
* Bad, because `init` calls a function for each template, so a program with
  a template needs a call depth of at least 2.

### Confirmation

`compile_local_instance_template.rs` checks that two methods declaring
instances that start alike share one template, and that different starting
values take one each. `end_to_end_local_instance.rs` runs instances that
start from templates, nested instances and a standard block's hidden state
included, over two scans.

## Pros and Cons of the Options

### A template of each initial state (chosen)

* Good, because the initial state is built once, by the same stores the
  prologue would emit.
* Good, because a copy brings the strings' headers with it.
* Bad, because the template takes memory.

### A function for each initial state, given the instance's offset

The function would zero the run and store each starting value at an offset
it adds to the one it is given.

* Good, because it takes no memory beyond the function.
* Bad, because the instruction that writes a string's header takes its
  offset as an operand, so a string's header could not be written at an
  offset known only when the program runs without a new instruction.
* Bad, because every call runs a store for each field and element.

### The stores in each prologue

* Good, because it needs nothing new.
* Bad, because the code grows with the instance in every POU that declares
  one, which is what failed.

## More Information

A string the template's instance holds with a starting value other than the
empty string is still stored by a statement the backend does not emit yet
(P9999), as before this decision.
