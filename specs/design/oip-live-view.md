# Design: Plant Tests for Unchanged Vendor Code, with Live View in OIP

status: proposed
date: 2026-12-26

## Overview

### Who this is for

What this design brings is testing vendor code: controller code written for a
vendor's toolchain, tested as it is. IronPLC targets two vendors today,
TwinCAT and RuSTy. This document uses TwinCAT as its example. The same holds
for RuSTy code, which is written in RuSTy's dialect and calls RuSTy's built-in
functions (IronPLC's `rusty` dialect and base set), and for any vendor IronPLC
targets later.

A team writes its controller code for TwinCAT and ships it with TwinCAT. It
wants to test that code against a simulated plant in CI: on Linux, on every
pull request, with no licence. It wants to test the code it ships, unchanged,
not a copy rewritten for a simulator.

The Open Industry Project (OIP) simulator runs a scene, and its project tests
drive the scene's inputs and check the controller's variables and what
physically happened. OIP runs them headless in Node, in simulated time, so the
same inputs give the same run, faster than real time. TwinCAT can't do this:
its editor runs only on Windows, and its simulation runs in real time and
needs licences.

OIP has a Structured Text engine of its own, but it cannot run that team's
code ([OIP's language coverage][st-coverage], at the pinned commit):

- It imports `.st` and PLCopen XML, not TwinCAT's `.TcPOU`, `.TcGVL` and
  `.TcDUT` files or its projects.
- It refuses `PROPERTY`, `REFERENCE TO`, `POINTER TO`, `THIS^`, `AND_THEN`,
  `OR_ELSE`, `STRUCT EXTENDS` and `VAR_INST` by name.
- It has no TwinCAT libraries.
- It lists deliberate differences from IEC 61131-3, such as `F_TRIG` not
  pulsing at startup and an out-of-range `MUX` selector giving 0.

IronPLC reads TwinCAT projects through their `.plcproj`
([ADR-0071](../adrs/0071-twincat-files-are-read-through-their-project.md)),
parses TwinCAT's dialect ([Beckhoff TwinCAT Dialect](beckhoff-twincat-dialect.md)),
provides compatibility libraries such as `Tc2_System`, and gives each operation
the behaviour of the real target, not one of its own
([ADR-0036](../adrs/0036-no-ironplc-dialect.md)). It compiles the code to a
[controller module](oip-controller-module.md) that OIP runs in place of its own
engine. A plant test then says what the code does on TwinCAT, which is what
the team ships.

For code written for OIP in OIP's subset, OIP's own engine and its in-app tools
are the better choice, and this design does not try to compete with them. Nor
does it compete with TwinCAT. It offers what neither can: TwinCAT code tested
unchanged against a simulated plant, in CI, on any OS.

[st-coverage]: https://github.com/Open-Industry-Project/Open-Industry-Project/blob/cd4b1d420df19aea7884d25b668b9ac65b511ae1/docs/st-conformance.md
[live-link]: https://github.com/Open-Industry-Project/Open-Industry-Project/blob/cd4b1d420df19aea7884d25b668b9ac65b511ae1/docs/live-link.md
[project-tests]: https://github.com/Open-Industry-Project/Open-Industry-Project/blob/cd4b1d420df19aea7884d25b668b9ac65b511ae1/docs/project-tests.md
[oip-module-doc]: https://github.com/Open-Industry-Project/Open-Industry-Project/blob/cd4b1d420df19aea7884d25b668b9ac65b511ae1/docs/controller-module.md

### The experience

The CI loop works today with `ironplcc compile --output-format oip` and OIP's
test runner. IronPLC's own OIP end-to-end test does exactly this
([issue 3023](https://github.com/ironplc/ironplc/issues/3023)). This design
brings the loop into VS Code, on any OS, with only what OIP's own app cannot
give: the TwinCAT source, which OIP never sees.

1. **Setup once.** Install IronPLC (the CLI and the VS Code extension) and,
   for live view, OIP's desktop app.
2. **Plant tests in the Testing panel** (§2). VS Code runs the same OIP test
   runner CI runs, on the module built from the TwinCAT project. It needs no
   OIP desktop app. A failed check points to the check in the test file and
   to the variable's declaration in the TwinCAT source.
3. **Open a failed test in live view** (§3). OIP's desktop app runs the module
   and the scene. VS Code replays the test's inputs up to the moment it
   failed, and pauses there.
4. **Run in OIP.** "IronPLC: Run in OIP", or F5 with an OIP launch
   configuration, compiles the program. The first time, OIP asks the user to
   allow IronPLC to force values, control the simulation and load programs.
   The program replaces the line's controller, and the line runs.
5. **Values in the source.** Current values appear beside the variables in the
   TwinCAT source and update several times a second, with BOOLs highlighted.
   While the simulation is paused, VS Code's Variables panel lists them.
6. **Toolbar.** The debug toolbar pauses, resumes and steps OIP's simulation.
7. **Forces.** The forces a replay sets are marked in VS Code and in OIP, and
   one command releases them all.
8. **Send.** Saving doesn't reload by default. "Send to OIP" (or F5 while the
   simulation runs) recompiles and reloads, and the program starts over with
   fresh state. A setting turns on reload-on-save. If compilation fails, the
   errors show in Problems and OIP keeps the old program.
9. **Faults.** A fault, such as V4010 for a runaway loop, shows in VS Code with
   its code and the task's name.
10. **Disconnect.** Disconnecting releases the forces IronPLC set.

OIP's desktop app already has a Watch list, writing and forcing values, a
speed control and replay beside the scene, and they work on IronPLC's module.
VS Code does not copy them. Function block internals, arrays and structures
come later (§11.1).

It is tracked by [issue 2982](https://github.com/ironplc/ironplc/issues/2982).

### How it works

OIP's desktop app hosts a local HTTP service, the [live link][live-link]
(version 1, experimental). A client can use it to load a controller module,
stream values, force them and control the simulation. The language server
builds the module and tells the editor where each listed name appears in the
source, `.TcPOU` files included.

A live view is a VS Code debug session, and the editor reaches it only
through the Debug Adapter Protocol (DAP), as it reaches IronPLC's own debugger
([ADR-0090](../adrs/0090-the-editor-reaches-an-oip-live-view-only-through-dap.md)).
The session's adapter is the only part that talks to the live link. Standard
DAP gives F5, the debug toolbar, Restart and the Variables panel. VS Code
shows standard DAP values only while the debuggee is stopped, so values while
the line runs, forces and stepping to a time travel as IronPLC's own DAP
requests and events. Forcing uses the debugger's forcing requests, and
[Variable History](variable-history.md) shows a live view through the same two
requests it uses for Run Program and the debugger. What the editor builds on
this interface, values in the source, force markers and the replay, works
with any adapter that implements it. IronPLC's own debugger can be one once
its container records program instance names (§4.2).

The Testing panel uses none of that: it runs OIP's test runner as a process,
as CI does.

### Scope

In scope:

- Running an OIP project's tests on the module built from the workspace's
  project, from VS Code's Testing panel.
- Opening a failed test in live view.
- The live view session: connecting and pairing, sending a program, values
  in the source, controlling the simulation, the replay's forces, faults and
  disconnecting.
- The two language server requests these use.

Out of scope, and not blocked by this design (§11):

- What OIP's app already does with IronPLC's module: a watch list, writing and
  forcing a value, the simulation's speed, and replaying a recorded run.
- Item 9: function block internals, arrays and structures in the manifest.
- Replaying a recorded run in IronPLC's debugger with full breakpoints.
- Line breakpoints that freeze the live simulation. These would need OIP
  changes.
- VS Code remote workspaces (SSH, WSL, containers) for live view. The live
  link listens on `127.0.0.1` of the machine running OIP, so live view needs
  the VS Code extension to run on that machine. The Testing panel has no such
  limit.

### Dependencies

- **How much TwinCAT code IronPLC compiles.** The design is only as useful as
  IronPLC's TwinCAT support. That support is partial today: for example, using
  a property and dynamic dispatch through an interface report P9999
  ([Beckhoff TwinCAT Dialect](beckhoff-twincat-dialect.md)). A project IronPLC
  cannot compile fails in Problems and in the Testing panel like any build
  that fails.
- **OIP's test runner.** The Testing panel runs OIP's `test-project`: either
  `npm run test-project` in a checkout of OIP, or OIP's standalone runner,
  `oip-test-project.mjs`, which needs Node 22 and no checkout but is not
  published yet ([project tests][project-tests], "The standalone runner").
- **The runner's JSON report.** `test-project --json` prints the verdicts and
  the lead-up of each failed check as one object, but OIP does not document
  its fields one by one. The OIP end-to-end test pins the VS Code extension's
  reading of it (§10.2).
- **OIP's desktop app** for live view. Only the desktop app hosts the live
  link; the browser version of OIP does not. The current desktop app has to be
  built from source, because the published downloads predate OIP's move to
  Rust. This design does not design around browser support.
- **The live link and the project test format, version 1**, read at the
  commit IronPLC pins for its OIP end-to-end test,
  `cd4b1d420df19aea7884d25b668b9ac65b511ae1`. OIP marks both experimental, so
  this is documented as experimental too.
- **Facts to confirm against OIP before the first release:**
  - which unit a controller module's time and date values stream in. The live
    link documents a `TIME` as milliseconds, and nanoseconds for the other time
    types of OIP's own engine; this design takes the manifest's unit
    (REQ-OIP-oip-036);
  - that `stop` then `run` starts the scene afresh, as a test does (§3);
  - that the stream's `time` goes backwards when OIP takes a running
    simulation back to an earlier step, which this design reads from OIP's
    source and has not tried (§4.3).
- **The forcing design**, [Writing and Forcing Variables in the Debugger](https://github.com/ironplc/ironplc/pull/3042),
  under review. Live view uses its requests, its event and its rules for
  reading a value as text, with the changes §4.2 lists.

### Requirements and conformance

Testable claims carry `REQ-LV-<slug>-NNN` identifiers per
[Development Standards — Design Requirement](../steering/development-standards.md#design-requirement).
`LV` is for **L**ive **V**iew. The Rust slug is `cli` (the language server).

The VS Code extension's claims use the slug `vscode`. The extension is not a
crate, and today no check ties a requirement ID to a TypeScript test. As §0
records, the change that implements the first `vscode`
requirement extends the extension's `check-invariants` script: every
`REQ-<AREA>-vscode-NNN` in a design document the script lists must appear in a
`*.test.ts` file, as the Rust meta-test requires of `#[spec_test]`. The same
change adds the slug to the Design Requirement section of the development
standards.

This file is not registered in any crate's `build.rs` yet. Each
implementation change registers it with the crate whose requirements it
implements and adds a test for each, with a real assertion.

## 0. Decisions

Each question below came up while writing this design, and this design
follows its answer.

| Question | Answer |
|----------|--------|
| What does IronPLC release on disconnect and with "release all forces"? OIP holds one force per name, and its `"all": true` also releases forces set in OIP's own editor. | Only the forces IronPLC set in this session, by name (§8.2). Forces set only in OIP survive. If OIP's editor forced one of the same names, that force goes too, because OIP holds one force per name. |
| During a live view, what does F5 do while the simulation is paused? | It resumes, as in every VS Code debugger. While the simulation runs, F5 sends the program to OIP. Restart (Ctrl+Shift+F5) and "Send to OIP" always send (§5.2). |
| How are the VS Code extension's requirements tracked? | With the slug `vscode` and a check in the extension's `check-invariants` (§Requirements and conformance). |
| What use case does the design lead with? | Testing against a simulated plant in CI, and then specifically testing unchanged TwinCAT code (§Overview). |
| What connects a project test to VS Code? | Both: the Testing panel runs the project's tests through OIP's runner, and a failed test opens in live view with its inputs replayed (§2, §3). |
| Are function block internals, arrays and structures in scope? | No; deferred (§11.1). |
| When they return, what happens to a member that doesn't fit in the module's I/O image? | It is left out of the manifest, as a variable of an unsupported type is today. The variables listed today keep their entries and addresses (§11). |
| Does VS Code repeat what OIP's own app does with the module? | No: no watch list of its own, no writing or forcing a value by hand, and no speed control (§Overview). |
| Does live view have an interface of its own, or IronPLC's debugger's? | The debugger's: the editor reaches a live view only through DAP, with the forcing design's requests and event, made the same in both designs (§4.2, ADR-0090). |
| Does a live view show in Variable History? | Yes, through its two requests, as Variable History already says (§4.3). |

## 1. Architecture

```
  VS Code                                                    OIP desktop app
 ┌────────────────────────────────────────────────┐        ┌──────────────────┐
 │ IronPLC VS Code extension                      │        │ live link        │
 │                                                │        │ 127.0.0.1:5190   │
 │  Testing panel ── runs ──► OIP test runner     │        │                  │
 │   │                        (Node, headless)    │        │                  │
 │   │ "Open in Live View"                        │        │                  │
 │   ▼                                            │        │                  │
 │  editor side: values in the source, Variable   │        │                  │
 │  History, force marks, replay, Release All     │        │                  │
 │   │                                            │        │                  │
 │   │ DAP: standard requests, and IronPLC's own  │        │                  │
 │   │ requests and events (§4)                   │  HTTP  │                  │
 │   ▼                                            │        │                  │
 │  ironplc-oip adapter (inline) ─────────────────┼────────┼─ pair, hello,    │
 │   ├─ live link client                          │        │  stream, force,  │
 │   └─ live model (values, forces, state)        │        │  release,        │
 │                                                │        │  control, program│
 │  language client ──────────────────────────────┼──┐     └──────────────────┘
 └────────────────────────────────────────────────┘  │ LSP (stdio)
                                                     ▼
                                     ironplcc lsp: ironplc/oipBuild,
                                                   ironplc/liveLocations
```

The **Testing panel** finds the OIP projects in the workspace and runs their
tests with OIP's runner. The **editor side** shows values in the source and
Variable History, marks forces, replays a failed test and releases forces. It talks to the session
only through DAP, and knows nothing of OIP. The **`ironplc-oip` adapter** owns
one connection to OIP for one debug session. Its **live model** holds what OIP
last reported: the manifest IronPLC sent, the value of each streamed name, the
forced names, and the simulation state.

## 2. Plant tests in the Testing panel

### 2.1 Finding the tests

An OIP project is a folder whose `project.json` names its scene. Its tests are
the ones OIP's runner runs: those `project.json` lists under `tests`, and every
`tests/*.test.json` it does not list ([project tests][project-tests], "The
runner"). The OIP project sits in the same workspace as the TwinCAT project
whose code it tests.

**REQ-LV-vscode-001** The Testing panel shows each folder of the workspace whose `project.json` has a `scene` naming a file in that folder, and under it one item per test: each file its `tests` lists, then each `tests/*.test.json` it does not list.

**REQ-LV-vscode-002** A test item is named by the test's `name`, or its file name without `.test.json` when it has none, and opens its file.

### 2.2 Running them

The setting `ironplc.oip.testRunner` names how to run OIP's runner: the path to
`oip-test-project.mjs`, or the path to a checkout of OIP. Running a test:

1. Request `ironplc/oipBuild` (§5.2). On `{"ok":false}`, every test in the run
   ends as errored, with a message that points to Problems.
2. Write the module and its manifest to the VS Code extension's storage.
3. Run the runner on the OIP project folder with `--module`, `--manifest` and
   `--json`, and `--only <path>` for each test when the run is not the whole
   project.

**REQ-LV-vscode-003** With `ironplc.oip.testRunner` naming a `.mjs` file, a run executes `node <file> <project> --module <wasm> --manifest <json> --json`; naming a folder, it executes `npm run test-project -- <project> --module <wasm> --manifest <json> --json` in that folder.

**REQ-LV-vscode-004** Running one test, or some of a project's tests, adds `--only <path>` with the test file's path relative to the project, once per test.

**REQ-LV-vscode-005** With `ironplc.oip.testRunner` empty, or naming nothing that exists, running a test ends it as errored with an `E####` problem saying how to get OIP's runner.

**REQ-LV-vscode-006** Cancelling a run ends the runner's process.

### 2.3 Results

The runner's exit code says what happened: 0, every check passed; 1, a check
failed; 2 or 3, a test could not run.

**REQ-LV-vscode-007** A test the JSON report says passed is marked passed; one with a failed check is marked failed; and a run that exits 2 or 3 marks each test the report does not give a verdict for as errored, with the runner's error output as its message.

**REQ-LV-vscode-008** Each failed check becomes one test message: the check as the test file writes it, the value observed, the time it failed at, and the lead-up the report gives for it, located at that check in the test file.

**REQ-LV-vscode-009** A failed check whose tag is a name the manifest lists carries a second location: that variable's declaration in the source, from `ironplc/liveLocations` (§6.1).

**REQ-LV-vscode-010** A failed test offers "Open in Live View" (§3).

The Testing panel needs neither OIP's desktop app nor the live link, so it
works wherever Node does, VS Code remote workspaces included.

## 3. Opening a failed test in live view

A failed test tells the user what went wrong at a moment in simulated time. To
see why, they want to stand at that moment in the running simulation, with the
values beside their TwinCAT source. The live link cannot run a project test,
but it can step the simulation to a time and force a value. The editor side
replays the test with the session's `ironplc/stepUntil` and
`ironplc/forceVariable` (§4):

1. Start a live view session (§4, §5) with the program built from the same
   source the test ran, and the scene started afresh.
2. Pause at the start.
3. For each of the test's `inputs`, in time order (equal times in file order):
   step until its `at`, then force its `tag` to its `value`. A test input holds
   its tag for the rest of the run, whatever a part senses
   ([project tests][project-tests], "What a test input reaches"), which is
   what a force does.
4. Step until the earliest time a check failed at, from the runner's report,
   and stay paused there.

From there the user steps the simulation, watches the values in the source,
and uses OIP's own Watch list and forcing beside the scene. They send a fix to
OIP, and run the test again from the Testing panel.

**REQ-LV-vscode-020** "Open in Live View" on a failed test starts an `ironplc-oip` session with `startAfresh` true (§4), then, for each input in order of `at` with equal times in file order, sends `ironplc/stepUntil` with its `at` followed by `ironplc/forceVariable` with its `tag` and value.

**REQ-LV-vscode-021** After the last input, it sends `ironplc/stepUntil` with the earliest `failedAt` of the test's failed checks, and leaves the simulation paused.

**REQ-LV-vscode-022** The text it forces is the test input's value written as IEC text: `TRUE` or `FALSE` for a Boolean, the decimal digits of a number or of a quoted 64-bit integer, a quoted `TIME` literal as it is, and `{"text": …}` as a string literal in single quotes.

**REQ-LV-vscode-024** An `ironplc/forceVariable` that fails, because the tag is not a variable the manifest lists (such as a tag only a part publishes), stops the replay paused at that input's time, with a message naming the tag.

**REQ-LV-vscode-025** A test with operator `uses` or injected faults is replayed only up to the earliest of them, and stops paused there with a message that live view cannot replay them.

The replay knows nothing of OIP: it uses only the session's DAP interface
(§4).

The replay is close to the test run, not identical to it. The runner applies
an input at the scan it belongs to, while the live link applies it once the
step has stopped, so a check that depends on the first scans after an input
can come out differently. The step and the physics plan are the same: OIP's
Play and its test runner compile the same plan. The VS Code extension cannot
tell which project OIP's desktop app has open, so the replay says which
project it expects, and the user opens it in OIP.

## 4. The session's DAP interface

A live view is a debug session of type `ironplc-oip`, with an adapter that
runs inside the VS Code extension (`DebugAdapterInlineImplementation`). It
starts no process. The editor reaches the session only through DAP, as it
reaches IronPLC's own debugger, and the adapter is the only part that talks to
the live link (ADR-0090).

**REQ-LV-vscode-030** The VS Code extension contributes a debugger of type `ironplc-oip` whose adapter runs in the VS Code extension's own process.

**REQ-LV-vscode-031** The adapter answers `initialize` with `supportsRestartRequest` and `supportsTerminateRequest` true, and `supportsSetVariable`, `supportsConditionalBreakpoints`, `supportsFunctionBreakpoints` and `supportsDataBreakpoints` false.

**REQ-LV-vscode-036** No part of the VS Code extension other than the `ironplc-oip` adapter sends a request to the live link.

### 4.1 Standard requests

| DAP request | What the adapter does |
|-------------|-----------------------|
| `launch` | Connects (§5), builds and sends the program (§5.2), and opens the stream (§6.3). With `startAfresh` true, it then starts the scene afresh and pauses. It answers once OIP has loaded the program, or with the error that stopped it. |
| `threads` | One thread, "OIP simulation". |
| `pause` | `POST /v1/control {"action":"pause"}` |
| `continue` | `POST /v1/control {"action":"resume"}` |
| `next`, `stepIn`, `stepOut` | `POST /v1/control {"action":"step"}`: one physics step |
| `restart` | Send to OIP (§5.2) |
| `disconnect`, `terminate` | Releases IronPLC's forces and closes the stream (§9) |
| `stackTrace` | While paused, one frame named after the simulated time (`OIP simulation at 12.30 s`), with no source |
| `scopes`, `variables` | While paused, one scope per program instance and one for globals, each listing the manifest's variables in it, with the values the live model holds |
| `evaluate` | While paused, the value of a listed name from the live model |
| `setBreakpoints` | Every breakpoint unverified, with the message "Line breakpoints are not available while the program runs in OIP" |

**REQ-LV-vscode-032** When the live model's state turns from not paused to paused, for whatever reason (the toolbar, a replay, OIP's own toolbar, or an OIP breakpoint on a tag), the adapter sends a `stopped` event with reason `pause`, or `step` when it follows a `next`, `stepIn`, `stepOut` or `ironplc/stepUntil`. When the state turns back to running, it sends a `continued` event.

**REQ-LV-vscode-033** `setBreakpoints` answers every breakpoint with `verified` false and a message saying line breakpoints are not available in OIP.

**REQ-LV-vscode-034** While paused, `scopes` returns one scope per program instance the manifest names and one for globals, and `variables` for a scope returns its variables in manifest order, each with its name, its value formatted as §6.2 says, its type, and an `evaluateName` that is its manifest name; while running, `scopes` returns no scopes.

**REQ-LV-vscode-035** With `startAfresh` true, `launch` sends `POST /v1/control` with `stop`, then `run`, then `pause`, after loading the program.

### 4.2 IronPLC's own requests and events

VS Code shows standard DAP values only while the debuggee is stopped, and DAP
has no request to force a value or step to a time. The adapter adds what is
missing, and uses the messages IronPLC's debugger uses wherever the debugger
has one:

- **Forcing** uses the requests and the event of
  [Writing and Forcing Variables in the Debugger](https://github.com/ironplc/ironplc/pull/3042)
  (`variable-forcing.md`, under review in pull request 3042).
- **Variable History** uses its two requests (§4.3).
- **Values while running**, **stepping to a time** and the **connection and
  faults** are new. They are named for what they do, not for OIP, so
  IronPLC's own debugger can implement them.

A variable is named in every message by its `evaluateName`: its access path
qualified by its program instance, as the manifest writes it (`Line.Eye`).
Times are in milliseconds of simulated time, as Variable History gives them.

| Message | Kind | Arguments or body | What the adapter does |
|---------|------|-------------------|-----------------------|
| `ironplc/values` | event | `{"timeMs", "values": [{"evaluateName", "value", "type"}]}` | Sent for the variables whose values changed (§6.3) |
| `ironplc/forceVariable` | request | `{"evaluateName", "value"}`, the value as text | `POST /v1/force`; fails with OIP's reason when OIP refuses it |
| `ironplc/unforceVariable` | request | `{"evaluateName"}` | `POST /v1/release` naming it |
| `ironplc/unforceAll` | request | none | `POST /v1/release` naming the session's own forces (§8.2) |
| `ironplc/forcesChanged` | event | `{"forced": [{"evaluateName", "value", "bySession", "around"}]}` | Sent whenever the forced set changes |
| `ironplc/variableList`, `ironplc/variableHistory` | request | as [Variable History](variable-history.md) §3 says | Answers from the stream's samples (§4.3) |
| `ironplc/stepUntil` | request | `{"timeMs"}` | Steps the simulation to that simulated time and answers when it has paused there |
| `ironplc/liveState` | event | `{"connected", "programMatches", "fault"}` | Sent whenever one of them changes (§6.3, §7, §9.2) |

The forcing design gives the same requests and the same event, with these
changes, which the forcing design adopts so that the two stay one interface:

| | Forcing design today | Both |
|---|---|---|
| Variable | `name`, optional `variablesReference` | `evaluateName` |
| Release all | `ironplc/unforceAll` | The same. In a live view, the adapter releases this session's own forces, by name (§0) |
| Event | `ironplc/forcesChanged`, with names and values | The same, with `evaluateName`, and `bySession` and `around` where an adapter knows them. `value` is optional, because OIP's stream names a force set in OIP's editor without its value |

With one event, the forcing design's status bar count and its force marks in
the Variables panel and in Variable History work for a live view with no code
of their own. Its *Force Value...* menu appears only on rows the adapter marks
as forceable (`__vscodeVariableMenuContext`), and this adapter marks none, so
forcing by hand stays with OIP's own app. Unlike the debug server, this adapter
answers the forcing requests while the simulation runs.

**REQ-LV-vscode-038** The adapter sends `ironplc/values` with an entry for each streamed variable whose value changed, each with its value formatted as §6.2 says and its type from the build (REQ-LV-cli-004), and with every streamed variable the first time it has a value; `timeMs` is the event's simulated time in milliseconds.

**REQ-LV-vscode-039** `ironplc/forceVariable` reads its text as the forcing design's text rules say (REQ-VF-container-001 to REQ-VF-container-003) through the language server's `ironplc/oipValue` (REQ-LV-cli-005), and sends `POST /v1/force` with `{"program":<hello.program.id>,"values":{<evaluateName>:<value>}}`; it fails with OIP's reason for a variable OIP refuses or text that is refused, and otherwise adds the variable to the session's own forces.

**REQ-LV-vscode-130** `ironplc/unforceVariable` sends `POST /v1/release` with `{"program":<id>,"names":[<evaluateName>]}`, removes the variable from the session's own forces, and never sends `"all": true`.

**REQ-LV-vscode-131** The adapter sends `ironplc/forcesChanged` whenever the forced set changes, with each forced variable's `evaluateName`, its forced value as text when the session forced it, whether it is among the session's own forces, and whether OIP listed it in a force's `around`.

**REQ-LV-vscode-132** `ironplc/stepUntil` with a time more than 120,000 ms of simulated time ahead sends several `step` actions of at most 120 s, OIP's limit, and answers once the simulation is paused at that time.

**REQ-LV-vscode-133** The adapter sends `ironplc/liveState` whenever the session's connection, whether OIP runs the program IronPLC sent, or the fault changes, with the fault as its V code, its task's name and its text (§7), or `null`.

**REQ-LV-vscode-134** While paused, a forced variable's value in `variables` is marked as the forcing design marks it (REQ-VF-vm-cli-040), and `scopes` includes its `Forced` scope (REQ-VF-vm-cli-041).

The Variables panel fills only while the simulation is paused, as it does for
every debugger. The values in the source and Variable History are what update
while the line runs. The `ironplc` debug type, which runs a program in
IronPLC's own VM with `ironplcvmd`, does not change.

**Names in IronPLC's debugger.** For the editor's features to work with
IronPLC's own debugger, the debugger has to name a program variable as a live
view does, `Line.Eye`. It cannot yet: the container records no program
instance's name, so `ironplcvmd` calls the variable `Eye`, and values in the
source would find no match. The container's debug section has to record each
program instance's name, as it records each task's (tag 13), before the
debugger adopts these messages (§11.2).

### 4.3 Variable History

[Variable History](variable-history.md) shows a table of the program's
variables, each with its value and a sparkline, for Run Program and the
debugger, and is meant to show a live view too: it learns about a program only
through `ironplc/variableList` and `ironplc/variableHistory`. The adapter
answers both from a buffer of the stream's values, so the display needs no OIP
code. This is not a second watch list: it is the same display with one more
source, and OIP has no chart of a variable's history of its own.

What the adapter has to handle:

- **Samples, not scans.** The stream sends at most ten updates a second, so a
  10 ms task shows about one scan in ten. The adapter records a **sample** at
  each `values` event and numbers its samples itself, because the stream does
  not count a module's scans. The list says the history holds samples
  (`"sampled": true`, an addition to Variable History, §12), and the display
  then says it shows samples.
- **Quiet periods.** OIP sends no `values` event when nothing changed. While
  the simulation runs and no event has come for 500 ms, the adapter reads
  `GET /v1/hello` and records a sample at its `time`, with no changes, so the
  axis keeps moving.
- **A run that goes back.** OIP can take a running simulation back to an
  earlier step of the same program, so its time goes backwards. No stream
  event announces it, as far as OIP's source at the pinned commit shows. The
  adapter starts a new history when a sample's time is earlier than the one
  before. This has not been tried against OIP (§Dependencies).
- **A new program.** A `hello` event that names another program, and Send to
  OIP, start a new history.

**REQ-LV-vscode-140** The adapter answers `ironplc/variableList` with the build's variables (REQ-LV-cli-004), the capacity of its buffer, `"sampled": true`, and a `historyId` no earlier history of the session had.

**REQ-LV-vscode-141** The adapter records a sample at each `values` event, numbered one more than the sample before, at the event's time in milliseconds, and answers `ironplc/variableHistory` from those samples as Variable History §3.2 says.

**REQ-LV-vscode-142** While the simulation runs and no `values` event has come for 500 ms, the adapter records a sample with no changes at the `time` of `GET /v1/hello`.

**REQ-LV-vscode-143** A sample whose time is earlier than the sample before it, a `hello` event naming another program, and Send to OIP each start a new history with a new `historyId`.

**REQ-LV-vscode-144** The adapter answers `initialize` with `supportsVariableHistoryWhileRunning` true.

**REQ-LV-vscode-145** An answer to `ironplc/variableHistory` gives a variable the session forced the forcing design's `forcedTo`, and `forcedScans` over the samples at which it was forced.

## 5. Connecting and sending

The live link is at `http://127.0.0.1:5190`, and OIP refuses any other `Host`.
The address is therefore not a setting.

**REQ-LV-vscode-040** Every live link request goes to `http://127.0.0.1:5190`, except when the environment variable `IRONPLC_OIP_LIVE_LINK` names another base URL, which the VS Code extension's tests use.

### 5.1 Pairing and the token

The first time, the VS Code extension pairs: it asks OIP for a token, and OIP
asks the user. It asks for `force`, for the replay, `control`, for the toolbar
and the replay, and `load`, to send the program. Reading needs no permission.
OIP shows the list in its prompt.

**REQ-LV-vscode-041** With no stored token, the adapter sends `POST /v1/pair` with `{"name":"IronPLC","wants":["force","control","load"]}` and stores the token in the answer.

| OIP's answer | What the user sees |
|--------------|--------------------|
| `200` with a token | Nothing more; the session goes on |
| `403` (refused, or pairing from this client blocked) | An error: OIP refused IronPLC. To try again, choose *Ask again* in OIP's Settings, or use OIP's connection string |
| `503` (another pairing question is open) | An error: answer the question open in OIP, then run again |
| Connection refused | An error: start OIP's desktop app and turn on *Settings > Connections > Live link* |

**REQ-LV-vscode-042** A pairing answered `403` or `503`, and a connection OIP refuses, each end the launch with a different `E####` problem, and store no token.

OIP's token lasts as long as OIP's editor session: closing OIP, reloading its
page, turning off the link or *Remove* in OIP's client list revokes it. It is
still kept, because VS Code reloads its window more often than OIP restarts.

**REQ-LV-vscode-043** The token is stored in VS Code's `SecretStorage`, never in settings, the workspace, a log or the output channel.

**REQ-LV-vscode-044** A request answered `401` deletes the stored token and pairs again once; a second `401` in a row ends the session with an `E####` problem.

**REQ-LV-vscode-045** After pairing, the adapter reads `allowed` from `GET /v1/hello`. Without `load`, the launch fails with an `E####` problem; without `control`, the toolbar's actions and "Open in Live View" say which permission is missing; without `force`, "Open in Live View" says so.

**REQ-LV-vscode-046** The command "IronPLC: Use OIP Connection String" takes OIP's connection string (`http://127.0.0.1:5190#<token>`) in a password input box, refuses one whose address is not `127.0.0.1:5190` or `localhost:5190`, and stores only the part after `#` as the token.

### 5.2 Starting a session and sending a program

"IronPLC: Run in OIP" starts a debug session with the configuration
`{"type":"ironplc-oip","request":"launch","name":"IronPLC: Run in OIP"}`. The
same configuration in `launch.json` makes F5 do it. Its only optional attribute
is `fuelPerScan`, which does what `--oip-fuel-per-scan` does (REQ-OIP-cli-004).

**REQ-LV-vscode-047** The command `ironplc.runInOip` starts a debug session of type `ironplc-oip`, and F5 with no `launch.json` in a workspace whose active editor is an IronPLC source, a TwinCAT file included, offers that configuration beside the `ironplc` one.

**REQ-LV-vscode-048** During an `ironplc-oip` session, F5 resumes while the simulation is paused, and runs "Send to OIP" while it runs.

The language server builds the module, because it already analyses the
workspace's project with the user's profile, dialect and libraries, and
publishes the result to Problems. For a TwinCAT project, that is the project
its `.plcproj` defines, with its library references (ADR-0071). A build that
fails shows its errors where every other error shows. The Testing panel uses
the same build.

**REQ-LV-cli-001** The language server's `ironplc/oipBuild` request compiles the workspace's project with the settings it analyses it with, a TwinCAT project included, and answers `{"ok":true,"wasm":<base64>,"manifest":<object>,"name":<string>}`, where `wasm` and `manifest` are the two files `ironplcc compile --output-format oip` writes for that project, and `name` is the workspace folder's name.

**REQ-LV-cli-002** When the project does not compile, including when it cannot be written as a module (P9005), `ironplc/oipBuild` answers `{"ok":false}` and publishes each problem as a diagnostic on the file it belongs to.

**REQ-LV-cli-003** `ironplc/oipBuild` with `fuelPerScan` builds the module with that budget, as `--oip-fuel-per-scan` does.

**REQ-LV-cli-004** A successful `ironplc/oipBuild` also answers `variables`, one entry per variable the manifest lists, in its order, in the shape of an entry of Variable History's `ironplc/variableList` (`evaluateName` the manifest name, `name`, `typeName` the declared type, `chart`), and `enumerations`, which gives for each enumeration type a variable has its members' names and the number each holds.

**REQ-LV-cli-005** The language server's `ironplc/oipValue` request, given a variable's declared type name and a text, reads the text as the forcing design's text rules say (REQ-VF-container-001 to REQ-VF-container-003) and answers the JSON value the live link takes for it: a Boolean, a number, a string of digits for an integer outside ±9,007,199,254,740,991, milliseconds for a duration, the number a member holds for an enumeration, and text for a string; or the message that refuses the text.

"Send to OIP" (the command, Restart, or F5 while running) sends DAP's
`restart` to the session, and the adapter does the same as the first launch
from the build on:

1. Request `ironplc/oipBuild`. On `{"ok":false}`, stop: the errors are in
   Problems, and OIP keeps the program it has.
2. `POST /v1/program` with `{"wasm", "manifest", "name"}`.
3. `POST /v1/control` with `reload` when the simulation runs, or `run` when it
   is stopped. OIP starts the program on fresh memory, so every variable
   starts from its initial value (item 8).

**REQ-LV-vscode-049** A build answered `{"ok":false}` sends nothing to OIP, and shows a message that points to Problems.

**REQ-LV-vscode-050** After a successful build, the adapter sends `POST /v1/program` with the build's `wasm`, `manifest` and `name`, then `POST /v1/control` with `reload` if `hello` said the simulation was running and `run` otherwise.

**REQ-LV-vscode-051** A `409` from `POST /v1/program` shows OIP's reason in an `E####` problem, and the session keeps showing the program OIP still runs.

**REQ-LV-vscode-052** The setting `ironplc.oip.reloadOnSave`, `false` by default, makes saving an IronPLC source in the workspace run "Send to OIP" while an `ironplc-oip` session is active; with it `false`, saving sends nothing.

## 6. Values in the source

### 6.1 From a manifest name to the source

A manifest name such as `Line.Eye` has to show beside the right declaration
and uses. The language server makes the mapping from the text as it is now:
instance `Line` is of program type `Conveyor`, so `Eye` in `Conveyor`'s
declarations and body is `Line.Eye`. In a `.TcPOU` file, a range is in the
file's own text, inside the Structured Text the file holds. Asking again after
each edit keeps values beside their variables while the user edits, before the
program is sent again.

**REQ-LV-cli-010** The language server's `ironplc/liveLocations` request, given a document of the project, a TwinCAT file included, answers a list of locations: each a range in that document's own text, `declaration` or `use`, and the name it shows.

**REQ-LV-cli-011** In a program type's declarations and body, a variable's name is the name of the instance of that type, a dot, and the variable's name: `Line.Eye`. When no instance of the type exists, its locations are not listed.

**REQ-LV-cli-012** A global's locations, in a global variable list or as a use, are named by the global's own name.

A configuration today runs at most one instance of each program type
([issue 1613](https://github.com/ironplc/ironplc/issues/1613)), so a program
type's names map to one instance. When that limit is lifted, the response
gains the instance as a choice. That is not designed here.

**REQ-LV-vscode-060** The editor requests `ironplc/liveLocations` for each visible IronPLC source when it becomes visible, and again after an edit, at most twice a second.

**REQ-LV-vscode-061** A location whose name the manifest does not list, or whose value the live model does not hold, shows nothing.

### 6.2 How a value looks

Values show after the location as faint text, like TwinCAT's online view. A
BOOL that is `TRUE` gets a highlighted background. A forced name shows a
marker (§8). Hovering a value shows its full name and type.

| Type | Shown as |
|----------------------|----------|
| `BOOL` | `TRUE` or `FALSE` |
| integer, bit string, `REAL`, `LREAL` | the number OIP sends, or its text (`NaN`, `Infinity`, or the digits of a 64-bit integer) |
| `TIME`, `LTIME` | an IEC duration literal (`T#1s200ms`), from the manifest's `unit` |
| `DATE`, `LDATE`, `TOD`, `LTOD`, `DT`, `LDT` | an IEC literal (`D#2026-12-26`, `TOD#08:30:00`, `DT#2026-12-26-08:30:00`), from the manifest's `unit` |
| `STRING`, `WSTRING` | the text in single quotes |
| an enumeration | `<MEMBER> (<number>)`, the member that holds the number OIP sends, as the debugger shows it (REQ-VR-container-050); the number alone when no member holds it |

The manifest lists an enumeration as a `DINT` (REQ-OIP-oip-022), so the
adapter takes each variable's declared type and each enumeration's members
from the build (REQ-LV-cli-004), not from the manifest. It formats the JSON
values OIP sends, and gives the text in `ironplc/values`, `variables` and
Variable History. It does not decode VM storage, so it does not duplicate [Variable Value Rendering](variable-value-rendering.md),
which formats what the VM holds.

**REQ-LV-vscode-062** The adapter formats each value as the table above says, and each location shows the text the latest `ironplc/values` gives for its name, with a `TRUE` BOOL in the theme colour `ironplc.liveValue.trueBackground`.

**REQ-LV-vscode-063** While `ironplc/liveState` says the session is disconnected (§9.2) or OIP runs another program (§6.3), no location shows a value.

### 6.3 Which values, and from which program

`hello` names the running program's source, which for a module is the
manifest's `source.sha256` (REQ-OIP-oip-001). OIP's guidance is to hide values
when the source is not the one a client expects, because two programs can use
the same name for different signals.

**REQ-LV-vscode-064** When `hello.program` is null, or its `source` is not the `source.sha256` of the manifest IronPLC last sent, the adapter sends `ironplc/liveState` with `programMatches` false; the editor then shows no value, and the status bar says OIP runs another program, with an action that runs "Send to OIP".

The live link sends at most ten updates a second of wall time, so a pulse
shorter than that can be missed. Pausing and stepping, which a replay does,
show the exact state at a moment.

The adapter streams every listed variable, not only the ones an editor shows,
so that a variable's history in Variable History starts with the session and
not when its row comes into view. OIP sends only the values that changed.

**REQ-LV-vscode-065** The adapter opens one stream with `{"all": true}` when the manifest lists at most 20,000 variables, and otherwise names the first 20,000, OIP's limit.

**REQ-LV-vscode-066** A `values` event replaces the live model's value of each name it carries, and leaves every other name's value as it was; a `hello` event clears every value, and `forced` replaces the set of forced names.

**REQ-LV-vscode-067** The editor redraws at most once per `values` event, and at most ten times a second.

## 7. Faults

A fault stops the program in OIP until it is restarted. OIP reports it in the
state's `fault`, which is text, and `null` without a fault. For an IronPLC
module, the text is OIP's words for the code followed by the module's own
text, which names the V code, the message, the task and the program instance
(REQ-OIP-oip-module-031). For example:
`fault 4010 at V4010: ... (task 0 Fast, instance 0)`.

The module does not write the text that way yet. It writes the task's number
and not its name: `V4010: ... (task 0, program instance 0, during scan)`. Live
view needs the name, so the change that implements this section first brings
the module in line with REQ-OIP-oip-module-031, which already requires it.

**REQ-LV-vscode-070** When the state's `fault` becomes text, the adapter sends `ironplc/liveState` with a fault holding the first `V####` code in the text, the task's name from the first `task <n> <name>` in it, and the text; when the text holds no V code, the fault's code is `null`.

**REQ-LV-vscode-071** The editor shows a fault in `ironplc/liveState` as an error with its code, its task's name and its text, and an action that opens the code's help page when it has one; while the fault lasts, the status bar says the program has faulted, and the adapter writes the text to the Debug Console as an `output` event.

**REQ-LV-vscode-072** A fault that becomes `null`, as after "Send to OIP", clears it from the status bar.

A fault does not stop the debug session. The fault is the program's, not the
simulation's, and sending a corrected program is the next step. A plant test
that faults shows the fault in the runner's report, and so in the Testing
panel.

## 8. The replay's forces

The editor sets forces only when it replays a test (§3), with
`ironplc/forceVariable`. OIP's `forced` list holds every forced name, whoever
forced it, and OIP's own editor marks them. The adapter passes the list on in
`ironplc/forcesChanged`, the forcing design's event (§4.2), so the forcing
design's status bar count and its marks in the Variables panel and Variable
History show a live view's forces too.

### 8.1 How forces show

**REQ-LV-vscode-080** A name the latest `ironplc/forcesChanged` lists shows a force marker beside its locations, and its tooltip says "forced by IronPLC" when the event marks it `bySession`, and "forced in OIP" otherwise.

**REQ-LV-vscode-081** A name the event marks `around` shows a note that OIP writes its forced value before and after each scan, so the program can change it during a scan.

The module exports no `oip_force` (REQ-OIP-oip-030), so OIP writes a forced
value before and after each scan, and lists each forced variable in `around`.
Holding a value through the scan would need a force table in the VM, which
[Debugger Support](debugger-support.md) leaves to a design of its own. This
design neither needs it nor blocks it.

### 8.2 Release all

"IronPLC: Release All Forces" releases the session's own forces that OIP still
lists as forced (§0). OIP holds one force per name, so a
name forced both by IronPLC and in OIP's editor is released too. A force set
only in OIP's editor is kept.

**REQ-LV-vscode-082** "Release All Forces" sends `ironplc/unforceAll`, the forcing design's command and request; the adapter then sends one `POST /v1/release` naming each of the session's own forces that OIP still lists, and no other name, and sends nothing when there is none.

**REQ-LV-vscode-083** A name that leaves OIP's forced set, whoever released it, leaves the session's own forces.

## 9. Ending and losing the connection

### 9.1 Disconnecting

Stopping the debug session (the toolbar's Stop, or closing VS Code) releases
IronPLC's forces (item 10, §8.2) and closes the stream. It leaves the simulation
and the program in OIP as they are: OIP owns the simulation, and the line
running on is what the user sees in OIP.

**REQ-LV-vscode-100** `disconnect` and `terminate` release the session's own forces that OIP still lists, as `ironplc/unforceAll` does, before the adapter answers, then close every stream; they send no `/v1/control` action.

**REQ-LV-vscode-101** When the VS Code extension is deactivated during a session, it sends the same release, then closes every stream.

### 9.2 OIP closes or reloads

Closing OIP, reloading its page, turning off the link, or *Remove* in its
client list ends the stream and revokes the token. The debug session stays,
shows that it is disconnected, and tries to connect again.

**REQ-LV-vscode-102** When a stream ends with an `error` event, or the connection is lost, the session is marked disconnected, every value is cleared, and the adapter connects again every 2 seconds until it succeeds or the session ends; a `401` on reconnecting pairs again (REQ-LV-vscode-044).

**REQ-LV-vscode-103** After reconnecting, the session's own forces are reduced to the names `hello.forced` holds, and §6.3 decides whether values show.

## 10. Testing

None of this needs OIP's desktop app to test.

### 10.1 Fakes

The VS Code extension's unit tests use three fakes:

- **A fake debug session** that sends and answers the DAP messages of §4. The
  editor side, values in the source, force markers, the replay and Release All
  Forces, is tested against it alone, since DAP is all it uses.
- **A fake live link**, which the adapter is tested against: a Node HTTP server on a free port that implements the
  requests §3 to §9 use, with the status codes, bodies and events of the live
  link's documentation. It records what it receives, and a test changes its
  state (paused, a fault, a forced name, a reload). The functional tests start
  it and set `IRONPLC_OIP_LIVE_LINK` (REQ-LV-vscode-040).
- **A fake test runner**: a script that `ironplc.oip.testRunner` can name,
  which records its arguments and prints a report and exit code a test chooses.

The live link client, the live model, the adapter's logic, the replay,
the test runner's command line and report reading, the fault parser and the
force bookkeeping do not import `vscode`, so they count towards the VS Code
extension's coverage threshold.

**REQ-LV-vscode-110** The fake live link refuses a request without the token with `401`, a `Host` other than its own with `403`, and a force or release naming another program's `id` with `409`, as the live link documents.

### 10.2 The pinned OIP

The OIP end-to-end test (`just oip-e2e-test`, issue 3023) runs OIP's
`check-module` and `test-project` in Node at the pinned commit, on a fixture
whose project test passes and one that must fail. It also pins the VS Code
extension's reading of the runner's report, which OIP does not document field
by field.

**REQ-LV-vscode-111** `just oip-e2e-test` runs `test-project --json` on the fixture's passing test and its must-fail test at the pinned commit, and the VS Code extension's report reader gives the passing test no failed check and the must-fail test its failed check, with the tag, the time it failed at and its lead-up.

The fixture is a single `.st` file today. What this design claims is that
TwinCAT code runs unchanged, so a fixture that is a TwinCAT project (its
`.plcproj` and `.TcPOU` files, a `Tc2_*` library and a construct OIP's own
engine refuses) is what shows the claim holds.

The live link itself is checked by hand against OIP's desktop app, built from
source at the pinned commit, before the first release with live view. If OIP's
desktop app gains a headless live link, an end-to-end test can drive it like
the fake.

## 11. Later work this design leaves room for

### 11.1 Function block internals, arrays and structures

Deferred (§0). It comes back when a plant test needs the value of a timer's
`Q`, an array element or a structure's field.

The editor side gets most of it from the debugger. It reads values only
through DAP, named by `evaluateName` (§4). When IronPLC's debugger shows a
structure's fields and an array's elements, as the Variable Inspection Model
specifies (its §4: children through `variables`, each with its IEC path as
its `evaluateName`), the Variables panel and the values in the source show
them for a live view too, with no new editor code. What OIP needs besides is
for the module to list them:

- **The layout in the container.** The [Variable Inspection Model](variable-inspection-model.md)
  records the layout of structures, arrays and function block instances
  (its §1 and §2). It is not built yet.
- **A path API in `ironplc-vm-variables`.** `find_in(instance, "Timer.Q")` and
  `find("Recipe.Speed")` resolve a path of `.member` and `[i]` steps over
  those tables, and a member reads and writes like a variable of its type.
  The module keeps moving every value through `ironplc-vm-variables`
  ([ADR-0080](../adrs/0080-the-oip-controller-module-wraps-the-vm.md);
  [Value-Level Variable Access §2](vm-variable-access.md#2-one-path-for-values)).
- **The manifest.** Members are named with dots (`Line.Timer.Q`). An array of
  leaves is one entry with `dims`. An array of aggregates uses `[]` and a
  `stride` (`Line.Zones[].Timer.Q`), with at most one `[]` per name and any
  array further out expanded per element ([OIP's manifest][oip-module-doc]).
  Members have no `dir` and no `address`.
- **What doesn't fit.** The variables listed today come first and keep their
  names and addresses. A member that would pass the module's 1 MiB I/O image
  is left out, as an unsupported type is today, so nothing that compiles to
  OIP today stops compiling.
- **The payload.** Its version goes up, and an entry carries a path and an
  array's dimensions and stride.
- **The editor.** `ironplc/liveLocations` names members and constant array
  elements, and a function block's source shows the values of one instance
  the user picks.

### 11.2 Other later work

- **Replay in IronPLC's debugger.** A recording would need every scan's
  inputs. The stream samples at most ten times a second, so it cannot be the
  recording. The `ironplc-oip` debug type does not prevent a later launch that
  replays a recording in IronPLC's VM with full breakpoints.
- **Line breakpoints in the live simulation.** The adapter answers
  `setBreakpoints` already, with every breakpoint unverified
  (REQ-LV-vscode-033). Freezing the simulation at a line needs OIP to let a
  module pause inside a scan, which version 1 of the interface has no way to
  do. If OIP adds one, the adapter verifies breakpoints and reports `stopped`
  with reason `breakpoint`.
- **Holding a force through the scan** (§8.1).
- **More than one instance of a program type** (§6.1).
- **Applying operator `uses` and faults in a replay**, if the live link gains
  a way to.
- **IronPLC's debugger on the same interface.** The debugger can implement
  `ironplc/values`, `ironplc/stepUntil` and `ironplc/liveState` once the
  container's debug section records each program instance's name, as it
  records each task's, so that it names `Line.Eye` as a live view does (§4.2).
- **A failed test in Variable History, from the runner.** The runner records
  more than live view can. Run with `--trace` naming the variables, it gives
  every scan up to the failure, a one-scan pulse at its true length, with no
  desktop app and in a remote workspace. On the end-to-end fixture's must-fail
  test at the pinned commit, a counter that changes every scan gave 248 changes
  with `--trace`, and 149 in the default lead-up, which samples a variable no
  check reads at each physics step. The Testing panel could show a failed test
  in Variable History from that trace. The report gives times and no scan
  numbers, and `--trace` takes the names on the command line, which limits how
  many fit.

## 12. Amendments to other documents

[Variable History](variable-history.md) §3.1 gains `sampled`: `true` in an
answer to `ironplc/variableList` says the history's scan numbers count samples
a source took, not the program's scans, and the display then says it shows
samples (its §4.2). A source that records every scan leaves it out.

[Writing and Forcing Variables in the Debugger](https://github.com/ironplc/ironplc/pull/3042)
names a variable by `evaluateName` in its requests and in
`ironplc/forcesChanged`, and gives the event's `value` as optional, with
`bySession` and `around` where an adapter knows them (§4.2).

The VS Code extension's README and the how-to guide
[Run a Program in the Open Industry Project](../../docs/how-to-guides/integrations/open-industry-project/run-a-program.rst)
gain plant tests in the Testing panel and live view when they land. The guide
says who IronPLC's OIP output is for: code written for TwinCAT, tested
unchanged.
