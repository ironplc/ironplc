# Design: Live View of a Program Running in OIP

status: proposed
date: 2026-12-26

## Overview

The [OIP controller module](oip-controller-module.md) lets the Open Industry
Project (OIP) simulator run an IronPLC program. This design covers **live
view**: from VS Code, the user watches the values of that program while the
simulated line runs, and changes them. They also pause, step and speed up the
simulation, send a new version of the program, and see faults. It is tracked
by [issue 2982](https://github.com/ironplc/ironplc/issues/2982).

Garret decided the user experience on 2026-12-26:

1. **Setup once.** Install IronPLC (the CLI and the VS Code extension) and
   OIP's desktop app, and open a scene in OIP.
2. **Run.** In VS Code, "IronPLC: Run in OIP", or F5 with an OIP launch
   configuration, compiles the program. The first time, OIP asks the user to
   allow IronPLC to read values, force and load programs. The program replaces
   the line's controller, and the line runs.
3. **Values in the source.** Current values appear beside the variables in the
   source and update several times a second, with BOOLs highlighted. A Live
   Values panel lists every variable, like a TwinCAT watch list, with a filter
   and pinning.
4. **Toolbar.** A VS Code toolbar pauses, resumes and steps OIP's simulation,
   and changes its speed.
5. **Write and force.** Clicking a value writes it once, or forces it until it
   is released. Forces are marked in VS Code and in OIP, and one command
   releases them all.
6. **Send.** Saving doesn't reload by default. "Send to OIP" (or F5)
   recompiles and reloads, and the program starts over with fresh state. A
   setting turns on reload-on-save. If compilation fails, the errors show in
   Problems and OIP keeps the old program.
7. **Faults.** A fault, such as V4010 for a runaway loop, shows in VS Code with
   its code and the task's name.
8. **Disconnect.** Disconnecting releases all forces.
9. **Everything a TwinCAT user expects.** Live view shows function block
   internals (a timer's `Q` and `ET`), arrays and structures. To make that
   possible, the module's manifest lists them.

This document designs exactly that. §0 records the questions the design
raised and Garret's answers.

### How it works, in one paragraph

OIP's desktop app hosts a local HTTP service, the [live link][live-link]
(version 1, experimental). A client can use it to load a controller module,
read and stream values, write and force them, and control the simulation. The
VS Code extension is that client. The language server builds the module and
tells the editor where each listed name appears in the source. An OIP live
view is a VS Code debug session, so F5, the debug toolbar and Restart work as
users expect. Values never go through the Debug Adapter Protocol (DAP), though,
because VS Code shows DAP values only while the debuggee is stopped
([ADR-0087](../adrs/0087-oip-live-view-is-a-debug-session-whose-values-bypass-dap.md)).
The editor shows them with decorations and a tree view of its own.

[live-link]: https://github.com/Open-Industry-Project/Open-Industry-Project/blob/cd4b1d420df19aea7884d25b668b9ac65b511ae1/docs/live-link.md
[oip-module-doc]: https://github.com/Open-Industry-Project/Open-Industry-Project/blob/cd4b1d420df19aea7884d25b668b9ac65b511ae1/docs/controller-module.md

### Scope

In scope:

- The VS Code extension's OIP session: connecting and pairing, sending a
  program, showing values, controlling the simulation, writing, forcing,
  faults and disconnecting.
- The two language server requests the session uses.
- Listing function block instances, arrays and structures in the manifest,
  and what `ironplc-vm-variables` and the module need for it.

Out of scope, and not blocked by this design (§12):

- Replaying a recorded run in IronPLC's debugger with full breakpoints.
- Line breakpoints that freeze the live simulation. These would need OIP
  changes.
- Holding a forced value through a scan (OIP's `oip_force`, §7.3).
- VS Code remote workspaces (SSH, WSL, containers). The live link listens on
  `127.0.0.1` of the machine running OIP, so live view needs the VS Code
  extension to run on that machine too.

### Dependencies

- **OIP's desktop app.** Only the desktop app hosts the live link; the browser
  version of OIP does not. The current desktop app has to be built from
  source, because the published downloads predate OIP's move to Rust. This
  design does not design around browser support. Garret is asking OIP's owner
  about it.
- **The live link, version 1**, read at the commit IronPLC pins for its OIP
  end-to-end test, `cd4b1d420df19aea7884d25b668b9ac65b511ae1`
  ([issue 3023](https://github.com/ironplc/ironplc/issues/3023)). OIP marks
  version 1 experimental, so live view is documented as experimental too.
- **Units of streamed times and dates.** The live link documents a `TIME` as
  milliseconds, and says OIP's own ST engine reports `LTIME`, `LDATE`, `LTOD`
  and `LDT` in nanoseconds. It does not say which unit a controller module's
  time and date variables are streamed in. This design takes the unit and size
  the manifest declares (REQ-OIP-oip-036), and that has to be confirmed against
  OIP before the first release (§5.3).
- **The [Variable Inspection Model](variable-inspection-model.md).** Item 9
  needs the container to describe the layout of structures, arrays and
  function block instances (that design's §1 and §2), which it does not do
  today. §10 builds on those tables.

### Requirements and conformance

Testable claims carry `REQ-LV-<slug>-NNN` identifiers per
[Development Standards — Design Requirement](../steering/development-standards.md#design-requirement).
`LV` is for **L**ive **V**iew. The Rust slugs are `cli` (the language server),
`vm-variables`, `oip` and `oip-module`.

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

Each question below came up while writing this design. Garret answered them on
2026-12-26.

| Question | Answer |
|----------|--------|
| What does IronPLC release on disconnect and with "release all forces"? OIP holds one force per name, and its `"all": true` also releases forces set in OIP's own editor. | Only the forces IronPLC set in this session, by name (§7.4). Forces set only in OIP survive. If OIP's editor forced one of the same names, that force goes too, because OIP holds one force per name. |
| During an OIP session, what does F5 do while the simulation is paused? | It resumes, as in every VS Code debugger. While the simulation runs, F5 sends the program to OIP. Restart (Ctrl+Shift+F5) and "Send to OIP" always send (§3.1). |
| What happens to a function block instance, array or structure that doesn't fit in the module's I/O image? | It is left out of the manifest, as a variable of an unsupported type is today. The variables listed today keep their entries and addresses, so a program that compiles to OIP today still compiles to it, and is wired the same (§10.3). |
| How are the VS Code extension's requirements tracked? | With the slug `vscode` and a check in the extension's `check-invariants` (§Requirements and conformance). |

## 1. Architecture

```
  VS Code                                                   OIP desktop app
 ┌───────────────────────────────────────────────┐        ┌────────────────────┐
 │ IronPLC VS Code extension                     │        │ live link          │
 │                                               │  HTTP  │ 127.0.0.1:5190     │
 │  OIP session ── inline debug adapter (DAP) ───┼────────┼─ /v1/pair, hello,  │
 │   │  launch, pause, continue, next,           │        │   variables,       │
 │   │  restart, disconnect                      │        │   stream, write,   │
 │   ├─ live link client ────────────────────────┼────────┼─  force, release,  │
 │   ├─ live model (names, values, forces,       │        │   control, program │
 │   │   state)                                  │        │                    │
 │   ├─ editor decorations                       │        │ controller module  │
 │   └─ Live Values tree view                    │        │ (ironplcc output)  │
 │                                               │        └────────────────────┘
 │  language client ─────────────────────────────┼──┐
 └───────────────────────────────────────────────┘  │ LSP (stdio)
                                                    ▼
                                    ironplcc lsp: ironplc/oipBuild,
                                                  ironplc/liveLocations
```

The **OIP session** owns one connection to OIP for one VS Code debug session.
The **live model** holds what OIP last reported: the manifest IronPLC sent,
the value of each streamed name, the forced names, and the simulation state.
The decorations, the tree view and the debug adapter all read the live model.
None of them talks to OIP directly.

### 1.1 What goes through DAP

An OIP session is a debug session of type `ironplc-oip`, with an adapter that
runs inside the VS Code extension (`DebugAdapterInlineImplementation`). It
starts no process. ADR-0087 gives the reasons. DAP carries the session's
lifecycle and the simulation control the debug toolbar already has buttons
for. It never carries live values.

**REQ-LV-vscode-001** The VS Code extension contributes a debugger of type `ironplc-oip` whose adapter runs in the VS Code extension's own process.

**REQ-LV-vscode-002** The adapter answers `initialize` with `supportsRestartRequest` and `supportsTerminateRequest` true, and `supportsSetVariable`, `supportsConditionalBreakpoints`, `supportsFunctionBreakpoints` and `supportsDataBreakpoints` false.

| DAP request | What the adapter does |
|-------------|-----------------------|
| `launch` | Connects (§2), builds and sends the program (§3), and opens the stream (§4). It answers once OIP has loaded the program, or with the error that stopped it. |
| `threads` | One thread, "OIP simulation". |
| `pause` | `POST /v1/control {"action":"pause"}` |
| `continue` | `POST /v1/control {"action":"resume"}` |
| `next`, `stepIn`, `stepOut` | `POST /v1/control {"action":"step"}`: one physics step |
| `restart` | Send to OIP (§3.2) |
| `disconnect`, `terminate` | Releases IronPLC's forces and closes the stream (§9) |
| `stackTrace` | While paused, one frame named after the simulated time (`OIP simulation at 12.30 s`), with no source |
| `scopes`, `variables` | While paused, one scope per program instance and one for globals, holding the same tree as the Live Values panel (§6), from the live model |
| `evaluate` | While paused, the value of a listed name from the live model |
| `setBreakpoints` | Every breakpoint unverified, with the message "Line breakpoints are not available while the program runs in OIP" |

**REQ-LV-vscode-003** When the live model's state turns from not paused to paused, for whatever reason (the toolbar, OIP's own toolbar, or an OIP breakpoint on a tag), the adapter sends a `stopped` event with reason `pause`, or `step` when it follows a `next`, `stepIn` or `stepOut`. When the state turns back to running, it sends a `continued` event.

**REQ-LV-vscode-004** `setBreakpoints` answers every breakpoint with `verified` false and a message saying line breakpoints are not available in OIP.

**REQ-LV-vscode-005** While paused, `variables` for a scope returns the nodes §6 shows for it, with the values the live model holds; while running, `scopes` returns no scopes.

The Variables panel fills only while the simulation is paused, as it does for
every debugger. The decorations and the Live Values panel are what update
while the line runs. The `ironplc` debug type, which runs a program in
IronPLC's own VM with `ironplcvmd`, does not change.

## 2. Connecting

The live link is at `http://127.0.0.1:5190`, and OIP refuses any other `Host`.
The address is therefore not a setting.

**REQ-LV-vscode-010** Every live link request goes to `http://127.0.0.1:5190`, except when the environment variable `IRONPLC_OIP_LIVE_LINK` names another base URL, which the VS Code extension's tests use.

### 2.1 Pairing

The first time, the VS Code extension pairs: it asks OIP for a token, and OIP
asks the user.

**REQ-LV-vscode-011** With no stored token, the VS Code extension sends `POST /v1/pair` with `{"name":"IronPLC","wants":["write","force","control","load"]}` and stores the token in the answer.

The user experience names reading, forcing and loading. Pairing also asks for
`write`, for item 5's one-off writes, and `control`, for item 4's toolbar. OIP
shows the list in its prompt, so the user sees everything IronPLC asks for.

| OIP's answer | What the user sees |
|--------------|--------------------|
| `200` with a token | Nothing more; the session goes on |
| `403` (refused, or pairing from this client blocked) | An error: OIP refused IronPLC. To try again, choose *Ask again* in OIP's Settings, or use OIP's connection string (§2.3) |
| `503` (another pairing question is open) | An error: answer the question open in OIP, then run again |
| Connection refused | An error: start OIP's desktop app and turn on *Settings > Connections > Live link* |

Each error has its own `E####` code ([Problem Code Management](../steering/problem-code-management.md)),
with a help page.

**REQ-LV-vscode-012** A pairing answered `403` or `503`, and a connection OIP refuses, each end the launch with a different `E####` problem, and store no token.

### 2.2 The token

OIP's token lasts as long as OIP's editor session: closing OIP, reloading its
page, turning off the link or *Remove* in OIP's client list revokes it. A token
saved across OIP restarts would therefore rarely work. It is still kept,
because VS Code reloads its window more often than OIP restarts.

**REQ-LV-vscode-013** The token is stored in VS Code's `SecretStorage`, never in settings, the workspace, a log or the output channel.

**REQ-LV-vscode-014** A request answered `401` deletes the stored token and pairs again once (§2.1); a second `401` in a row ends the session with an `E####` problem.

**REQ-LV-vscode-015** After pairing, the VS Code extension reads `allowed` from `GET /v1/hello`. An action whose permission is missing is disabled in the editor and the panel, and its tooltip names the missing permission. Without `load`, the launch fails with an `E####` problem.

### 2.3 OIP's connection string

OIP's *Settings > Connections* offers a connection string,
`http://127.0.0.1:5190#<token>`, for clients that do not pair. Its token starts
read-only, and the user turns on each permission in OIP.

**REQ-LV-vscode-016** The command "IronPLC: Use OIP Connection String" takes the string in a password input box, refuses one whose address is not `127.0.0.1:5190` or `localhost:5190`, and stores only the part after `#` as the token (§2.2).

## 3. Sending a program

### 3.1 Starting a session

"IronPLC: Run in OIP" starts a debug session with the configuration
`{"type":"ironplc-oip","request":"launch","name":"IronPLC: Run in OIP"}`.
The same configuration in `launch.json` makes F5 do it. Its only optional
attribute is `fuelPerScan`, which does what `--oip-fuel-per-scan` does
(REQ-OIP-cli-004).

**REQ-LV-vscode-020** The command `ironplc.runInOip` starts a debug session of type `ironplc-oip`, and F5 with no `launch.json` in a workspace whose active editor is an IronPLC source offers that configuration beside the `ironplc` one.

**REQ-LV-vscode-021** During an `ironplc-oip` session, F5 resumes while the simulation is paused, and runs "Send to OIP" while it runs.

### 3.2 Building and loading

The language server builds the module, because it already analyses the
workspace's project with the user's profile, dialect and libraries, and
publishes the result to Problems. A build that fails shows its errors where
every other error shows.

**REQ-LV-cli-001** The language server's `ironplc/oipBuild` request compiles the workspace's project with the settings it analyses it with, and answers `{"ok":true,"wasm":<base64>,"manifest":<object>,"name":<string>}`, where `wasm` and `manifest` are the two files `ironplcc compile --output-format oip` writes for that project, and `name` is the workspace folder's name.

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

**REQ-LV-vscode-022** A build answered `{"ok":false}` sends nothing to OIP, and shows a message that points to Problems.

**REQ-LV-vscode-023** After a successful build, the VS Code extension sends `POST /v1/program` with the build's `wasm`, `manifest` and `name`, then `POST /v1/control` with `reload` if `hello` said the simulation was running and `run` otherwise.

**REQ-LV-vscode-024** A `409` from `POST /v1/program` shows OIP's reason in an `E####` problem, and the session keeps showing the program OIP still runs.

### 3.3 Reload on save

**REQ-LV-vscode-025** The setting `ironplc.oip.reloadOnSave`, `false` by default, makes saving an IronPLC source in the workspace run "Send to OIP" while an `ironplc-oip` session is active; with it `false`, saving sends nothing.

## 4. Watching values

### 4.1 Is OIP running the program IronPLC sent?

`hello` names the running program's source, which for a module is the
manifest's `source.sha256` (REQ-OIP-oip-001). OIP's guidance is to hide values
when the source is not the one a client expects, because two programs can use
the same name for different signals.

**REQ-LV-vscode-030** When `hello.program` is null, or its `source` is not the `source.sha256` of the manifest IronPLC last sent, the editor and the panel show no values, and the panel and the status bar say OIP runs another program, with an action that runs "Send to OIP".

### 4.2 The stream

The live link sends at most ten updates a second of wall time, so a pulse
shorter than that can be missed. Each stream is opened with the names it
watches. The VS Code extension watches only the names it shows: names in
visible editors (§5), names under expanded nodes of the panel, and pinned
names (§6). When that set changes, it opens a stream for the new set, then
closes the old one when the new one's first `values` event arrives, so no
update is lost in between. The live link allows eight streams and 40,000
names.

**REQ-LV-vscode-031** The VS Code extension's stream names exactly the listed names that a visible editor or the panel shows, at most 20,000 of them, and the panel says when it shows more than it watches.

**REQ-LV-vscode-032** A `values` event replaces the live model's value of each name it carries, and leaves every other name's value as it was; a `hello` event clears every value, and `forced` replaces the set of forced names.

**REQ-LV-vscode-033** The editor and the panel redraw at most once per `values` event, and at most ten times a second.

## 5. Values in the source

### 5.1 From a manifest name to the source

A manifest name such as `Line.Eye` or `Line.Timer.Q` has to show beside the
right declaration and uses. The language server makes the mapping, from the
text as it is now: instance `Line` is of program type `Conveyor`, so `Eye`
in `Conveyor`'s declarations and body is `Line.Eye`. Asking again after each
edit keeps values beside their variables while the user edits, before the
program is sent again.

**REQ-LV-cli-010** The language server's `ironplc/liveLocations` request, given a document, answers a list of locations: each a range in that document, `declaration` or `use`, and the name it shows (below).

**REQ-LV-cli-011** In a program type's declarations and body, a variable's name is the name of the instance of that type, a dot, and the variable's name: `Line.Eye`. When no instance of the type exists, its locations are not listed.

**REQ-LV-cli-012** A use of a member of a function block instance or structure is listed with its full path (`Line.Timer.Q`, `Line.Pos.X`), and an element of an array whose subscripts are all integer literals is listed with them (`Line.Lamps[3]`); an element with any other subscript is not listed.

**REQ-LV-cli-013** In a function block type's declarations and body, a location's name is relative to the function block (`Timer.Q`), and the answer names the function block type.

**REQ-LV-cli-014** A global's locations, in a global variable list or as a use, are named by the global's own name or path.

A configuration today runs at most one instance of each program type
([issue 1613](https://github.com/ironplc/ironplc/issues/1613)), so a program
type's names map to one instance. When that limit is lifted, the response
gains the instance as a choice, and the editor shows one instance at a time.
That is not designed here.

**REQ-LV-vscode-040** The editor requests `ironplc/liveLocations` for each visible IronPLC source when it becomes visible, and again after an edit, at most twice a second.

**REQ-LV-vscode-041** A location whose name the manifest does not list, or whose value the live model does not hold, shows nothing.

### 5.2 Function block bodies

A function block type usually has more than one instance. The editor shows
the values of one instance in a function block's source. The user picks it
with "Show in Source" on an instance in the Live Values panel. Until then, a
type with exactly one listed instance shows that one, and a type with more
shows none.

**REQ-LV-vscode-042** A function block type's locations show the values of the instance chosen with "Show in Source", or of its only listed instance, by prefixing the instance's path to each location's name; with several instances and none chosen, they show nothing.

### 5.3 How a value looks

Values show after the location as faint text, like TwinCAT's online view. A
BOOL that is `TRUE` gets a highlighted background. A forced name shows a
marker (§7.3). Hovering a value shows its full name and type, with "Write",
"Force" and "Release" as command links.

| Type in the manifest | Shown as |
|----------------------|----------|
| `BOOL` | `TRUE` or `FALSE` |
| integer, bit string, `REAL`, `LREAL` | the number OIP sends, or its text (`NaN`, `Infinity`, or the digits of a 64-bit integer) |
| `TIME`, `LTIME` | an IEC duration literal (`T#1s200ms`), from milliseconds |
| `DATE`, `LDATE`, `TOD`, `LTOD`, `DT`, `LDT` | an IEC literal (`D#2026-12-26`, `TOD#08:30:00`, `DT#2026-12-26-08:30:00`), from the manifest's `unit` |
| `STRING`, `WSTRING` | the text in single quotes |
| an enumeration | the number, as the manifest lists it (REQ-OIP-oip-022) |

This formats the JSON values OIP sends. It does not decode VM storage, so it
does not duplicate [Variable Value Rendering](variable-value-rendering.md),
which formats what the VM holds.

**REQ-LV-vscode-043** Each location shows its value as the table above formats it, and a `TRUE` BOOL with the theme colour `ironplc.liveValue.trueBackground`.

**REQ-LV-vscode-044** While the session is disconnected (§9.2), or OIP runs another program (§4.1), no location shows a value.

## 6. The Live Values panel

The panel is a tree view in the Run and Debug container, shown during an
`ironplc-oip` session. It is built from the manifest IronPLC sent, so it lists
exactly the names OIP can stream:

- a **Pinned** group at the top;
- one node per program instance, then **Globals**;
- under each, the variables, and under a function block instance, structure
  or array, its members, nested as their names nest.

Each node shows its name, its value (§5.3) and its type. An array with more
than 100 elements groups its elements in ranges of 100, as VS Code's Variables
panel does.

**REQ-LV-vscode-050** The panel's tree holds every name of the manifest IronPLC sent, once each, nested by the parts of its name: an instance or global, then each `.member` and `[index]`.

**REQ-LV-vscode-051** The command "Filter Live Values" keeps only the nodes whose full name contains the text given, ignoring case, with the nodes above them; an empty filter shows every node.

**REQ-LV-vscode-052** "Pin" adds a node to Pinned and "Unpin" removes it; pinned names are kept in the workspace's state, and a pinned name the current manifest does not list is shown as unavailable.

**REQ-LV-vscode-053** On a node whose value can be written, clicking a BOOL writes its opposite once (§7.1); clicking any other node opens the write input.

## 7. Writing and forcing

### 7.1 Write once

A write sets the value once; the program can change it on its next scan.

The input takes what OIP takes: `TRUE` or `FALSE` for a BOOL, a number, an
integer outside ±9,007,199,254,740,991 as its digits, or text for a string.
Times are milliseconds, and the input box says so. The VS Code extension does
not parse IEC literals. That would need a second literal parser beside the
compiler's.

**REQ-LV-vscode-060** A write sends `POST /v1/write` with `{"program":<hello.program.id>,"values":{<name>:<value>}}`, where a BOOL is a JSON Boolean, a number is a JSON number unless it is an integer outside ±9,007,199,254,740,991, which is sent as a string of its digits, and text is a JSON string.

**REQ-LV-vscode-061** A name OIP lists in `refused` shows OIP's reason; a `409` shows that OIP runs another program (§4.1).

**REQ-LV-vscode-062** A variable the manifest marks `constant` offers no write or force.

### 7.2 Force

**REQ-LV-vscode-063** A force sends `POST /v1/force` with the same body as a write, and adds the name to the session's own forces when OIP does not refuse it.

**REQ-LV-vscode-064** A release sends `POST /v1/release` with `{"program":<id>,"names":[<name>]}` and removes the name from the session's own forces; IronPLC never sends `"all": true`.

### 7.3 How forces show

OIP's `forced` list holds every forced name, whoever forced it, and OIP's own
editor marks forced names. VS Code marks every name in the list, and its
tooltip says whether IronPLC forced it in this session or it was forced in
OIP.

**REQ-LV-vscode-065** A name in the live model's forced set shows a force marker in the editor and the panel, and its tooltip says "forced by IronPLC" when it is among the session's own forces and "forced in OIP" otherwise.

**REQ-LV-vscode-066** A name OIP lists in a force's `around` shows a note that OIP writes its forced value before and after each scan, so the program can change it during a scan.

The module exports no `oip_force` (REQ-OIP-oip-030), so OIP writes a forced
value before and after each scan, and lists each forced variable in `around`.
Holding a value through the scan would need a force table in the VM, which
[Debugger Support](debugger-support.md) leaves to a design of its own. This
design neither needs it nor blocks it. A module that exports `oip_force` would
make OIP stop listing names in `around`, and nothing in the VS Code extension
would change.

### 7.4 Release all

"IronPLC: Release All Forces" releases the session's own forces that OIP still
lists as forced (Garret's decision, §0). OIP holds one force per name, so a
name forced both by IronPLC and in OIP's editor is released too. A force set
only in OIP's editor is kept.

**REQ-LV-vscode-067** "Release All Forces" sends one `POST /v1/release` naming each of the session's own forces that the live model's forced set holds, and no other name; with none, it sends nothing.

**REQ-LV-vscode-068** A name that leaves OIP's forced set, whoever released it, leaves the session's own forces.

## 8. Faults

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

**REQ-LV-vscode-071** While the state's `fault` is text, the status bar and the panel's title say the program has faulted, with the V code, and the adapter writes the text to the Debug Console as an `output` event.

**REQ-LV-vscode-072** A `fault` that becomes `null`, as after "Send to OIP", clears the fault from the status bar and the panel.

A fault does not stop the debug session. The fault is the program's, not the
simulation's, and sending a corrected program is the next step.

## 9. Ending and losing the connection

### 9.1 Disconnecting

Stopping the debug session (the toolbar's Stop, or closing VS Code) releases
IronPLC's forces (item 8, §7.4) and closes the stream. It leaves the simulation
and the program in OIP as they are: OIP owns the simulation, and the line
running on is what the user sees in OIP.

**REQ-LV-vscode-080** `disconnect` and `terminate` send the release of REQ-LV-vscode-067 before the adapter answers, then close every stream; they send no `/v1/control` action.

**REQ-LV-vscode-081** When the VS Code extension is deactivated during a session, it sends the same release, then closes every stream.

### 9.2 OIP closes or reloads

Closing OIP, reloading its page, turning off the link, or *Remove* in its
client list ends the stream and revokes the token. The debug session stays,
shows that it is disconnected, and tries to connect again.

**REQ-LV-vscode-082** When a stream ends with an `error` event, or the connection is lost, the session is marked disconnected, every value is cleared, and the VS Code extension connects again every 2 seconds until it succeeds or the session ends; a `401` on reconnecting pairs again (REQ-LV-vscode-014).

**REQ-LV-vscode-083** After reconnecting, the session's own forces are reduced to the names `hello.forced` holds, and §4.1 decides whether values show.

Forces IronPLC set before OIP closed cannot be released by a client that is
not connected. If OIP still holds them after it comes back, the reconnected
session still holds their names and releases them as usual.

## 10. Function blocks, arrays and structures in the manifest

Item 9 needs the manifest to list the members of function block instances,
structures and arrays. OIP's manifest can name them: a deeper name
(`Line.Timer.Q`) is shown and not wired by name, and an array has `dims`,
optionally `stride`, and `[]` in its name for an array of structures
([OIP's manifest][oip-module-doc]). The module reads and writes them only
through `ironplc-vm-variables`, as it does every variable
([ADR-0080](../adrs/0080-the-oip-controller-module-wraps-the-vm.md);
[Value-Level Variable Access §2](vm-variable-access.md#2-one-path-for-values)).

### 10.1 What `ironplc-vm-variables` needs

`ironplc-vm-variables` cannot reach a member of an aggregate today. The debug
section does not describe their layout, and `Value` has no aggregate. The
[Variable Inspection Model](variable-inspection-model.md) adds the layout:
`VarNameEntry` gains a type reference and a static offset, and the
`COMPOSITE_TYPE` and `ARRAY_TYPE` tables describe fields, elements and
strides. With those tables, `ironplc-vm-variables` finds a member by its path,
and the member reads and writes like a variable of its type. This adds no
aggregate `Value`: a caller reads the leaves.

**REQ-LV-vm-variables-001** `Variables::find_in(instance, path)` and `Variables::find(path)` accept a path of a variable's name followed by any number of `.member` and `[i]` or `[i,j,…]` steps, such as `Timer.Q` or `Zones[2].Lamps[0]`, matching names without regard to case.

**REQ-LV-vm-variables-002** A path with a member its type does not have, an index outside an array's declared bounds, or the wrong number of subscripts returns `AccessError::NotFound`.

**REQ-LV-vm-variables-003** A `Variable` found by a path to an elementary, string or enumeration member reads and writes as a variable of that type does: `value_type`, `read` and `write` behave as REQ-VA-vm-variables-005 and §1.3 and §1.4 of that design say.

**REQ-LV-vm-variables-004** A `Variable` of a structure, function block instance or array has `value_type` `None`, and `members()` yields its fields in declaration order, or its elements in row-major order by declared bounds, each a `Variable` whose `name` is the field's name or `[i]` (`[i,j]` for several dimensions).

**REQ-LV-vm-variables-005** A member can be written exactly when the top-level variable it is part of can be.

**REQ-LV-vm-variables-006** A function block instance's members are the fields the debug section records for its type: for a standard function block, its declared inputs and outputs (`IN`, `PT`, `Q`, `ET` for `TON`).

**REQ-LV-vm-variables-007** For a container without the layout tables, a path with any step returns `AccessError::NotFound`, and `members()` yields nothing.

### 10.2 Names and layout in the manifest

The members are listed by walking each aggregate depth first, through
`members()`. Each entry is one leaf, or one array of leaves:

- A member of a function block instance or structure is named with dots:
  `Line.Timer.Q`, `Line.Pos.X`, `Recipe.Speed` for a global.
- An array whose elements are leaves is one entry, `Line.Lamps`, with `dims`
  holding each dimension's declared bounds. Its elements follow one another in
  the image, the last index fastest, each at a multiple of its size, which is
  OIP's default layout.
- An array whose elements are aggregates is listed as one entry per leaf of
  the element, with `[]` in place of the index (`Line.Zones[].Timer.Q`), the
  array's `dims`, and a `stride` equal to the bytes one element's leaves take
  in the image. Each element's leaves sit at the same place within their
  block.
- An entry uses `dims` for one array only: the array nearest its leaf. Any
  array further out is expanded, one entry for each of its elements
  (`Line.Zones[1].Lamps`, `Line.Zones[2].Lamps`). OIP takes `[]` once in a
  name.

**REQ-LV-oip-001** After the variables REQ-OIP-oip-020 lists, the manifest lists the leaves of each program instance's aggregate variables, instance by instance in task-table order, then the leaves of the aggregate globals, each walked depth first in `members()` order.

**REQ-LV-oip-002** A member's `name` is its top-level name (REQ-OIP-oip-021) followed by `.` and each member's name, and an element's index written in square brackets, as above.

**REQ-LV-oip-003** An array whose elements are leaves is listed as one entry whose `dims` holds `{"lo","hi"}` for each dimension, outermost first, with elements contiguous in the image in row-major order, each at a multiple of its size, and with a `stride` only for a string, where it is the bytes one element takes.

**REQ-LV-oip-004** An array whose elements are aggregates is listed as one entry per leaf of its element type, named with `[]` where the index goes, with the array's `dims` and a `stride` equal to the bytes one element's block takes; the leaf of element `k` (row-major) is at the entry's `at` plus `k` times the stride.

**REQ-LV-oip-005** No entry has more than one `[]`, and an array outside the one an entry's `dims` describes is expanded into one entry per element.

**REQ-LV-oip-006** A member's `type`, `length`, `unit` and `size` are those REQ-OIP-oip-022, REQ-OIP-oip-028 and REQ-OIP-oip-036 give a variable of its type; it has no `dir` and no `address`; it has `hold` `false`, and `constant` `true` when it cannot be written (REQ-LV-vm-variables-005).

**REQ-LV-oip-007** A member of a type REQ-OIP-oip-020 does not list, such as a reference, is not listed.

`dir` stays absent. A part wired by address or by `Instance.Variable` reaches
only the variables listed today. A deeper name is shown and not wired, and an
array element is wired by name only up to OIP's limits.

### 10.3 What doesn't fit

The variables listed today come first and are laid out exactly as today, so
their names and `at` do not change, and a scene wired to them keeps working.
The I/O image stays 1 MiB.

**REQ-LV-oip-008** The variables REQ-OIP-oip-020 lists have the same `name`, `at` and other fields whether or not the program has aggregates.

**REQ-LV-oip-009** An entry of §10.2 that would end past the I/O image is left out, with the entries after it that would also end past the image; leaving one out never makes the build fail.

A program whose elementary variables alone do not fit still fails, as today.

### 10.4 The module

The payload (§3 of the [module design](oip-controller-module.md)) carries each
entry's path and, for an array, its dimensions and stride. The module resolves
one `Variable` for each element when it starts. The payload is the module's own
format and changes with the `ironplcc` that writes it.

**REQ-LV-oip-module-001** The payload's version is 2, and each variable entry holds a path that `Variables::find_in` or `Variables::find` accepts once each `[]` is replaced by an index, and, for an array entry, its dimensions' bounds and its stride.

**REQ-LV-oip-module-002** `oip_init` finds one `Variable` for each element of each array entry, and a payload entry with an element the container does not have faults with code 100.

**REQ-LV-oip-module-003** Before and after each scan, each element of an array entry is moved between the VM and the image as REQ-OIP-oip-module-012 and REQ-OIP-oip-module-013 move a variable, at the entry's offset plus its row-major position times the element's size or the stride.

**REQ-LV-oip-module-004** A module `ironplcc` writes for a program with a `TON` instance, an array of `DINT` and an array of structures holds in its image, after every scan, the members' values the same program holds in the VM, run as REQ-OIP-oip-034 runs it.

Every listed element is copied into the image after every scan, as every
listed variable is today. The cost grows with the number of elements, and the
1 MiB image bounds it.

## 11. Testing

None of this needs OIP's desktop app to test.

### 11.1 A fake live link

The VS Code extension's unit tests run a fake live link: a Node HTTP server
on a free port that implements the requests of §2 to §9 with the status codes,
bodies and events of the live link's documentation. It records what it
receives, and a test changes its state (paused, a fault, a forced name, a
reload). The live link client, the live model, the debug adapter's logic, the
fault parser and the force bookkeeping do not import `vscode`, so they count
towards the extension's coverage threshold. The functional tests start the
fake on a free port and set `IRONPLC_OIP_LIVE_LINK` (REQ-LV-vscode-010).

**REQ-LV-vscode-090** The fake live link refuses a request without the token with `401`, a `Host` other than its own with `403`, and a write, force or release naming another program's `id` with `409`, as the live link documents.

### 11.2 The pinned OIP

The OIP end-to-end test (`just oip-e2e-test`, issue 3023) runs OIP's
`check-module` and `test-project` in Node at the pinned commit. It covers the
manifest and the module, not the live link, which only the desktop app hosts.

**REQ-LV-oip-010** The OIP end-to-end fixture includes a `TON` instance, an array of `DINT` and an array of structures, and `check-module` at the pinned commit reports that the module conforms with them listed.

The live link itself is checked by hand against OIP's desktop app, built
from source at the pinned commit, before the first release with live view. If
OIP's desktop app gains a headless live link, an end-to-end test can drive it
like the fake.

## 12. Later work this design leaves room for

- **Replay in IronPLC's debugger.** A recording would need every scan's
  inputs. The stream samples at most ten times a second, so it cannot be the
  recording. The `ironplc-oip` debug type and its tree do not prevent a later
  launch that replays a recording in IronPLC's VM with full breakpoints.
- **Line breakpoints in the live simulation.** The adapter answers
  `setBreakpoints` already, with every breakpoint unverified (REQ-LV-vscode-004).
  Freezing the simulation at a line needs OIP to pause from inside a scan,
  which version 1 of the interface has no import for. If OIP adds one, the
  adapter verifies breakpoints and reports `stopped` with reason
  `breakpoint`.
- **Holding a force through the scan** (§7.3).
- **More than one instance of a program type** (§5.1).

## 13. Amendments to other documents

The change that lists aggregates in the manifest amends
[OIP Controller Module Output](oip-controller-module.md):

- **Scope** and the "Not in scope" list drop arrays, structures, function
  block instances and names deeper than `Instance.Variable`, and point here.
- **REQ-OIP-oip-020** ends "and no other, before the members §10 of
  [Live View](oip-live-view.md) lists" in place of "and no other".
- **§3** describes payload version 2 (REQ-LV-oip-module-001).

The change that adds the path API amends
[Value-Level Variable Access](vm-variable-access.md): its Scope no longer
lists structures, arrays and function block instances as out of scope for
finding a member, and §2.1's extension point for fields and array elements
points to §10.1.

The VS Code extension's README and the how-to guide
[Run a Program in the Open Industry Project](../../docs/how-to-guides/integrations/open-industry-project/run-a-program.rst)
gain live view when it lands, and the guide's "What the Module Supports" stops
saying arrays, structures and function block instances are not listed.
