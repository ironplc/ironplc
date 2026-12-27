# The Editor Reaches an OIP Live View Only Through DAP

status: proposed
date: 2026-12-26

## Context and Problem Statement

A team's vendor code is tested, unchanged, against a simulated plant in CI:
IronPLC compiles it to a controller module, and the Open Industry Project
(OIP) simulator's project tests run it against a scene, headless, in simulated
time. When a test fails, the user opens it in live view: from VS Code, they
watch the program running inside OIP, with values beside the source, at the
moment the test failed
([Plant Tests for Unchanged Vendor Code, with Live View in OIP](../design/oip-live-view.md)).
Live view needs F5 with an OIP launch configuration, a toolbar that pauses,
resumes and steps the simulation, values beside the variables in the source
that update several times a second while the line runs, forces for the
replayed test inputs, and a way to step the simulation to a time.

OIP has no Debug Adapter Protocol (DAP) support. Its live link is an HTTP
service: a client loads a module, streams values, forces them, and controls
the simulation. IronPLC's own debugger launches programs in IronPLC's VM
(`ironplcvmd`) and speaks DAP. It will gain forcing through the custom
requests `ironplc/forceVariable`, `ironplc/unforceVariable` and
`ironplc/unforceAll` and the event `ironplc/forcesChanged`
([Writing and Forcing Variables in the Debugger](https://github.com/ironplc/ironplc/pull/3042),
under review), and the members of structures, arrays and function block
instances through DAP's `variables`
([Variable Inspection Model](../design/variable-inspection-model.md)).
[Variable History](../design/variable-history.md) shows a program's variables
with sparklines, for Run Program and the debugger, through two requests of its
own.

In VS Code, the Variables panel and DAP's inline values fill in only while the
debuggee is stopped. Live view needs values while the line runs.

How does the editor reach a live view?

## Decision Drivers

* **One editor surface for both debuggers.** What the editor builds for a live
  view (values in the source, force markers, the replay) should work with
  IronPLC's own debugger, and what the debugger gains (forcing, members)
  should reach live view, without being built twice. IronPLC does not set out
  to rebuild a vendor's tools; it builds on what DAP offers.
* **Values while running.** Values update while the simulation runs, not only
  when it is paused.
* **What VS Code users expect.** F5 starts it, the debug toolbar controls it,
  Restart sends the program again, Stop ends it.
* **No new process.** The live link is a local HTTP service; anything between
  the VS Code extension and it is a part to ship, find and keep running.
* **Testable without OIP.**

## Considered Options

* A debug session whose adapter runs in the VS Code extension and is the only
  part that talks to OIP. The editor uses standard DAP, plus IronPLC's own
  DAP requests and events for what DAP lacks: values while running, forcing,
  stepping to a time.
* A debug session for the lifecycle and the toolbar only, with the editor's
  values and forces going to the live link directly.
* Standard DAP only, values included.
* No debug session: commands, a status bar and buttons of IronPLC's own.
* A separate debug adapter process that talks to the live link.

## Decision Outcome

Chosen option: "A debug session whose adapter is the only part that talks to
OIP", because the editor then depends only on DAP, which IronPLC's own debugger
also speaks, and it gives F5 and the debug toolbar with no new process.

* The session is its own debug type, `ironplc-oip`, beside the `ironplc` type
  that runs `ironplcvmd`. Its adapter runs inside the VS Code extension.
* Standard DAP carries `launch`, `pause`, `continue`, `next` (one physics
  step), `restart` (send the program again) and `disconnect`, and, while the
  simulation is paused, `scopes`, `variables` and `evaluate`.
* IronPLC's own DAP messages carry the rest, and wherever the debugger has a
  message for something, the adapter uses that one: the forcing design's
  requests and its `ironplc/forcesChanged` event for forces, and Variable
  History's `ironplc/variableList` and `ironplc/variableHistory`. What is new,
  the `ironplc/values` event for values while running, `ironplc/stepUntil` to
  step to a time, and the `ironplc/liveState` event for the connection and
  faults, is named for what it does, not for OIP, so `ironplcvmd` can
  implement it.
* Variables are named by their `evaluateName`, an access path qualified by
  program instance.
* `setBreakpoints` answers every breakpoint unverified, until OIP can pause a
  simulation inside a scan.

### Consequences

* Good, because the editor's features work with any adapter that implements
  the same messages, and the forcing design's marks, Variable History, and
  members shown through `variables` reach live view with no new editor code.
* Bad, because IronPLC's own debugger can implement the new messages only once
  the container records program instance names, so that it names a variable
  `Line.Eye` as a live view does.
* Good, because F5, the debug toolbar, Restart and Stop work as in every
  VS Code debugger, and values update while the line runs.
* Good, because there is no adapter binary to build, ship or locate.
* Good, because the editor side is tested against a fake DAP session, and the
  adapter against a fake live link.
* Bad, because IronPLC defines DAP messages of its own, which only its
  adapters understand.
* Bad, because a debug toolbar shows a session whose breakpoints never bind,
  which the adapter has to explain.

### Confirmation

The VS Code extension's tests check that no part but the adapter sends a
request to the live link, drive the editor side against a fake DAP session,
and drive the adapter against a fake live link: a pause in OIP produces a
`stopped` event, `next` sends one step, `restart` rebuilds and reloads,
`disconnect` releases IronPLC's forces, and `setBreakpoints` answers
unverified.

## Pros and Cons of the Options

### The adapter is the only part that talks to OIP (chosen)

* Good, because the editor depends on DAP alone.
* Good, because the adapter is TypeScript that does not import `vscode`, and
  counts towards the VS Code extension's coverage threshold.
* Bad, because DAP's view of a stopped debuggee (threads, frames) has to be
  given a meaning for a simulation: one thread, one frame without source.

### A debug session for the lifecycle only

The editor's values in the source and its forces would talk to the live link
directly, beside the session.

* Good, because it needs no messages of IronPLC's own.
* Bad, because everything built on the live link works only with OIP:
  IronPLC's own debugger would need its own values display and forcing, and
  what the debugger gains would not reach live view.

### Standard DAP only

Values would reach the Variables panel and inline values by reporting the
debuggee stopped at every sample, or by `invalidated` events while stopped.

* Good, because it needs no messages of IronPLC's own.
* Bad, because VS Code shows DAP values only while stopped: a stop for every
  sample would make the toolbar flicker between pause and continue, and move
  focus, several times a second.
* Bad, because DAP has no request to force a value or step to a time.

### No debug session

* Good, because nothing pretends to be a debugger.
* Bad, because F5 and the debug toolbar would not work; a toolbar of our own
  would have to copy them, and nothing would be shared with the debugger.

### A separate adapter process

* Good, because the adapter could be shared with another editor.
* Bad, because it is a binary to build for every platform, ship and locate,
  only to forward HTTP requests the VS Code extension can make itself.
