# Design: Variable History in VS Code

status: approved
date: 2026-12-26

## Overview

A PLC program runs over and over, so the question a person asks of a variable
is rarely only "what is it now?" but "what has it been doing?". The playground
answers with a sparkline beside each value. This design gives the VS Code
extension the same kind of display, named **Variable History**: a table of the
program's variables with, for each, its value and a sparkline of its last
scans.

One display serves both ways the extension runs a program:

- **Run Program**, where it updates while the program runs;
- **the debugger**, where each stop shows the scans that led up to it.

The display learns about a program only through two requests (§3), so whatever
answers them can fill it. A live view of a program running in the Open
Industry Project (OIP) simulator is meant to be the third
([issue 2982](https://github.com/ironplc/ironplc/issues/2982)).

It builds on:

- **[Value-Level Variable Access](vm-variable-access.md)**: the
  `ironplc-vm-variables` API, the one path for reading a value
- **[Variable Value Rendering](variable-value-rendering.md)**: the text a value
  is shown as
- **[Debugger Support](debugger-support.md)**: the DAP server and its
  single-threaded loop

### Decisions

The project maintainer made these on 2026-12-26.

| Question | Answer | Why |
|----------|--------|-----|
| Which surface? | Run Program and the debugger, with one display | A person learns one display, and the scans before a breakpoint are what a debugger cannot otherwise show |
| Does a live view of OIP use it too? | Yes, through the same two requests | A person learns one display, wherever the program runs |
| Where in VS Code? | The bottom panel | It is wide enough for sparklines, it leaves the code visible, and it is where Run Program's output appears today |
| What is the horizontal axis? | Program time, with one point per recorded scan | A debugged program can sit stopped for minutes between two scans, and then runs far faster than real time (§1) |
| What happens to the *IronPLC Run* output channel? | Variable History replaces it | Two places would show the same values |
| What draws the sparklines? | uPlot, as in the playground | The display is expected to grow with hover and other capabilities (§5.2) |
| What does a new extension do with an older `ironplcc`? | It runs the program and shows values without sparklines (§3.4) | VS Code updates the extension by itself; people update `ironplcc` by hand |

### Requirements and conformance

Testable claims carry `REQ-VH-<crate>-NNN` identifiers per
[Development Standards — Design Requirement](../steering/development-standards.md#design-requirement).
`VH` is for **V**ariable **H**istory. The crate slugs are `vm-variables`
(recording), `vm-cli` (the debug server) and `cli` (the language server). The
VS Code extension is not a Rust crate, so its behavior (§4 and §5) carries no
identifiers; its rules are written to be tested by the extension's own unit
and functional tests.

### Out of scope

- The playground. It keeps its own display (§6).
- History of array elements, structure fields, the fields of function block
  instances, and the variables of functions and function block bodies. The
  variable access API does not reach them
  ([Extension points](vm-variable-access.md#21-extension-points)). When it
  does, they are variables like any other here.
- Updating while the debugger runs freely (§1).
- How a live view of OIP gathers values and answers the requests. Its own
  design specifies that; §3 says what the answers have to hold.
- A debug setting for the number of scans to keep. It is wanted, and it changes
  only what the server passes to `History::new` (§2): the display already takes
  the length from the server (§3.1).
- Saving or exporting a history, and going back to an earlier scan's state.
- Zoom, visible axes, triggers and several variables on one chart. The display
  is expected to grow, and uPlot has what most of these need (§5.2).

## 1. What a history is

The history of a variable is its value at the end of each recent **recorded
scan**. The language server and the debug server record every scan.

- **One point per scan, not per interval of real time.** The output channel
  this replaces shows a value every 500 ms. At one scan every 100 ms that
  misses four scans in five, and a pulse that lasts one scan is often exactly
  what the person is looking for.
- **The axis is program time**, the clock the program's timers read. A point
  lies at the program time its scan ran at. Run Program and the debugger
  advance that clock by a fixed step per scan, so their points are evenly
  spaced.
- **A history says which scans it recorded.** Not every source can record every
  scan: OIP sends its clients at most ten updates a second, which for a 10 ms
  task is about one scan in ten. Between two recorded scans that are not
  consecutive, a variable may have changed and changed back. The history does
  not claim otherwise, and the display says that it shows samples (§4.2).

Real time would not work in the debugger. A pause to read the code would fill
the chart. And between stops the debugger does not wait for the clock: with a
six-variable program it completes about two million scans a second, so half a
second of real time can hold a day of program time. For the same reason the
display does not move while the debugger runs freely. The last 200 scans would
be replaced thousands of times between two redraws. What is worth seeing is
the 200 scans before the stop.

In Run Program a scan starts every 100 ms and program time advances by 100 ms,
so the display moves as the playground's does.

When the debugger stops inside a scan, the variables hold values of a scan that
has not finished. That is the **current value**. It is shown as the value, and
at the end of the sparkline as a mark of its own, but it is not part of the
history until the scan completes.

## 2. Recording

`ironplc-vm-variables` gains a `History`. The language server and the debug
server each own one per program and record into it; neither has recording code
of its own.

```rust
pub struct History { /* private */ }

impl History {
    /// The number of scans to keep when nothing calls for another.
    pub const DEFAULT_SCANS: NonZeroUsize; // 200

    /// A history of the variables `Variables::iter` lists, which keeps the
    /// last `scans` scans.
    pub fn new(container: &Container, scans: NonZeroUsize) -> Result<History, AccessError>;

    /// The most scans it keeps: `scans`, or fewer if they would not fit (§2.2).
    pub fn capacity(&self) -> NonZeroUsize;

    /// Records the values `vm` holds as those at the end of `scan`, which ran
    /// at `program_time`. Neither goes back within a history: when a program
    /// starts over, so does its history.
    pub fn record(&mut self, vm: &impl VariableView, scan: ScanNumber, program_time: Duration);

    /// The recorded scans after `after`, or all of them for `None`, oldest
    /// first, each with the program time it ran at.
    pub fn scans(&self, after: Option<ScanNumber>) -> impl Iterator<Item = RecordedScan>;

    /// What changed after scan `after`, or in every recorded scan for `None`.
    pub fn changes(&self, variable: &Variable, after: Option<ScanNumber>) -> impl Iterator<Item = Point>;

    /// The text and the number (§2.1) of the value `vm` holds for `variable`
    /// now, whether or not a scan has recorded it.
    pub fn current(&self, variable: &Variable, vm: &impl VariableView) -> CurrentValue;
}
```

It belongs in this crate because recording copies storage, and only this crate
may know how a value is stored
([One path for values](vm-variable-access.md#2-one-path-for-values)). `record`
copies the slots as they are, gives each string its number (§2.1), and decodes
nothing. `changes` and `current` decode, for the variables someone is looking
at. A scan therefore pays for a copy, and never for text or numbers nobody
sees.

**REQ-VH-vm-variables-001** A `History` covers the variables `Variables::iter`
lists, and no others.

**REQ-VH-vm-variables-002** `changes` yields a point for the oldest recorded
scan and then one for each recorded scan at whose end the variable held a
different value from the recorded scan before. A variable that never changes
has one point.

**REQ-VH-vm-variables-003** A point holds the scan, the value's number (§2.1)
and the value's text, which is the text `VariableRenderer` gives for the same
value.

**REQ-VH-vm-variables-004** With `after`, `changes` yields only the points of
later scans. If the oldest recorded scan is later than `after`, it yields every
point it has, starting with one for the oldest recorded scan.

**REQ-VH-vm-variables-005** Recording never fails and changes nothing in the
VM.

**REQ-VH-vm-variables-006** `scans` yields each recorded scan after `after`
once, oldest first, with the program time `record` was given for it.

**REQ-VH-vm-variables-007** `current` gives the text `VariableRenderer` gives
for the value `vm` holds, and its number. A string whose content no recorded
scan holds has the number the content would take if the scan completed now.
Asking changes nothing in the history.

### 2.1 Numbers

A sparkline needs a number. It comes from the typed `Value`, never from
parsing the text.

| Requirement | Declared type | Number |
|-------------|---------------|--------|
| **REQ-VH-vm-variables-010** | `BOOL` | 0 or 1 |
| **REQ-VH-vm-variables-011** | Integers, subranges and bit strings | The value |
| **REQ-VH-vm-variables-012** | `REAL`, `LREAL` | The value; none for a NaN or an infinity |
| **REQ-VH-vm-variables-013** | `TIME`, `LTIME` | Milliseconds, with a fraction |
| **REQ-VH-vm-variables-014** | Enumerations | The number the member stands for; none for a number that is no member's |
| **REQ-VH-vm-variables-015** | `DATE`, `LDATE`, `DATE_AND_TIME`, `LDATE_AND_TIME` | Whole seconds since 1970-01-01; none after 9999-12-31, the last day a `Value` holds |
| **REQ-VH-vm-variables-009** | `TIME_OF_DAY`, `LTIME_OF_DAY` | Whole milliseconds since midnight |
| **REQ-VH-vm-variables-016** | `STRING`, `WSTRING` | A number that stands for the content (below) |
| **REQ-VH-vm-variables-017** | Any type the API does not read | None, and no history |

A number is a `ChartNumber`, an `f64` that is always finite. A 64-bit integer
beyond 2^53 is drawn at the nearest one. Its text is exact.

A date or time is drawn as that integer. It is shown to a person as text, like
every other value: the Value column and hover give `D#2026-12-26`, not the count
of seconds.

A string has no number of its own, so the `History` gives each distinct content
one. The sparkline then steps whenever the content changes, and returns to the
same height when an earlier content returns. Only that carries meaning: which
of two contents is higher says nothing but which was seen first.

**REQ-VH-vm-variables-018** Each string variable numbers its contents from 0 in
the order they are first seen. Two recorded scans have the same number exactly
when the variable's content was the same.

**REQ-VH-vm-variables-019** A content keeps its number for as long as a recorded
scan holds it, and is forgotten after that. If it comes back later, it is new
and takes the next number.

A string therefore has at most as many contents as there are recorded scans.

### 2.2 Limits

**REQ-VH-vm-variables-020** A `History` keeps the last `scans` scans its creator
asked for. An older scan is dropped when a newer one is recorded.

**REQ-VH-vm-variables-021** The recorded slots and string numbers take at most
16 MiB. If the scans asked for do not fit, the `History` keeps as many as do,
and `capacity` says how many.

**REQ-VH-vm-variables-022** The recorded string contents take at most another
16 MiB. When a new content would pass that, the oldest scans are dropped until
it fits. The newest scan is always kept.

The creator chooses the number of scans because it depends on what the history
is for. Both servers use `DEFAULT_SCANS`, 200: it is 20 seconds at 100 ms per
scan, and a sparkline in the panel is wide enough to give each scan at least a
pixel. Nothing else in this design depends on the number.

A slot or a string's number is 8 bytes, so 1,000 variables take 1.6 MB for 200
scans, and 200 scans fit for up to 10,485 variables. The variable table holds
at most 65,535 slots, for which 32 scans fit. This space is allocated as the
first scans are recorded, and reused after that. A content is stored once however many scans hold
it, at its actual length and not the string's capacity.

### 2.3 Cost

Measured by copying every slot into a 200-scan buffer after each scan in the
debug server's loop, in a release build: a six-variable program went from about
2.3 to 2.1 million scans a second, and one with 1,000 variables, each assigned
in every scan, from about 27,000 to 25,000. That is 7 to 11% of a debug
session's free run. Strings are not in that figure. Each is compared with its
last recorded content in every scan, and stored when it has changed, so the
cost grows with the length of the program's strings. `ironplcvm` and the VM itself record nothing
and are unchanged.

The debugger therefore always records. A setting to turn it off would save
little, and a history switched on after the interesting stop is empty.

## 3. Getting the history to the extension

A **source** answers two requests about the program it runs. The language
server answers them as LSP requests and the debug server as custom DAP
requests, with the same bodies. The extension has one client for every source,
and nothing in the display depends on which one answers. A debug adapter for a
program that runs elsewhere answers the same two requests, and needs no change
to the display.

### 3.1 `ironplc/variableList`

No arguments. The answer lists the variables, which stay the same for as long
as `historyId` does:

```json
{ "historyId": 1, "capacity": 200,
  "variables": [
    { "evaluateName": "Buzzer", "name": "Buzzer", "typeName": "BOOL", "chart": "stepped" },
    { "evaluateName": "Level", "name": "Level", "typeName": "REAL", "chart": "line" },
    { "evaluateName": "Label", "name": "Label", "typeName": "STRING", "chart": "stepped" },
    { "evaluateName": "Started", "name": "Started", "typeName": "DATE_AND_TIME", "chart": "line" },
    { "evaluateName": "Pulse", "name": "Pulse", "typeName": "TON" } ] }
```

- `historyId` is a number the source gives each history it starts, and no two
  of its histories have the same one. It starts another when the scans it
  recorded are no longer the past of the program it runs: another program is
  loaded, the program starts over, or a simulator is taken back to an earlier
  moment. A client that finds a new `historyId` in an answer discards what it
  holds, and asks for the list and for every recorded scan.
- `capacity` is the most scans the history keeps.
- `evaluateName` identifies the variable in every message. It is DAP's word for
  the path that leads to a variable. No two in a list match without regard to
  case. Both servers give the variable's name, which is unique because
  `Variables::iter` lists no two whose names match. A source that knows the
  program instance puts it in front, as in `Line.Eye`.
- `name` is what the display shows.
- `chart` is `stepped` for a `BOOL`, an enumeration and a string, whose values
  have nothing between them, `line` for the other types with a number, and
  absent for a type without one.

### 3.2 `ironplc/variableHistory`

```json
{ "evaluateNames": ["Buzzer", "Label"], "after": 412 }
```

```json
{ "historyId": 1, "firstScan": 218,
  "scans": [ [413, 41200], [414, 41300], [415, 41400], [416, 41500], [417, 41600] ],
  "variables": [
    { "evaluateName": "Buzzer", "value": "FALSE",
      "points": [ { "scan": 416, "number": 1, "text": "TRUE" },
                  { "scan": 417, "number": 0, "text": "FALSE" } ],
      "current": 0 },
    { "evaluateName": "Label", "value": "'ok'", "points": [], "current": 3 } ] }
```

- `after` is the last scan the client already has. Without it the answer covers
  every recorded scan.
- `scans` lists the recorded scans the answer covers, oldest first, each with
  its number and the program time it ran at in milliseconds, with a fraction if
  it has one. The numbers are the program's own, so two neighbours that are not
  consecutive mean that the scans between them were not recorded.
- `points` holds the changes (§2). A recorded scan without a point has the
  value of the recorded scan before it.
- `firstScan` is the oldest recorded scan. The client drops what is older. When
  it is later than the client's `after`, that is everything the client has, and
  the answer covers every recorded scan.
- `value` is the text of the variable's current value and `current` its number.

The client names the variables it wants, so that a stop in a program with
thousands of variables sends only the rows on screen. A name the source does
not list is left out of the answer. Asking with `after` means that a step
within a scan sends no scans and no points.

The debug server adds which variables are forced, and in which of the recorded
scans they were. [Writing and Forcing Variables](variable-forcing.md)
specifies the fields (§4.4) and how the display shows them (§5.1).

### 3.3 The servers

| Requirement | Server | Claim |
|-------------|--------|-------|
| **REQ-VH-cli-001** | Language | Records the initial values as scan 0 on `ironplc/run`, and every scan of `ironplc/step`, whatever the number of scans it asks for |
| **REQ-VH-cli-002** | Language | Answers both requests while a program is loaded, one that has faulted included, and with an error when none is |
| **REQ-VH-cli-003** | Language | A new `ironplc/run` starts an empty history, with a `historyId` no earlier one had |
| **REQ-VH-cli-004** | Language | The answer to a successful `ironplc/run` holds `"history": true` |
| **REQ-VH-cli-005** | Language | The rest of the answers to `ironplc/run` and `ironplc/step` is what it is without this design, so an older extension sees no difference |
| **REQ-VH-cli-006** | Language | Leaves a name it does not list out of the answer to `ironplc/variableHistory`, and answers for the others |
| **REQ-VH-vm-cli-001** | Debug | Records the initial values as scan 0 before the first scan, and every scan that completes, whether or not the session stops there |
| **REQ-VH-vm-cli-002** | Debug | Does not record a scan that a stop or a runtime fault interrupted. A paused scan is recorded once, when it completes |
| **REQ-VH-vm-cli-003** | Debug | Answers both requests at every stop at which it answers `variables`, and refuses them in every other phase |
| **REQ-VH-vm-cli-004** | Debug | `value` and `current` are what the variable holds at the stop, which within a scan can differ from its last point |
| **REQ-VH-vm-cli-005** | Debug | Gives the same `historyId` in every answer of a session |
| **REQ-VH-vm-cli-006** | Debug | Leaves a name it does not list out of the answer to `ironplc/variableHistory`, and answers for the others |

A scan is complete when `run_round_debug` reports `RoundOutcome::Completed` or
`RoundOutcome::PausedAfterScan`. Anything the debug server itself writes at the
end of a scan, such as a value it holds a variable at, is written before the
scan is recorded, so the history shows what the next scan starts from.

The debug server stays single-threaded and sends nothing while the program
runs. It records during the run and answers at the next stop. Sending events
during the run would be possible, because only reading requests has to wait,
but §1 is why there is nothing useful to send.

### 3.4 An older compiler

`"history": true` in the answer to `ironplc/run` tells the extension that the
language server records. It has to be asked for this way because a server
without these requests does not answer them at all.

Without it, the extension fills the table from the variables that each
`ironplc/step` answer carries, with values and no sparklines, and shows one
line: *Update IronPLC to see variable history.* An older debug server refuses
the requests, and the display then holds only that line. Debugging itself is
unaffected.

### 3.5 Asking while the program runs

The language server can be asked at any time. A debug adapter that answers both
requests while the program runs says so in its response to `initialize`, beside
the capabilities DAP defines:

```json
{ "supportsVariableHistoryWhileRunning": true }
```

The client asks such an adapter while the program runs, as it asks the language
server, and any other adapter only at a stop. This cannot be part of an answer
to the two requests: the debug server does not read requests while the program
runs, so the client has to know before it asks. The debug server does not have
the capability.

## 4. The display

### 4.1 Place

Variable History is a webview view in a view container of its own, *IronPLC*,
in the bottom panel. A person can drag it to a side bar, and VS Code remembers
where.

- The view appears once a program has been run or debugged in the window. A
  person who only edits never sees an empty tab.
- *Run Program* brings it to the front, as it does the output channel today.
  Keyboard focus stays in the editor.
- Starting the debugger does not bring it to the front, because VS Code already
  chooses what to show there. *IronPLC: Show Variable History*
  (`ironplc.showVariableHistory`) does.

It complements the Variables view and does not replace it. That view is VS
Code's own: it cannot hold a picture, and it is empty while the program runs.
It remains the place to expand a value into its parts.

It does replace the *IronPLC Run* output channel, which is removed. A failure
to start, or a runtime fault, appears at the top of the display as well as in
the notification it raises today. The table lists named program variables and
globals. The channel also listed the compiler's unnamed scratch slots, as
`var[N]`, and the slots of functions and function block bodies; those are no
longer shown for Run Program. The quickstart pages that show the channel, and
their screenshots, show the view instead.

### 4.2 One program at a time

The display follows the program started most recently, whatever its source. Its
header names the program and says whether it is running, paused, stopped at a
fault or ended, and what the sparklines cover, such as *200 scans (20 s)*.
When the recorded scans are not consecutive it says *200 samples (20 s)*
instead, with a note that changes between samples are not shown.

| State | What is shown |
|-------|---------------|
| Running, and the source answers while it runs (§3.5) | New points every 500 ms |
| Running, and it does not | The last stop's contents, dimmed, and *Running* |
| Paused, or stopped in the debugger | Everything up to that moment, and the current values |
| Fault | Everything up to the last complete scan, the values at the fault, and the message |
| Ended | What was last shown, until the next program starts |

When Run Program is stopped, the extension asks for every variable's history
before it ends the program, so rows that were off screen can still be scrolled
to. A debug session can end without a stop, at its `scanLimit` for example.
The display then keeps the last stop's contents, and a row that was not on
screen then has no sparkline.

### 4.3 Rows

| Column | Contents |
|--------|----------|
| Variable | Name and type, in the order of `ironplc/variableList` |
| Value | The text of the current value |
| History | The sparkline |

Every listed variable is shown, a type without a sparkline included:

| Type | History column |
|------|----------------|
| With a number (§2.1) | Sparkline |
| Structures, arrays, function block instances, references | Empty |

For a large program:

- A filter box narrows the rows to names that contain the text, without regard
  to case.
- A pin on a row keeps it at the top, above the filter. Pins are kept by
  `evaluateName` for the workspace, so they survive an edit and a new run.
- Only rows on screen are asked for and drawn.

Rows and sparklines are updated in place. They are rebuilt only when the list
of variables changes. Rebuilding on every update is what
[issue 993](https://github.com/ironplc/ironplc/issues/993) fixed in the
playground.

### 4.4 Sparklines

- All sparklines have the same horizontal axis, which is program time: oldest
  recorded scan at the left, newest at the right. Until the history is full,
  the line grows from the left, on an axis as long as a full history would be
  at the average spacing of the scans so far.
- Each has its own vertical range, from its smallest to its largest number in
  view. A `BOOL` always spans 0 to 1. A value that does not change is a line
  at mid-height.
- A scan without a number is a gap.
- **No recorded scan is lost to width.** Where several scans share a pixel
  column, the column spans the smallest to the largest of them, so that a
  one-scan pulse shows at any width.
- A current value that belongs to an unfinished scan (§1) is a dot after the
  end of the line.

Pointing at a sparkline moves uPlot's cursor along it and shows the scan, its
program time and the value's text there, taken from the points. The extension
formats no value itself.

## 5. The extension

### 5.1 Structure

| Part | Holds | Imports `vscode` |
|------|-------|------------------|
| Client | The two requests, over the language client or a debug session | No |
| Model | The rows, points, state and pins; merging an answer into what is held | No |
| View provider | The webview, its visibility, and messages to and from it | Yes |
| Webview script | The table and the sparklines | No, it runs in the webview |

The model is in the extension and not in the webview, because VS Code discards
a hidden webview. When the view is shown again the extension sends it the
whole model. `retainContextWhenHidden` is not used: it keeps the page in memory
for as long as it is hidden.

`RunSession` keeps its timers: a step every 100 ms and an update every 500 ms.
The update asks for the history of the rows on screen. A debug session is
followed through a `DebugAdapterTracker`, which sees `stopped`, `continued`,
`terminated` and the capability of §3.5. An adapter with that capability is
asked every 500 ms while the program runs.

### 5.2 Drawing

The sparklines are drawn with [uPlot](https://github.com/leeoniya/uPlot), the
library the playground uses. The maintainer chose it over SVG paths drawn by
the extension's own code, because the display is expected to grow: uPlot
already has the cursor that hover needs, and axes, zoom and cursors shared
between charts for what may follow.

It is a runtime dependency of the extension, bundled into the webview script,
and adds about 51 KB minified and a 2 KB stylesheet. The extension and the
playground use the same version of it.

- One chart is made per row on screen, and `setData` updates it. It is
  destroyed when its row leaves the table.
- The model's points hold only changes. The webview script expands them to one
  number per recorded scan, at the program time the scan ran at, before it
  hands them to uPlot, with `null` where a scan has no number, which uPlot
  draws as a gap.
- A `stepped` variable uses uPlot's stepped path, aligned as in the
  playground, and a `line` variable its linear path.
- uPlot draws on a canvas, which keeps its colours when the theme changes. The
  chart's colours are functions that read the theme variables, and the script
  redraws every chart when VS Code changes the theme class of the page.

The playground and the extension share the library and not the code that sets
up a chart. The playground plots samples of parsed text against real time;
this display plots one number per recorded scan from the API. If the playground
moves to `History`, which the WebAssembly crate can use as the servers do, the
set-up becomes the same and is what to share.

### 5.3 The webview's content security policy

The names, types and values in the table come from the program, so they are
data and never markup.

- The policy is `default-src 'none'`, with styles from the extension's own
  files and scripts by nonce. It has no `unsafe-inline` or `unsafe-eval`, and
  no remote source.
- `localResourceRoots` is only the folder of the webview's built files.
- The script writes program text with `textContent` and attributes, never
  `innerHTML`.
- The script is bundled by esbuild as a second entry point, with uPlot in it.
- uPlot runs under this policy. It sets styles through the DOM, not through
  style elements or attributes in markup, and its stylesheet is one of the
  extension's own files.

### 5.4 Themes and accessibility

- Every colour is a VS Code theme variable: `--vscode-charts-blue` for the
  line, and the panel's own foreground, background and borders. Light, dark
  and high contrast themes work without a colour of our own. The line is the
  only series in its chart, so no meaning rests on its colour.
- The table is an HTML table with column headers, so a screen reader reads a
  row as name, value and history.
- Each sparkline has a text alternative that says what the picture does: *10
  changes in 200 scans, from FALSE to TRUE, last changed 3 scans ago*. The
  range uses the texts of the points with the smallest and largest numbers. A
  string has no range, so it gives the number of different values instead. It
  counts samples, not scans, whenever the header does (§4.2).
- Enter on a row, or a click, opens the list of its points: scan, program time
  and value, newest first. This is the history without the picture, and gives
  exact values that a sparkline cannot.
- Rows, pins and the filter can be reached and used by keyboard, with a visible
  focus.
- Updates are not announced. A live region changing every 500 ms would make a
  screen reader unusable.
- Nothing is animated.

## 6. How it differs from the playground

| | Playground | Variable History |
|---|-----------|------------------|
| Axis | Real time, 5 seconds | Program time, 200 scans |
| Points | One per step answer | One per recorded scan |
| Numbers | Parsed from the text | From the variable access API |
| Enumerations, strings | No sparkline | Stepped sparkline |
| Dates and times of day | No sparkline | Sparkline |
| Reading without the picture | None | Text alternative and list of points |

## 7. Amendments to other documents

| Document | Section | Change |
|----------|---------|--------|
| [Debugger Support](debugger-support.md) | Single-threaded DAP loop; Custom DAP Requests; Layer 4; Out of Scope | The server records each completed scan; the two requests; the display; how a history differs from time-travel debugging |
| [Value-Level Variable Access](vm-variable-access.md) | §1 The API | `History` belongs to the same crate |
| [Variable Inspection Model](variable-inspection-model.md) | Scope | The LSP run panel is Variable History |
