# An OIP Live View Is a Debug Session Whose Values Bypass DAP

status: proposed
date: 2026-12-26

## Context and Problem Statement

A team's TwinCAT code is tested, unchanged, against a simulated plant in CI:
IronPLC compiles it to a controller module, and the Open Industry Project
(OIP) simulator's project tests run it against a scene, headless, in simulated
time. When a test fails, the user opens it in live view: from VS Code, they
watch the program running inside OIP, with values beside the TwinCAT source,
at the moment the test failed
([Plant Tests for Unchanged TwinCAT Code, with Live View in OIP](../design/oip-live-view.md)).
The experience Garret decided asks for F5 with an OIP launch configuration, a
toolbar that pauses, resumes and steps the simulation, and values beside the
variables in the source that update several times a second while the line
runs.

OIP has no Debug Adapter Protocol (DAP) support. Its live link is an HTTP
service: a client loads a module, streams values, writes and forces them, and
controls the simulation. IronPLC's existing debugger launches programs in
IronPLC's own VM (`ironplcvmd`) and cannot attach to a module running in OIP.

In VS Code, the Variables panel and DAP's inline values fill in only while the
debuggee is stopped. The decided experience needs values while the line runs.

What does an OIP live view use DAP for, if anything?

## Decision Drivers

* **Values while running.** Values update while the simulation runs, not only
  when it is paused.
* **What VS Code users expect.** F5 starts it, the debug toolbar controls it,
  Restart sends the program again, Stop ends it.
* **No new process.** The live link is a local HTTP service; anything between
  the VS Code extension and it is a part to ship, find and keep running.
* **Testable without OIP.** The logic is tested against a fake live link in
  the VS Code extension's unit tests.

## Considered Options

* A debug session whose adapter runs in the VS Code extension and carries the
  lifecycle and simulation control; values are shown by the VS Code extension's
  own editor decorations.
* No debug session: commands, a status bar and the panel's title buttons.
* Everything through DAP, values included.
* A separate debug adapter process that talks to the live link.

## Decision Outcome

Chosen option: "A debug session whose adapter runs in the VS Code extension",
because it gives F5 and the debug toolbar with no new process, and leaves live
values to a display that works while the simulation runs.

* The session is its own debug type, `ironplc-oip`, beside the `ironplc` type
  that runs `ironplcvmd`.
* DAP carries `launch`, `pause`, `continue`, `next` (one physics step),
  `restart` (send the program again) and `disconnect`. While the simulation is
  paused, it also answers `scopes`, `variables` and `evaluate` from the same
  values the VS Code extension shows.
* Live values never go through DAP. Editor decorations read them from the
  VS Code extension's own model of what OIP reported.
* `setBreakpoints` answers every breakpoint unverified, until OIP can pause a
  simulation inside a scan.

### Consequences

* Good, because F5, the debug toolbar, Restart and Stop work as in every
  VS Code debugger.
* Good, because values update while the line runs, at the rate OIP streams
  them.
* Good, because there is no adapter binary to build, ship or locate.
* Good, because a later launch that replays a recording in IronPLC's VM, or
  line breakpoints once OIP supports them, fit the same debug type.
* Bad, because the VS Code extension keeps its own display of values beside
  the Variables panel, and both are filled from one model to stay consistent.
* Bad, because a debug toolbar shows a session whose breakpoints never bind,
  which the adapter has to explain.

### Confirmation

The VS Code extension's unit tests drive the adapter's logic against a fake
live link: a pause in OIP produces a `stopped` event, `next` sends one step,
`restart` rebuilds and reloads, `disconnect` releases IronPLC's forces, and
`setBreakpoints` answers unverified.

## Pros and Cons of the Options

### A debug session with an adapter in the VS Code extension (chosen)

* Good, because it reuses VS Code's launch configurations and toolbar.
* Good, because the adapter is TypeScript that does not import `vscode`, and
  counts towards the VS Code extension's coverage threshold.
* Bad, because DAP's view of a stopped debuggee (threads, frames) has to be
  given a meaning for a simulation: one thread, one frame without source.

### No debug session

* Good, because nothing pretends to be a debugger.
* Bad, because F5 and the debug toolbar, which the decided experience names,
  would not work; a toolbar of our own would have to copy them.

### Everything through DAP

Values would reach the Variables panel and inline values by reporting the
debuggee stopped at every sample, or by `invalidated` events while stopped.

* Good, because only one display of values would exist.
* Bad, because VS Code shows DAP values only while stopped: a stop for every
  sample would make the toolbar flicker between pause and continue, and move
  focus, several times a second.
* Bad, because a running simulation would look paused to the user.

### A separate adapter process

* Good, because the adapter could be shared with another editor.
* Bad, because it is a binary to build for every platform, ship and locate,
  only to forward HTTP requests the VS Code extension can make itself.
* Bad, because values would still need a display outside DAP.
