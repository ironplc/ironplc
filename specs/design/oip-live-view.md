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

### What VS Code adds

The CI loop works today with `ironplcc compile --output-format oip` and OIP's
test runner. IronPLC's own OIP end-to-end test does exactly this
([issue 3023](https://github.com/ironplc/ironplc/issues/3023)). This design
brings the loop into VS Code, on any OS, with only what OIP's own app cannot
give: the TwinCAT source, which OIP never sees.

- **Plant tests in the Testing panel** (§2). VS Code runs the same OIP test
  runner CI runs, on the module built from the TwinCAT project. It needs no
  OIP desktop app. A failed check points to the check in the test file and to
  the variable's declaration in the TwinCAT source.
- **Open a failed test in live view** (§3). OIP's desktop app runs the module
  and the scene. VS Code replays the test's inputs up to the moment it failed,
  and pauses there.
- **Live view** (§4 to §9). Values appear beside the variables in the TwinCAT
  source while the line runs. F5 and the debug toolbar run, pause, step and
  restart the simulation. Send to OIP loads a fix, compile errors show in
  Problems, and a fault shows with its V code.

OIP's desktop app already has a Watch list, forcing, a speed control and
replay beside the scene, and they work on IronPLC's module. Live view does not
copy them.

It is tracked by [issue 2982](https://github.com/ironplc/ironplc/issues/2982).

### The decided experience

Garret decided the live view experience on 2026-12-26:

1. **Setup once.** Install IronPLC (the CLI and the VS Code extension) and
   OIP's desktop app, and open a scene in OIP.
2. **Run.** In VS Code, "IronPLC: Run in OIP", or F5 with an OIP launch
   configuration, compiles the program. The first time, OIP asks the user to
   allow IronPLC to read values, force and load programs. The program replaces
   the line's controller, and the line runs.
3. **Values in the source.** Current values appear beside the variables in the
   source and update several times a second, with BOOLs highlighted. ~~A Live
   Values panel lists every variable, like a TwinCAT watch list, with a filter
   and pinning.~~
4. **Toolbar.** A VS Code toolbar pauses, resumes and steps OIP's simulation,
   ~~and changes its speed~~.
5. ~~**Write and force.** Clicking a value writes it once, or forces it until
   it is released.~~ Forces are marked in VS Code and in OIP, and one command
   releases them all.
6. **Send.** Saving doesn't reload by default. "Send to OIP" (or F5)
   recompiles and reloads, and the program starts over with fresh state. A
   setting turns on reload-on-save. If compilation fails, the errors show in
   Problems and OIP keeps the old program.
7. **Faults.** A fault, such as V4010 for a runaway loop, shows in VS Code with
   its code and the task's name.
8. **Disconnect.** Disconnecting releases all forces.
9. ~~**Everything a TwinCAT user expects.** Live view shows function block
   internals, arrays and structures, which the module's manifest lists.~~

Later the same day Garret decided the changes struck through above:

- The design leads with testing unchanged TwinCAT code against a simulated
  plant in CI.
- It adds the Testing panel and the replay of a failed test.
- It defers item 9 (§11).
- It cuts what OIP's own app already does: the Live Values panel, writing and
  forcing from VS Code, and the speed control.

Forces still come from a replay, which forces the test's inputs (§3), so items
5 and 8 keep marking and releasing them. §0 records every question and its
answer.

### How it works

OIP's desktop app hosts a local HTTP service, the [live link][live-link]
(version 1, experimental). A client can use it to load a controller module,
stream values, force them and control the simulation. The VS Code extension is
that client. The language server builds the module and tells the editor where
each listed name appears in the source, `.TcPOU` files included. A live view is
a VS Code debug session, so F5, the debug toolbar and Restart work as users
expect. Values never go through the Debug Adapter Protocol (DAP), because
VS Code shows DAP values only while the debuggee is stopped
([ADR-0089](../adrs/0089-oip-live-view-is-a-debug-session-whose-values-bypass-dap.md)).
The VS Code extension shows them as editor decorations.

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
  Rust. This design does not design around browser support. Garret is asking
  OIP's owner about it.
- **The live link and the project test format, version 1**, read at the
  commit IronPLC pins for its OIP end-to-end test,
  `cd4b1d420df19aea7884d25b668b9ac65b511ae1`. OIP marks both experimental, so
  this is documented as experimental too.
- **Facts to confirm against OIP before the first release:**
  - which unit a controller module's time and date values stream in. The live
    link documents a `TIME` as milliseconds, and nanoseconds for the other time
    types of OIP's own engine; this design takes the manifest's unit
    (REQ-OIP-oip-036);
  - that `stop` then `run` starts the scene afresh, as a test does (§3).

### Requirements and conformance

Testable claims carry `REQ-LV-<slug>-NNN` identifiers per
[Development Standards — Design Requirement](../steering/development-standards.md#design-requirement).
`LV` is for **L**ive **V**iew. The Rust slug is `cli` (the language server).

The VS Code extension's claims use the slug `vscode`. The extension is not a
crate, and today no check ties a requirement ID to a TypeScript test. By
Garret's decision (§0), the change that implements the first `vscode`
requirement extends the extension's `check-invariants` script: every
`REQ-<AREA>-vscode-NNN` in a design document the script lists must appear in a
`*.test.ts` file, as the Rust meta-test requires of `#[spec_test]`. The same
change adds the slug to the Design Requirement section of the development
standards.

This file is not registered in any crate's `build.rs` yet. Each
implementation change registers it with the crate whose requirements it
implements and adds a test for each, with a real assertion.

## 0. Decisions

Garret answered each question below on 2026-12-26.

| Question | Answer |
|----------|--------|
| What does IronPLC release on disconnect and with "release all forces"? OIP holds one force per name, and its `"all": true` also releases forces set in OIP's own editor. | Only the forces IronPLC set in this session, by name (§8.2). Forces set only in OIP survive. If OIP's editor forced one of the same names, that force goes too, because OIP holds one force per name. |
| During a live view, what does F5 do while the simulation is paused? | It resumes, as in every VS Code debugger. While the simulation runs, F5 sends the program to OIP. Restart (Ctrl+Shift+F5) and "Send to OIP" always send (§5.2). |
| How are the VS Code extension's requirements tracked? | With the slug `vscode` and a check in the extension's `check-invariants` (§Requirements and conformance). |
| What use case does the design lead with? | Testing against a simulated plant in CI, and then specifically testing unchanged TwinCAT code (§Overview). |
| What connects a project test to VS Code? | Both: the Testing panel runs the project's tests through OIP's runner, and a failed test opens in live view with its inputs replayed (§2, §3). |
| Is item 9 (function block internals, arrays and structures) in scope? | No; deferred (§11). |
| When item 9 returns, what happens to a member that doesn't fit in the module's I/O image? | It is left out of the manifest, as a variable of an unsupported type is today. The variables listed today keep their entries and addresses (§11). |
| Does VS Code repeat what OIP's own app does with the module? | No: the Live Values panel, writing and forcing from VS Code, and the speed control are cut (§Overview). |

## 1. Architecture

```
  VS Code                                                  OIP desktop app
 ┌──────────────────────────────────────────────┐        ┌────────────────────┐
 │ IronPLC VS Code extension                    │        │ live link          │
 │                                              │  HTTP  │ 127.0.0.1:5190     │
 │  Testing panel ── runs ──► OIP test runner   │        │                    │
 │   (project tests)          (Node, headless)  │        │                    │
 │       │ "Open in Live View"                  │        │                    │
 │       ▼                                      │        │                    │
 │  live view session ── inline debug adapter ──┼────────┼─ pair, hello,      │
 │   ├─ live link client ───────────────────────┼────────┼─ stream, force,    │
 │   ├─ live model (values, forces, state)      │        │  release, control, │
 │   └─ editor decorations                      │        │  program           │
 │                                              │        │ controller module  │
 │  language client ────────────────────────────┼──┐     └────────────────────┘
 └──────────────────────────────────────────────┘  │ LSP (stdio)
                                                   ▼
                                   ironplcc lsp: ironplc/oipBuild,
                                                 ironplc/liveLocations
```

The **Testing panel** finds the OIP projects in the workspace and runs their
tests with OIP's runner. The **live view session** owns one connection to OIP
for one VS Code debug session. The **live model** holds what OIP last reported:
the manifest IronPLC sent, the value of each streamed name, the forced names,
and the simulation state. The decorations and the debug adapter read the live
model. Neither talks to OIP directly.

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
but it can step the simulation to a time
(`POST /v1/control {"action":"step","until":t}`) and force a value. The VS Code
extension replays the test with them:

1. Start a live view session if none is active (§4, §5), with the program
   built from the same source the test ran.
2. `stop`, then `run`, so the scene starts afresh.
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

**REQ-LV-vscode-020** "Open in Live View" on a failed test sends `stop` and then `run`, and then, for each input in order of `at` with equal times in file order, a `step` with `until` equal to its `at` followed by a `POST /v1/force` of its `tag` and value.

**REQ-LV-vscode-021** After the last input, it steps until the earliest `failedAt` of the test's failed checks, and leaves the simulation paused.

**REQ-LV-vscode-022** A force sends `{"program":<hello.program.id>,"values":{<tag>:<value>}}`, where a BOOL is a JSON Boolean, `{"text": …}` is its text, a quoted IEC `TIME` literal is its milliseconds, a quoted 64-bit integer stays a string of digits, and any other number is a JSON number.

**REQ-LV-vscode-023** A step longer than 120 s of simulated time is sent as several steps of at most 120 s, OIP's limit.

**REQ-LV-vscode-024** A force OIP refuses, because the tag is not a variable the manifest lists (such as a tag only a part publishes), stops the replay paused at that input's time, with a message naming the tag.

**REQ-LV-vscode-025** A test with operator `uses` or injected faults is replayed only up to the earliest of them, and stops paused there with a message that live view cannot replay them.

**REQ-LV-vscode-026** Each force a replay sets that OIP does not refuse is added to the session's own forces (§8).

The replay is close to the test run, not identical to it. The runner applies
an input at the scan it belongs to, while the live link applies it once the
step has stopped, so a check that depends on the first scans after an input
can come out differently. The step and the physics plan are the same: OIP's
Play and its test runner compile the same plan. The VS Code extension cannot
tell which project OIP's desktop app has open, so the replay says which
project it expects, and the user opens it in OIP.

## 4. What goes through DAP

A live view is a debug session of type `ironplc-oip`, with an adapter that
runs inside the VS Code extension (`DebugAdapterInlineImplementation`). It
starts no process. ADR-0089 gives the reasons. DAP carries the session's
lifecycle and the simulation control the debug toolbar already has buttons
for. It never carries live values.

**REQ-LV-vscode-030** The VS Code extension contributes a debugger of type `ironplc-oip` whose adapter runs in the VS Code extension's own process.

**REQ-LV-vscode-031** The adapter answers `initialize` with `supportsRestartRequest` and `supportsTerminateRequest` true, and `supportsSetVariable`, `supportsConditionalBreakpoints`, `supportsFunctionBreakpoints` and `supportsDataBreakpoints` false.

| DAP request | What the adapter does |
|-------------|-----------------------|
| `launch` | Connects (§5), builds and sends the program (§5.2), and opens the stream (§6.3). It answers once OIP has loaded the program, or with the error that stopped it. |
| `threads` | One thread, "OIP simulation". |
| `pause` | `POST /v1/control {"action":"pause"}` |
| `continue` | `POST /v1/control {"action":"resume"}` |
| `next`, `stepIn`, `stepOut` | `POST /v1/control {"action":"step"}`: one physics step |
| `restart` | Send to OIP (§5.2) |
| `disconnect`, `terminate` | Releases IronPLC's forces and closes the stream (§9) |
| `stackTrace` | While paused, one frame named after the simulated time (`OIP simulation at 12.30 s`), with no source |
| `scopes`, `variables` | While paused, one scope per program instance and one for globals, each listing the manifest's variables in it with the values the live model holds |
| `evaluate` | While paused, the value of a listed name from the live model |
| `setBreakpoints` | Every breakpoint unverified, with the message "Line breakpoints are not available while the program runs in OIP" |

**REQ-LV-vscode-032** When the live model's state turns from not paused to paused, for whatever reason (the toolbar, a replay, OIP's own toolbar, or an OIP breakpoint on a tag), the adapter sends a `stopped` event with reason `pause`, or `step` when it follows a `next`, `stepIn` or `stepOut`. When the state turns back to running, it sends a `continued` event.

**REQ-LV-vscode-033** `setBreakpoints` answers every breakpoint with `verified` false and a message saying line breakpoints are not available in OIP.

**REQ-LV-vscode-034** While paused, `scopes` returns one scope per program instance the manifest names and one for globals, and `variables` for a scope returns its variables in manifest order with the values the live model holds; while running, `scopes` returns no scopes.

The Variables panel fills only while the simulation is paused, as it does for
every debugger. The decorations are what update while the line runs. The
`ironplc` debug type, which runs a program in IronPLC's own VM with
`ironplcvmd`, does not change.

## 5. Connecting and sending

The live link is at `http://127.0.0.1:5190`, and OIP refuses any other `Host`.
The address is therefore not a setting.

**REQ-LV-vscode-040** Every live link request goes to `http://127.0.0.1:5190`, except when the environment variable `IRONPLC_OIP_LIVE_LINK` names another base URL, which the VS Code extension's tests use.

### 5.1 Pairing and the token

The first time, the VS Code extension pairs: it asks OIP for a token, and OIP
asks the user. It asks for `force`, for the replay, `control`, for the toolbar
and the replay, and `load`, to send the program. Reading needs no permission.
OIP shows the list in its prompt.

**REQ-LV-vscode-041** With no stored token, the VS Code extension sends `POST /v1/pair` with `{"name":"IronPLC","wants":["force","control","load"]}` and stores the token in the answer.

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

**REQ-LV-vscode-045** After pairing, the VS Code extension reads `allowed` from `GET /v1/hello`. Without `load`, the launch fails with an `E####` problem; without `control`, the toolbar's actions and "Open in Live View" say which permission is missing; without `force`, "Open in Live View" says so.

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

"Send to OIP" (the command, Restart, or F5 while running) does the same as the
first launch from the build on:

1. Request `ironplc/oipBuild`. On `{"ok":false}`, stop: the errors are in
   Problems, and OIP keeps the program it has.
2. `POST /v1/program` with `{"wasm", "manifest", "name"}`.
3. `POST /v1/control` with `reload` when the simulation runs, or `run` when it
   is stopped. OIP starts the program on fresh memory, so every variable
   starts from its initial value (item 6).

**REQ-LV-vscode-049** A build answered `{"ok":false}` sends nothing to OIP, and shows a message that points to Problems.

**REQ-LV-vscode-050** After a successful build, the VS Code extension sends `POST /v1/program` with the build's `wasm`, `manifest` and `name`, then `POST /v1/control` with `reload` if `hello` said the simulation was running and `run` otherwise.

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

| Type in the manifest | Shown as |
|----------------------|----------|
| `BOOL` | `TRUE` or `FALSE` |
| integer, bit string, `REAL`, `LREAL` | the number OIP sends, or its text (`NaN`, `Infinity`, or the digits of a 64-bit integer) |
| `TIME`, `LTIME` | an IEC duration literal (`T#1s200ms`), from the manifest's `unit` |
| `DATE`, `LDATE`, `TOD`, `LTOD`, `DT`, `LDT` | an IEC literal (`D#2026-12-26`, `TOD#08:30:00`, `DT#2026-12-26-08:30:00`), from the manifest's `unit` |
| `STRING`, `WSTRING` | the text in single quotes |
| an enumeration | the number, as the manifest lists it (REQ-OIP-oip-022) |

This formats the JSON values OIP sends. It does not decode VM storage, so it
does not duplicate [Variable Value Rendering](variable-value-rendering.md),
which formats what the VM holds.

**REQ-LV-vscode-062** Each location shows its value as the table above formats it, and a `TRUE` BOOL with the theme colour `ironplc.liveValue.trueBackground`.

**REQ-LV-vscode-063** While the session is disconnected (§9.2), or OIP runs another program (§6.3), no location shows a value.

### 6.3 Which values, and from which program

`hello` names the running program's source, which for a module is the
manifest's `source.sha256` (REQ-OIP-oip-001). OIP's guidance is to hide values
when the source is not the one a client expects, because two programs can use
the same name for different signals.

**REQ-LV-vscode-064** When `hello.program` is null, or its `source` is not the `source.sha256` of the manifest IronPLC last sent, no location shows a value, and the status bar says OIP runs another program, with an action that runs "Send to OIP".

The live link sends at most ten updates a second of wall time, so a pulse
shorter than that can be missed. Pausing and stepping, which a replay does,
show the exact state at a moment. Each stream is opened with the names it
watches. The VS Code extension watches only the names visible editors show.
When that set changes, it opens a stream for the new set, then closes the old
one when the new one's first `values` event arrives, so no update is lost in
between.

**REQ-LV-vscode-065** The VS Code extension's stream names exactly the listed names that a visible editor shows, at most 20,000 of them.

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

**REQ-LV-vscode-070** When the state's `fault` becomes text, the VS Code extension shows an error with the first `V####` code in it, the task's name from the first `task <n> <name>` in it, and the rest of the text, with an action that opens the code's help page; when the text holds no V code, it shows the text as it is.

**REQ-LV-vscode-071** While the state's `fault` is text, the status bar says the program has faulted, with the V code, and the adapter writes the text to the Debug Console as an `output` event.

**REQ-LV-vscode-072** A `fault` that becomes `null`, as after "Send to OIP", clears the fault from the status bar.

A fault does not stop the debug session. The fault is the program's, not the
simulation's, and sending a corrected program is the next step. A plant test
that faults shows the fault in the runner's report, and so in the Testing
panel.

## 8. The replay's forces

VS Code sets forces only when it replays a test (§3). OIP's `forced` list holds
every forced name, whoever forced it, and OIP's own editor marks them.

### 8.1 How forces show

**REQ-LV-vscode-080** A name in the live model's forced set shows a force marker beside its locations, and its tooltip says "forced by the replay of <test>" when it is among the session's own forces, and "forced in OIP" otherwise.

**REQ-LV-vscode-081** A name OIP lists in a force's `around` shows a note that OIP writes its forced value before and after each scan, so the program can change it during a scan.

The module exports no `oip_force` (REQ-OIP-oip-030), so OIP writes a forced
value before and after each scan, and lists each forced variable in `around`.
Holding a value through the scan would need a force table in the VM, which
[Debugger Support](debugger-support.md) leaves to a design of its own. This
design neither needs it nor blocks it.

### 8.2 Release all

"IronPLC: Release All Forces" releases the session's own forces that OIP still
lists as forced (Garret's decision, §0). OIP holds one force per name, so a
name forced both by IronPLC and in OIP's editor is released too. A force set
only in OIP's editor is kept.

**REQ-LV-vscode-082** "Release All Forces" sends one `POST /v1/release` with `{"program":<id>,"names":[…]}` naming each of the session's own forces that the live model's forced set holds, and no other name; with none, it sends nothing; IronPLC never sends `"all": true`.

**REQ-LV-vscode-083** A name that leaves OIP's forced set, whoever released it, leaves the session's own forces.

## 9. Ending and losing the connection

### 9.1 Disconnecting

Stopping the debug session (the toolbar's Stop, or closing VS Code) releases
IronPLC's forces (item 8, §8.2) and closes the stream. It leaves the simulation
and the program in OIP as they are: OIP owns the simulation, and the line
running on is what the user sees in OIP.

**REQ-LV-vscode-100** `disconnect` and `terminate` send the release of REQ-LV-vscode-082 before the adapter answers, then close every stream; they send no `/v1/control` action.

**REQ-LV-vscode-101** When the VS Code extension is deactivated during a session, it sends the same release, then closes every stream.

### 9.2 OIP closes or reloads

Closing OIP, reloading its page, turning off the link, or *Remove* in its
client list ends the stream and revokes the token. The debug session stays,
shows that it is disconnected, and tries to connect again.

**REQ-LV-vscode-102** When a stream ends with an `error` event, or the connection is lost, the session is marked disconnected, every value is cleared, and the VS Code extension connects again every 2 seconds until it succeeds or the session ends; a `401` on reconnecting pairs again (REQ-LV-vscode-044).

**REQ-LV-vscode-103** After reconnecting, the session's own forces are reduced to the names `hello.forced` holds, and §6.3 decides whether values show.

## 10. Testing

None of this needs OIP's desktop app to test.

### 10.1 Fakes

The VS Code extension's unit tests use two fakes:

- **A fake live link**: a Node HTTP server on a free port that implements the
  requests §3 to §9 use, with the status codes, bodies and events of the live
  link's documentation. It records what it receives, and a test changes its
  state (paused, a fault, a forced name, a reload). The functional tests start
  it and set `IRONPLC_OIP_LIVE_LINK` (REQ-LV-vscode-040).
- **A fake test runner**: a script that `ironplc.oip.testRunner` can name,
  which records its arguments and prints a report and exit code a test chooses.

The live link client, the live model, the debug adapter's logic, the replay,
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

### 11.1 Function block internals, arrays and structures (item 9)

Deferred by Garret's decision (§0). It comes back when a plant test needs the
value of a timer's `Q`, an array element or a structure's field. What it needs
is known:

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

## 12. Amendments to other documents

The VS Code extension's README and the how-to guide
[Run a Program in the Open Industry Project](../../docs/how-to-guides/integrations/open-industry-project/run-a-program.rst)
gain plant tests in the Testing panel and live view when they land. The guide
says who IronPLC's OIP output is for: code written for TwinCAT, tested
unchanged.
