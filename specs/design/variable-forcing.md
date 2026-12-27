# Design: Writing and Forcing Variables in the Debugger

status: approved
date: 2026-12-26

## Overview

A person debugging a program changes its variables for two reasons. To try
something once, such as setting a counter near its limit, they **write** a
value: the program carries on from it and may overwrite it. To stand in for
something the program does not control, such as a sensor, they **force** a
value: it is held, scan after scan, until they release it.

This design gives the debugger both. It builds on:

- **[Debugger Support](debugger-support.md)**: the DAP server, its
  single-threaded loop, and its scopes
- **[Value-Level Variable Access](vm-variable-access.md)**: the
  `ironplc-vm-variables` API, the one path for writing a value
- **[Constant Variable Inference](constant-variable-inference.md)**: why some
  variables cannot be changed from outside
- **[Variable Value Rendering](variable-value-rendering.md)**: the text a
  value is shown as
- **[Variable History](variable-history.md)**: the table and sparklines that
  show each variable's last scans
- **[ADR-0092](../adrs/0092-a-force-is-applied-at-the-start-and-end-of-each-scan.md)**:
  what a force guarantees, and the alternatives

### Requirements and conformance

Testable claims carry `REQ-VF-<crate>-NNN` identifiers per
[Development Standards — Design Requirement](../steering/development-standards.md#design-requirement).
`VF` is for **V**ariable **F**orcing. The crate slugs are `vm-cli` (the debug
server), `container` (reading a value from text), `analyzer` and `cli` (the
compiler option). The VS Code extension is not a Rust crate, so its behavior
(§5) carries no identifiers.

### Out of scope

- Forcing from any surface but the debugger. `ironplcvm run`, MCP's `run` and
  the playground have no force. A test that drives inputs writes them before
  each scan through the API.
- Forcing or releasing while the program runs. The server reads requests only
  while the program is stopped
  ([Debugger Support](debugger-support.md#single-threaded-dap-loop-v1)).
- Keeping forces from one debug session to the next.

## 1. What a force guarantees

A forced variable holds the forced value at the start and at the end of every
scan. Within a scan the program can assign another value to it, and reads that
value back until the scan ends. CODESYS and TwinCAT document the same
behavior (§8).

With `hugo` forced to 42:

```iecst
seen   := hugo;       (* 42: the scan starts with the forced value *)
hugo   := hugo + 1;   (* 43 *)
frauke := hugo;       (* 43: the program reads what it assigned *)
                      (* the scan ends: hugo is 42 again *)
```

A variable the program only reads therefore holds the forced value
throughout, which is the case of an input. To hold a value the program
computes, force the inputs it is computed from.

**REQ-VF-vm-cli-001** A force writes the value to the variable when the
request is handled, and again at the end of every scan that completes, until
the variable is released.

**REQ-VF-vm-cli-002** Every scan that starts after a variable is forced reads
the forced value until the program assigns to the variable.

**REQ-VF-vm-cli-003** A value the program assigns to a forced variable during
a scan is what the program reads for the rest of that scan, however it was
assigned: directly, through a reference, or by a function block's output.

**REQ-VF-vm-cli-004** Forcing a variable that is already forced replaces the
forced value.

**REQ-VF-vm-cli-005** Releasing a variable stops the writes and changes no
value: the variable keeps the value it holds until the program assigns to it.

### Where forces are applied

The debug server holds the forces: a list of variables, each with its value.
It writes them with `Variable::write` when `run_round_debug` reports that a
scan completed, as `RoundOutcome::Completed` or
`RoundOutcome::PausedAfterScan`. Nothing changes a variable between the end of
one scan and the start of the next, so that one write gives both halves of the
guarantee.

The VM has no part in it. `run_round`, `run_round_debug` and the `DebugHook`
trait are as they are without forcing, so a production scan pays nothing, and
a debugged scan with nothing forced pays for looking at an empty list.

## 2. Writing once

The DAP `setVariable` request writes a value once. VS Code offers it as
*Set Value* in the Variables view.

**REQ-VF-vm-cli-010** The server advertises `supportsSetVariable: true`, and a
`setVariable` request writes the value to the variable once.

**REQ-VF-vm-cli-011** The response to `setVariable` holds the variable's new
value as the Variables view shows it.

**REQ-VF-vm-cli-012** `setVariable` on a forced variable is refused, with a
message that says the variable is forced and to release it or force another
value. The force would undo the write at the end of the scan.

A write and a force are told apart by what they leave behind: only a force is
marked, listed and counted (§4).

## 3. Which variables can be changed

A variable of a program or a global can be written or forced when the variable
access API can write it, with the exceptions below.

| Variable | Write | Force |
|----------|-------|-------|
| Program variable or global of an elementary type, a string or an enumeration | Yes | Yes |
| `VAR_EXTERNAL` | Through its global | Through its global |
| `VAR_TEMP` of a program | Yes | No: it starts each scan with its initial value, so a force has no effect |
| Declared `CONSTANT` | No | No |
| Inferred to be constant (§3.1) | No | No |
| Maintained by the VM, such as `__SYSTEM_UP_TIME` | No | No |
| Any variable of a container that does not record its read-only variables | No | No |
| Structure, array, function block instance or reference, as a whole | No | No |
| Element of an array, field of a structure or function block instance | No (§7) | No (§7) |
| Variable of a function, function block body or method | No | No (§7) |

**REQ-VF-vm-cli-020** A write or force that the table does not allow is
refused, changes nothing, and answers with a message that names the variable
and gives the reason.

**REQ-VF-vm-cli-021** A force of a `VAR_TEMP` variable is refused, and so is a
write or force of a variable of a function, function block or method, even
when the API can write the slot it uses.

**REQ-VF-vm-cli-022** For a variable that is read-only because it is constant,
the message says that the program never changes the variable, and that
compiling with `--no-constant-inference` makes one not declared `CONSTANT`
writable. The container does not record whether a constant was declared or
inferred, so the message covers both.

**REQ-VF-vm-cli-023** In a `variables` response, a variable that `setVariable`
would refuse, a forced one included, has the `readOnly` attribute in its
`presentationHint`, so a client does not offer to set it.

A row of the Variables view that shows a variable of a function or function
block is not writable even when a program variable has the same name: the row,
not the name alone, decides which variable a request means.

**REQ-VF-vm-cli-024** A request that gives a `variablesReference` and a name
acts on the variable shown in that row, or is refused; it never acts on
another variable of the same name.

### 3.1 Variables the program never writes

A variable that the program only reads is the natural stand-in for an input,
and the one people most want to force. When it is declared with an initial
value, as `start : BOOL := FALSE;` is, the compiler infers that it is constant
and may use the initial value in place of the variable, so it cannot be
changed. `start : BOOL;` can be.

[Constant Variable Inference](constant-variable-inference.md#contract-for-later-stages)
says that a build that lets a person change variables compiles without the
inference. The compiler option `--no-constant-inference` of `ironplcc compile`
is that build.

**REQ-VF-analyzer-001** With constant inference turned off, no variable is
marked `CONSTANT` that is not declared so. A variable declared `CONSTANT`
keeps its recorded value, so what the compiler does with declared constants
does not change.

**REQ-VF-cli-001** `ironplcc compile --no-constant-inference` writes a
container that records no variable as constant except those declared
`CONSTANT`. Without the option, the inference runs.

The VS Code extension passes the option when it compiles a source file to
debug it, and at no other time. A container launched directly was compiled
beforehand, and its inferred constants stay read-only.

The option changes one diagnostic. A `FOR` step that names a variable whose
initial value is zero, and that nothing writes, is P4093 when the variable is
inferred to be constant. Without the inference it is a step held in an
ordinary variable, which the compiler reports as not implemented (P9999).

### 3.2 Values as text

A value arrives as text, from *Set Value*, an input box or the debug console.

**REQ-VF-container-001** Text is read against the variable's type. Any text
the renderer shows for a value the API can represent is accepted, and gives
that value.

**REQ-VF-container-002** Also accepted: a keyword or an enumeration member's
name in any case; `0` and `1` for a `BOOL`; a decimal integer or a `2#`, `8#`
or `16#` literal for an integer or a bit string; an integer for a `REAL` or
`LREAL`; any duration literal for a `TIME` or `LTIME`; and white space around
the value.

**REQ-VF-container-003** Any other text is refused with a message that names
the variable's type. The value is a literal: an expression or the name of
another variable is not accepted.

The reader sits beside the renderer in `ironplc-container`'s `debug_format`,
so that the text shown and the text accepted are decided in one place. The
range and length checks are those of `Variable::write`.

## 4. The debug server

### 4.1 Requests

| Request | Arguments | Effect |
|---------|-----------|--------|
| `setVariable` | `variablesReference`, `name`, `value` | Writes once |
| `ironplc/forceVariable` | `name`, `value`, optional `variablesReference` | Forces |
| `ironplc/unforceVariable` | `name`, optional `variablesReference` | Releases one variable |
| `ironplc/unforceAll` | none | Releases every variable |
| `evaluate` with `context: "repl"` | `expression` | Runs a console command (§4.2) |

**REQ-VF-vm-cli-030** Without a `variablesReference`, a name is matched
without regard to case: first against the variables of the program instance
being debugged, then against the globals.

**REQ-VF-vm-cli-031** These requests are accepted while the program is paused,
and refused in every other phase. After a runtime fault the program cannot
resume, so there is nothing to force.

**REQ-VF-vm-cli-032** Releasing a variable that is not forced is refused with
a message that says so. `ironplc/unforceAll` with nothing forced succeeds.

To force a variable from the first scan, launch with `stopOnEntry`: the
program then pauses before its first instruction.

### 4.2 Console commands

Every DAP client has a console, so these work where there is no menu:

```text
force hugo := 42
release hugo
release all
```

**REQ-VF-vm-cli-033** `force <name> := <value>`, `release <name>` and
`release all` do what `ironplc/forceVariable`, `ironplc/unforceVariable` and
`ironplc/unforceAll` do. The words `force`, `release` and `all` are matched
without regard to case.

**REQ-VF-vm-cli-034** Any other text in the console is refused with a message
that lists the commands. An `evaluate` request in any other context is not
affected by this design.

`release all` releases every variable even if the program has a variable named
`all`. That variable is released from the Variables view.

### 4.3 Showing what is forced

A forgotten force is the classic hazard: the program seems to work, or to
fail, because of a value nobody remembers setting. Forces are therefore shown
in the variable's own row, in a list of all forces, in Variable History and its
sparklines (§4.4), and in the console.

**REQ-VF-vm-cli-040** Wherever a forced variable is listed, its value is
followed by ` (forced)`. When it holds a value other than the forced one, the
row shows the value it holds followed by ` (forced to <value>)`, as in
`43 (forced to 42)`.

**REQ-VF-vm-cli-041** While at least one variable is forced, `scopes` returns
a scope named `Forced`, after the scopes of the program's variables and before
`Runtime`. It lists every forced variable with its type and its forced value,
in the order they were forced. While none is, there is no such scope.

**REQ-VF-vm-cli-042** Each force and release, by whatever request, writes one
line to the debug console. The line for a release gives the value the variable
keeps.

**REQ-VF-vm-cli-043** After a write, a force or a release, the server sends an
`invalidated` event for the `variables` area when the client declared
`supportsInvalidatedEvent`, so that the client shows the new values.

**REQ-VF-vm-cli-044** Each change to what is forced sends the custom event
`ironplc/forcesChanged`, whose body lists the name and value of every forced
variable.

The `Forced` scope and the marks do not depend on how the program's own
variables are divided into scopes.

### 4.4 Variable History

[Variable History](variable-history.md) shows each variable's value and a
sparkline of its last scans. A forced value looks there like any other: a flat
line that the program seems to have drawn. The display therefore shows both
what is forced now and which of the scans in the sparkline were forced, so that
a force already released still explains the shape it left.

The debug server's answer to `ironplc/variableHistory` says both, for each
variable asked for:

```json
{ "evaluateName": "hugo", "value": "43", "points": [], "current": 43,
  "forcedTo": "42",
  "forcedScans": [ { "first": 218, "last": 240 }, { "first": 391, "last": 417 } ] }
```

A scan is **forced** for a variable when the force was applied at its end. The
history records a scan after that, so the point of a forced scan is always the
forced value.

**REQ-VF-vm-cli-050** `forcedTo` is the text of the forced value. It is present
exactly while the variable is forced.

**REQ-VF-vm-cli-051** `forcedScans` holds every run of consecutive recorded
scans that were forced for the variable, oldest first, whatever the request's
`after`. It is absent when there is none. A run stays after the variable is
released, for as long as the history holds its scans.

**REQ-VF-vm-cli-052** `value`, `current` and `points` are what they are without
forcing. The mark is a field of its own, and no text in the answer includes it.

The language server's answers have neither field, because Run Program has no
forces.

§5.1 says how the display draws them.

### 4.5 The end of the session

The forces belong to the session. When it ends the program ends with it, so no
forced value outlives the debugger, and the next launch starts with nothing
forced. CODESYS and TwinCAT ask what to do with forces at logout because their
controller keeps running; here there is nothing to ask.

**REQ-VF-vm-cli-045** When a session ends with variables forced, because the
program terminated or the client sent `disconnect`, the server writes a line
to the console that names them, before the event or response that ends it. What
the person observed was observed under those forces.

### 4.6 Stops

- **Breakpoint or step within a scan.** The Variables view shows what the
  variable holds at that point, which can be the program's value (§1). A force
  made here takes effect at once, and the rest of the scan can overwrite it.
- **Step Scan Cycle**, and any step past the end of the scan. The scan
  completes and the forces are applied before the stop at the first
  instruction of the next scan, so every forced variable shows its forced
  value.
- **Runtime fault.** The scan does not complete, so the forces are not applied
  again. The Variables view shows what the variables held when the fault
  happened, and forced ones are still marked.

**REQ-VF-vm-cli-046** A scan that ends in a fault does not apply the forces.

## 5. VS Code

| Where | What |
|-------|------|
| Variables view, right-click a variable | *Force Value...* asks for the value, starting from the current one; *Release Force* appears on a forced variable |
| Command Palette | *IronPLC: Release All Forces* |
| Status bar | The number of forced variables, such as `2 forced`, with a warning background |
| Debug Console | The commands of §4.2 |

The server marks each row it can act on with the menu context VS Code passes
to `debug/variables/context` menus (`__vscodeVariableMenuContext`), so the
extension does not decide for itself which variables can be forced. Other
clients ignore that field.

The commands are available only while the program is stopped, because the
server would not answer a request until the next stop.

The status bar entry follows `ironplc/forcesChanged`. It stays while the
program runs, when the Variables view is empty, and goes away when nothing is
forced or the session ends. Selecting it lists the forced variables with their
values; while the program is stopped, choosing one releases it, and the list
also offers to release all.

### 5.1 Variable History

| Part | What a force shows |
|------|--------------------|
| Header | The number of forced variables, which a filter or scrolling cannot hide |
| Value | The mark of §4.3: `42 (forced)`, or `43 (forced to 42)` |
| Sparkline | A shaded band behind the line, over the scans that were forced |
| Hover, and the list of points | `forced` beside the value of a forced scan |
| Text alternative | Whether the variable is forced, and how many of the scans shown were |

The band is drawn by a uPlot drawing hook below the line, with a VS Code theme
variable for its color. It spans whole scans, so a force that lasted one scan
is still visible. The mark and the text carry the same meaning as the band, so
nothing rests on its color.

The display asks for the history again when `ironplc/forcesChanged` arrives at
a stop, because a force changes values without a new scan. While the program
runs it keeps showing the marks of the last stop, which stay true: forces
change only at a stop.

## 6. Located variables

[Runtime Execution Model](runtime-execution-model.md) defines the process
image that `%I`, `%Q` and `%M` variables belong to. The guarantee of §1
carries over, with the start and end of the scan at the points CODESYS and
TwinCAT document:

- the start is after `INPUT_FREEZE`, so that a forced input replaces the value
  read from outside;
- the end is before `OUTPUT_FLUSH`, so that a forced output is what leaves the
  controller.

Both points are inside `run_round_debug`, so forcing a located variable needs
the VM to let its driver act there, in the debug path only. The write itself
stays `Variable::write`, which hides whether the value lives in a slot or in
the process image
([Extension points](vm-variable-access.md#21-extension-points)).

## 7. Elements, fields and function block instances

The API reaches whole variables of programs and globals. When it reaches an
array element, a structure field or a field of a function block instance, that
part can be written and forced by the rules above without a change to them: its
storage lasts from one scan to the next, which is all a force needs. The name
in a request is then the path the Variables view shows, such as `motor.speed`.

Forcing a function block instance's input holds it at the start and end of the
scan. A call that passes the input still assigns it, so the block sees the
caller's value; force the caller's variable instead.

The variables of a function, and the slots a function block's body works in
while it runs, do not last from one scan to the next, or are shared by every
instance of the block. They cannot be forced.

## 8. What other tools do

Read on 2026-12-26:

| | CODESYS | TwinCAT 3 |
|---|---------|-----------|
| When a force is applied | At the beginning and end of a task cycle: after inputs are read and before outputs are written ([forcing][cds-force]) | The same ([command][tc-force], [forcing][tc-forcing]) |
| Program assigns within the cycle | The variable holds the assigned value until the cycle ends ([forcing][cds-force]); a worked example assigns the changed value to another variable ([command][cds-cmd]) | The same ([forcing][tc-forcing]) |
| One-time write | A separate command, applied once at the beginning of the next cycle ([write][cds-write]) | The same ([write][tc-write]) |
| All forces | A *Watch All Forces* view ([forcing][cds-force]) | The same ([forcing][tc-forcing]) |
| Logout with forces | Asks whether to release them ([forcing][cds-force]) | The same; kept forces stay on the controller ([forcing][tc-forcing]) |
| Temporary variables | Not stated on the pages read | Cannot be forced ([forcing][tc-forcing]) |

The CODESYS command page says a forced variable is set only at the end of each
cycle, while its forcing page says the beginning and the end. The two agree on
what the program reads, except for a value that arrives from outside at the
start of a cycle.

Both tools can also restore, on release, the value a variable had before it
was forced. This design does not: that value is from an earlier scan and may
not fit the state the program is in now. The person can write the value they
want after releasing.

[cds-force]: https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_forcing_values.html
[cds-cmd]: https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_cmd_force_values.html
[cds-write]: https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_cmd_write_values.html
[tc-force]: https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2531616395.html
[tc-forcing]: https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2527602315.html
[tc-write]: https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2531621771.html

## 9. Design decisions

The project maintainer decided the following on 2026-12-26:

- **A force is applied at the start and end of each scan**, not enforced on
  every store ([ADR-0092](../adrs/0092-a-force-is-applied-at-the-start-and-end-of-each-scan.md)).
- **A one-time write is offered as well as a force.** They are separate
  actions, as in CODESYS and TwinCAT, and *Set Value* means what it means in
  other debuggers. Making *Set Value* create a force would make forces easy to
  create by accident.
- **The interface is a menu and console commands.** The menu is where a VS
  Code user looks; the console works in every DAP client.
- **A compile for debugging skips constant inference** (§3.1). Refusing would
  leave the most useful variables to force out of reach, and dropping the
  inference from every build would lose its folding.

- **Forces are shown in Variable History and its sparklines** as well as in the
  Variables view and the console (§4.3, §4.4).

The rest follows from those:

- **The forces live in the debug server, not the VM.** The API leaves the
  timing of writes to each surface, and the server already sees every scan
  boundary. A table in the VM would put state in a `no_std` crate that only
  the debugger uses.
- **`Forced` is a scope.** It works in any DAP client and refreshes at every
  stop, the reasons `Runtime` is one
  ([Debugger Support — Scopes](debugger-support.md#scopes)).
- **The mark follows the value rather than the name**, so a client that finds
  or sorts variables by name is not affected.

## 10. Amendments to other documents

| Document | Section | Change |
|----------|---------|--------|
| [Debugger Support](debugger-support.md) | Variable forcing, scopes, requests, capabilities, evaluate | Refer here |
| [Constant Variable Inference](constant-variable-inference.md) | Contract for later stages | Names the option that turns the inference off |
| [Runtime Execution Model](runtime-execution-model.md) | Read-Only; Out of Scope | The debugger's writes are specified here; the diagnostic interface stays read-only |
| [Variable Inspection Model](variable-inspection-model.md) | Scope | Refers here for writing and forcing |
| [Variable History](variable-history.md) | Getting the history to the extension; The display | The debug server's answer says what is forced (§4.4), and the display shows it (§5.1) |
| [Value-Level Variable Access](vm-variable-access.md) | Scope | Refers here for `setVariable` and forcing |
