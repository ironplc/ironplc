# Plan: Writing and forcing variables in the debugger

Builds [Writing and Forcing Variables](../design/variable-forcing.md) and
[ADR-0092](../adrs/0092-a-force-is-applied-at-the-start-and-end-of-each-scan.md).
The design says what each part does. This plan says in which order it is built,
where the code goes, and how each part is checked. It is not meant to merge.

## Goal

A person debugging a program can set a variable once, or hold it at a value
scan after scan until they release it. What is forced can always be seen.

## Architecture

The debug server (`ironplcvmd`) keeps a list of forces. It writes them with
`Variable::write` when a scan completes. The VM does not change.

| Piece | Where | New or changed |
|---|---|---|
| Reading a value from text | `container/src/debug_format/parse.rs` | New |
| `Variable::parse`, for one variable | `vm-variables/src/variable.rs`, `error.rs` | Changed |
| Turning constant inference off | `parser/src/options.rs`, `analyzer/src/xform_mark_unwritten_constants.rs`, `ironplc-cli/bin/main.rs` | Changed |
| The list of forces | `vm-cli/src/dap/forces.rs` | New |
| Console commands | `vm-cli/src/dap/console.rs` | New |
| Requests, marks, the `Forced` scope | `vm-cli/src/dap/{state,session,scopes,types,client}.rs` | Changed |
| Menu, commands, status bar | `integrations/vscode/src/forcing.ts`, `forcingLogic.ts`, `package.json` | New and changed |

Paths under `compiler/` leave that folder out.

## Order

Ten pull requests: two prefactors and eight core changes. Each leaves `main`
releasable.

| # | Pull request | Needs |
|---|---|---|
| 1 | Prefactor: split the debug server's tests | |
| 2 | Prefactor: one way from a row to its variable | |
| 3 | Read a value from text | |
| 4 | `--no-constant-inference`, used by the debugger's compile | |
| 5 | `setVariable` | 1, 2, 3 |
| 6 | Force and release | 5 |
| 7 | Console commands | 6 |
| 8 | VS Code menu, commands and status bar | 4, 6 |
| 9 | Forces in the `ironplc/variableHistory` answer | 6, and issue 3050 step 10 |
| 10 | Forces in the Variable History display | 9, and issue 3050 steps 8 and 11 |

1 to 4 do not depend on each other. After 8, forcing works in VS Code without
Variable History, so 9 and 10 can wait for
[issue 3050](https://github.com/ironplc/ironplc/issues/3050) without holding
up the rest.

**Overlap with issue 3050.** Its step 9 still has to split the same tests as 1
here, so whichever work gets there first does it, and the other drops it. Its
step 10 records a scan in the same place 6 applies forces, in
`Session::run_round`. The order there is fixed by both designs: apply the
forces, then record.

## Decisions

None is open. The design records the answers (§9). One changes what an
existing program gets, so 4 lists it in its description: when a program is
compiled for debugging, a `FOR` step naming a variable that is zero and never
written reports P9999 instead of P4093 (§3.1).

These are engineering choices the design leaves open. Reviewers can object to
them here:

- **A console command answers with its line instead of also sending an
  event.** VS Code prints the result of an `evaluate` request, so a separate
  `output` event would show the line twice. REQ-VF-vm-cli-042 asks for one.
- **`--no-constant-inference` is not a language feature.** It becomes a field
  of `CompilerOptions` beside `base_set`, not an entry of
  `define_compiler_options!`. An entry there would appear in every dialect
  list, in the extension's settings and in MCP.
- **Text is read by new code, not by the compiler's parser.**
  `ironplc-container` is below the parser and cannot use it. The two must
  agree on durations and string escapes, so a test in a crate that can see
  both compares them (3).

## Prefactoring

### 1. Split the debug server's tests

`vm-cli/src/dap/server.rs` has 1,717 lines, about 1,600 of them tests, against
a limit of 1,000. `vm-cli/tests/dap.rs` has 941, and 5 to 7 add to it.

- [ ] Move the unit tests out of `server.rs`, grouped by what they test, with
      the fixture containers in one support module.
- [ ] Move `frame`, `run_dap`, `compile_to_container` and the response helpers
      of `tests/dap.rs` to a shared module, so a `tests/` file for forcing can
      use them.
- [ ] No assertion changes.

### 2. One way from a row to its variable

`Scopes::variables` turns a reference into finished text, and forgets which
variable a row came from and who owns it. Requests, marks and `readOnly` all
need that. Without this, each would look the variable up by name, which is what
REQ-VF-vm-cli-024 forbids: a function's `x` and the program's `x` are different
rows.

- [ ] `Scopes` gets one private function from a reference to its rows. A row
      holds the `Variable` handle and an owner: the program or the globals,
      or a function, function block or method.
- [ ] `variables` renders those rows. Its answers do not change.

A global listed in a function block's frame is still a global, so the owner
comes from the variable and not from the frame.

## Core changes

### 3. Read a value from text

Covers REQ-VF-container-001 to 003.

- [ ] `ValueType::parse(self, text) -> Result<Value, ParseError>`, the inverse
      of the renderer, and `EnumDefEntry::parse` for members.
- [ ] Accept what the renderer shows, in particular `RED (0)` for an
      enumeration, `NaN`, `inf` and `-inf` for a real, and `16#00FF`.
- [ ] Read a `REAL` as an `f32` and widen it. Reading it as an `f64` first
      would round twice.
- [ ] Read durations with integer arithmetic on nanoseconds, so
      `LTIME#1.000002ms` is exact. The units and their order follow
      REQ-TL-010 to 023 of [Time Literals](../design/time-literals.md).
- [ ] Leave ranges and string lengths to `encode`, which already checks them.
- [ ] `Variable::parse(&self, text) -> Result<Value, AccessError>`, with a new
      `AccessError` variant that names the variable and its type.
- [ ] List `variable-forcing.md` in `container/build.rs`.

Tests:

- [ ] Property test per type: any value, encoded, rendered and read back, is
      the same value.
- [ ] The same table of durations and of escaped strings is read here and by
      the compiler, with equal results.
- [ ] Rejected: an expression, a variable's name, an unquoted string, an empty
      text.

### 4. `--no-constant-inference`

Covers REQ-VF-analyzer-001 and REQ-VF-cli-001.

- [ ] A field `infer_constants` in `CompilerOptions`, on by default, which no
      profile or dialect changes.
- [ ] `xform_mark_unwritten_constants::apply` takes the options. With the
      inference off it marks nothing but still records the value of each
      declared constant (REQ-CVI-analyzer-060).
- [ ] The `compile` command gets the flag. `check` and `echo` do not.
- [ ] The extension passes it in `IronplcDebugConfigurationProvider.compile`
      only. `compileArgs` is shared with the build task, which must not pass
      it, so a unit test pins both argument lists.
- [ ] Document the flag in `docs/reference/compiler/ironplcc.rst`, and the
      P9999 case in `P4093.rst`.
- [ ] List `variable-forcing.md` in the `build.rs` of the analyzer and the CLI.

Tests:

- [ ] `start : BOOL := FALSE;`, only read: read-only in the container without
      the flag, writable with it. A declared `CONSTANT` is read-only in both.
- [ ] `LEN` of a declared constant string still folds.
- [ ] Once, by hand: run the `ironplc-codegen` suite with the default switched
      off and report the failures. A trial during the design had 7, in codegen
      and lowering, all expecting an inferred constant.

### 5. `setVariable`

Covers REQ-VF-vm-cli-010, 011, 020 and 022 to 024, and the write half of 021
and 031.

- [ ] `Command::SetVariable` becomes legal while paused, and only then.
- [ ] Requests can fail with a message. `Session::answer` has no path for that
      today: every known request succeeds.
- [ ] `may_write` and `may_force` in one place, each giving the reason for a
      refusal. They decide from the row's owner, the section and
      `Variable::read_only_reason`, as the table in design §3 has it.
- [ ] A message for a path such as `motor.speed` that says elements and fields
      cannot be changed yet, rather than that no such variable exists.
- [ ] `readOnly` in the `presentationHint` of every row a write would refuse,
      the `Runtime` rows included.
- [ ] `supportsSetVariable` in the capabilities.
- [ ] The `invalidated` event of REQ-VF-vm-cli-043. The `initialize` arguments
      are not read today. `Client` keeps whether the client supports the event.
- [ ] Update `ironplcvmd.rst` and `debugging.rst`.

This is useful by itself: VS Code offers *Set Value* with no change to the
extension.

### 6. Force and release

Covers REQ-VF-vm-cli-001 to 005, 012, 030 to 032, 040 to 046, and the force
half of 021.

- [ ] `Forces`: an ordered list of a `Variable`, the `Value` and its text. It
      has `force`, `release`, `release_all`, `apply` and `is_empty`.
- [ ] A way to tell whether two `Variable` handles mean the same variable, in
      `ironplc-vm-variables`, which alone may see the slot.
- [ ] Apply the forces in the arm of `run_round` for `Completed` and
      `PausedAfterScan`, before the scan limit is checked, so the last scan
      before `terminated` is covered too.
- [ ] If a write fails there, which only corrupt VM memory can cause, say so in
      the console and drop that force. The session goes on.
- [ ] The three requests, in `Command` and `legal`. A name without a reference
      is looked up in the program instance, then in the globals.
- [ ] Marks in the value text, the `Forced` scope with a reference no frame
      can have, and the menu context on each row.
- [ ] One console line per force and release, `ironplc/forcesChanged`, and the
      line that names what was still forced when the session ends.
- [ ] ADR-0092 becomes `accepted`, and the design `partially implemented`.
- [ ] Update the parts of [Debugger Support](../design/debugger-support.md)
      that say forcing and `setVariable` are not supported.

Tests run compiled programs through `ironplcvmd`:

- [ ] The example of design §1, stepped line by line: `seen` 42, `hugo` 43
      then 42, `frauke` 43.
- [ ] The program assigns the forced variable directly, through a reference,
      and through a function block's output.
- [ ] Forces hold over *Continue* to a later breakpoint, *Step Scan Cycle*, and
      a step past the last line.
- [ ] A fault does not apply them, and the marks stay.
- [ ] A forced program variable and a function's variable of the same name:
      only the first is marked.
- [ ] A global forced from inside a function block's frame.
- [ ] A string, an enumeration and a `TIME`, not only integers.

Measure a free run in a release build before and after, with nothing forced
and with 100 variables forced, and report both in the pull request.

### 7. Console commands

Covers REQ-VF-vm-cli-033 and 034.

- [ ] A parser from the text to a command, tested without a session.
- [ ] `evaluate` is accepted while paused for `context: "repl"`. In any other
      context it is refused as it is today.
- [ ] The commands call the same functions as the requests.
- [ ] `release all` with a variable named `all`, and `:=` inside a string
      value.

### 8. VS Code

- [ ] *Force Value...* and *Release Force* in `debug/variables/context`, shown
      by the menu context the server sets. Hidden from the Command Palette,
      because they need a row.
- [ ] *IronPLC: Release All Forces*, enabled while an IronPLC session is
      stopped.
- [ ] The input box starts from the row's value without its mark. VS Code hands
      a menu command the text of the row only, so `forcingLogic.ts` removes the
      mark. That is safe: a string always ends in a quote, so no value ends as
      a mark does.
- [ ] A refused value shows the server's reason, and the box keeps what was
      typed.
- [ ] The status bar entry, kept per session, from `ironplc/forcesChanged`.
      Releasing from its list needs to know whether the program is stopped. A
      `DebugAdapterTracker` says so. Issue 3050 step 11 needs the same tracker,
      so there is one.
- [ ] Update `debugging.rst` and the extension's README, with a screenshot.

`forcingLogic.ts` does not import `vscode` and is unit tested. The CI job for
the extension has no compiler, so before the pull request a run in VS Code with
the real `ironplcc` and `ironplcvmd` checks the menu, the status bar and the
`Forced` scope.

### 9. Forces in the history answer

Covers REQ-VF-vm-cli-050 to 052.

- [ ] `Forces` keeps, for each variable, the runs of scans at whose end it was
      forced. A run is extended as scans complete and dropped once the history
      no longer holds its scans. Released variables keep theirs until then.
- [ ] `forcedTo` and `forcedScans` in the debug server's answer only.
- [ ] Extend the shared example answers that both sides' tests read.
- [ ] These are the last requirements of the debug server, so list
      `variable-forcing.md` in `vm-cli/build.rs`. Until then its tests name
      their requirement in a comment, as issue 3050 does.
- [ ] Measure the free run again.

### 10. Forces in the display

- [ ] The band behind the sparkline, the mark, the count in the header, and
      `forced` in the hover, the text alternative and the list of points. The
      list is step 12 of issue 3050. If it is not in yet, that step adds the
      word.
- [ ] Ask for the history again when `ironplc/forcesChanged` arrives at a stop.
- [ ] Browser tests: a force of one scan is visible at 60 pixels, and the band
      is drawn in a light, a dark and a high contrast theme.
- [ ] The design becomes `implemented`, except §6 and §7.

## Not built here

- **Located variables (§6).** `%I`, `%Q` and `%M` have no process image yet.
- **Elements and fields (§7).** The variable access API does not reach them.

Each gets an issue when 10 lands, so that the design's remaining sections are
tracked.

## Before each pull request

`cd compiler && just`, `cd specs && just`, and for the extension its lint, unit
tests and invariants. For 5, 6 and 9, also break the new code on purpose in
several places and check that a test fails each time.
