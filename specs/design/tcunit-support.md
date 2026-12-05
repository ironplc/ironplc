# Design: Using TcUnit with IronPLC

status: proposed
date: 2026-12-05

## Overview

This document defines the **user experience** of testing TwinCAT code with
TcUnit in IronPLC: what a user does, and what they see. Where the experience
needs a new command, it also defines that command's contract, `ironplcvm test`.
It does not design how IronPLC implements the experience. That is the next
step. Requirement IDs will be added once the experience is agreed and the owning
crates are known.

[TcUnit](https://github.com/tcunit/TcUnit) is an MIT-licensed unit-testing
framework for TwinCAT 3. Its latest release is 1.3.1, and its README describes it
as "stable but resting". How it is used in TwinCAT:

- A test suite is a function block that `EXTENDS TcUnit.FB_TestSuite`.
- Each test is a method of the suite. It calls `TEST('name')`, asserts with the
  `Assert*` family, and calls `TEST_FINISHED()`. A test may span several cycles.
- A test program declares the suites and calls `TcUnit.RUN()` every cycle.
- Results go to the XAE Error List and, optionally, to an xUnit XML file.
- TcUnit-Runner, a separate Windows tool, drove TwinCAT from CI. It was archived
  in October 2025.
- Users install TcUnit from a `.library` file into TwinCAT's library repository.
  Projects that hold tests add a reference to it.

Issue [ironplc/ironplc#2591](https://github.com/ironplc/ironplc/issues/2591)
proposes a bundled TcUnit *shim*: a clean-room reimplementation of TcUnit's
interface. This document takes the other approach. **IronPLC compiles and runs
TcUnit's own source, unchanged.**

### Why the real TcUnit and not a shim

- **A shim is a second TcUnit.** Its reports, ordering, multi-cycle behaviour and
  limits would drift from TcUnit's. A test that passes against a shim tells the
  user about the shim. With TcUnit's own source, a test passes in IronPLC for the
  same reason it passes in TwinCAT.
- **A declare-only shim cannot run a test.** It gets test projects through
  `check`, and no further. A shim with bodies reimplements TcUnit's public
  surface (some hundred members) and has to follow TcUnit's releases.
- **The work generalises.** What TcUnit needs from IronPLC is the TwinCAT
  language features it uses, the library functions it calls and the runtime
  services it relies on. Other TwinCAT libraries and projects need the same
  things (see *What TcUnit 1.3.1 Does*). Each gap closed for TcUnit opens IronPLC
  to more TwinCAT projects. A shim opens it to TcUnit only.
- **Every user can get the source.** TcUnit is MIT-licensed and public.

The [authoring policy](../steering/compatibility-library-authoring.md) governs
libraries IronPLC *bundles*. IronPLC does not reproduce TcUnit, so reading
TcUnit's source to find what it needs is part of this work. Compatibility
libraries that grow to serve TcUnit are still authored clean-room, from each
vendor's public documentation.

## Goals

- A TwinCAT solution whose projects use TcUnit is checked, compiled and has its
  tests run by IronPLC, with no edit to its code or to TcUnit. This is the
  [portability promise](compatibility-libraries.md) applied to a third-party
  library. The test project may need one TcUnit setting turned on (**D7**).
- Tests run on Windows, macOS and Linux with no TwinCAT installation, license or
  PLC.
- CI gets an exit status that fails the build when a test fails, and a JUnit XML
  report.
- A test gets the same result in IronPLC as in TwinCAT. Where IronPLC cannot
  reproduce what a test does, the test project does not compile. It never runs
  with a stand-in that could let it pass (*Safety first* in
  [Compatibility Libraries](compatibility-libraries.md)).
- Running a program as a test is not specific to TcUnit. It works the same on
  every backend, including a future WebAssembly backend.

## Non-Goals

- A TcUnit shim, or a modified copy of TcUnit.
- Knowledge of TcUnit in IronPLC's tools: no parsing of TcUnit's messages, no
  reading of TcUnit's internal variables.
- Reading TwinCAT's `.library` or `.compiled-library` files. Their format is
  proprietary, and IronPLC already documents that it does not read them.
- Fetching TcUnit from the network. A package manager and remote fetch are
  non-goals of [Compatibility Libraries](compatibility-libraries.md).
- Supporting TcUnit releases other than the latest.
- Running tests on a real PLC, or against hardware I/O, ADS peers or motion.
- In this increment: a VS Code Test Explorer, an MCP tool and the playground.
  See *Later*.

## Users and Scenarios

1. **Check.** A TwinCAT developer has test projects that use TcUnit next to
   their application and library projects. They want `ironplcc check` to pass on
   the test projects too, in CI and in VS Code. Issue #2591 reports a corpus with
   40 test suites in four `*Tests` projects. Those projects pass 0 of 49 files
   today.
2. **Run locally.** The developer runs the tests on a laptop, macOS or Linux
   included, without TwinCAT, and reads the results.
3. **Run in CI.** The developer runs the tests on every commit, on an ordinary
   hosted runner. A failing test fails the build, and the CI system shows
   per-test results. Today in TwinCAT this needs a Windows machine with Visual
   Studio, the XAE and a PLC license, plus TcUnit-Runner, which is now archived.
4. **Edit.** The developer writes tests in VS Code and sees problems as they
   type.

## What TcUnit 1.3.1 Does

These facts come from TcUnit's source at tag `1.3.1` (2024-08-14). `master`
differs from it only in documentation and the version number. The experience
below is built on them.

- **Layout.** `TcUnit.sln`, at the repository root, names `TcUnit/TcUnit.tsproj`.
  That names the library project `TcUnit/TcUnit/TcUnit.plcproj`, whose `<Name>`
  is `TcUnit`. A reference to `TcUnit` therefore matches it by name
  (REQ-CL-sources-009). The project declares no `PROGRAM` and no task.
- **References.** `Tc2_Standard`, `Tc2_System` and `Tc2_Utilities` (Beckhoff),
  and `SysFile` and `SysDir` (vendor `System`: CODESYS runtime libraries that
  TwinCAT includes). IronPLC bundles only `Tc2_System` and `Tc2_Utilities` today,
  with few members.
- **Library parameters in `.plcproj`.** TcUnit's references to `Tc2_System` and
  `Tc2_Utilities` set parameter values. This is how a `.plcproj` stores them:

  ```xml
  <PlaceholderReference Include="Tc2_System">
    <DefaultResolution>Tc2_System, * (Beckhoff Automation GmbH)</DefaultResolution>
    <Namespace>Tc2_System</Namespace>
    <Parameters>
      <Parameter ListName="PARAM" xmlns="">
        <Key>TABLE_UPPER_BOUND</Key>
        <Value>15</Value>
      </Parameter>
    </Parameters>
  </PlaceholderReference>
  ```

  TcUnit's own parameters are the `VAR_GLOBAL CONSTANT` list
  `GVL_Param_TcUnit`. Several of them size arrays.
- **Messages.** TcUnit writes its results with `ADSLOGSTR`, through a queue that
  sends one message every 10 ms so the ADS router drops none.
  - The summary is written at error severity: `| ==========TESTS FINISHED
    RUNNING==========`, then `| Test suites:`, `| Tests:`, `| Successful tests:`,
    `| Failed tests:` and `| Duration:`.
  - Per-suite and per-test details are written at hint severity, and only while
    `LogExtendedResults` is `TRUE` (the default). They are what TcUnit-Runner
    parsed.
  - At wall-clock speed, a run with 400 tests spends about 20 s just printing.
- **Report file.** When `xUnitEnablePublish` is `TRUE` (default `FALSE`), TcUnit
  writes an xUnit/JUnit XML report once, when every suite has finished.
  - It writes to `xUnitFilePath`, default
    `'%TC_BOOTPRJPATH%tcunit_xunit_testresults.xml'`. `%TC_BOOTPRJPATH%` is
    TwinCAT's boot project directory.
  - It deletes, opens, writes and closes that one file through `SysFile`. This is
    TcUnit's only file access. The calls are compiled even when publishing is
    off.
  - The report is `testsuites` → `testsuite` → `testcase`. Each test case has a
    `status` of `PASS`, `FAIL` or `SKIP`, and a failed one has a `failure`
    element carrying the assertion message.
  - The `tests` attribute of `testsuites` counts *successful* tests, not all
    tests.
- **Completion.** TcUnit never stops. Once every suite has finished, it stores
  the results, writes the report if enabled and prints the summary. After that
  it does nothing. The flag that records this
  (`FB_TcUnitRunner.AllTestSuitesFinished`) is internal, not part of TcUnit's
  documented interface.
- **Time.** Test and suite durations come from `GETCPUCOUNTER`. The message queue
  and `RUN_IN_SEQUENCE`'s pause between suites use `TON` and `TOF`.
- **TwinCAT runtime information.**
  - TcUnit reads `TwinCAT_SystemInfoVarList._TaskInfo[...]` (`CycleCount`,
    `FirstCycle`), indexed by `GETCURTASKINDEX`, and `_AppInfo.ProjectName`.
  - It names a suite by its instance path (`{attribute 'instance-path'}`),
    without the project name. The suite names in its messages and report
    therefore depend on IronPLC producing TwinCAT's instance paths.
- **Language.** TcUnit uses:
  - Pointers (`POINTER TO`, `ADR`, `^`), `MEMCPY` and `SIZEOF`.
  - `ANY` parameters inspected with `__SYSTEM.TYPE_CLASS`, and a `UNION`.
  - Interfaces, properties, and `REFERENCE TO` with `REF=`.
  - `FB_init` with extra inputs, `{attribute 'call_after_init'}`, `VAR_INST`, and
    access specifiers.
  - Arrays and subranges sized by library parameters.
  - `{attribute 'qualified_only'}` and `{attribute 'pack_mode'}`.
  - Library prefixes that run through a library's own references, such as
    `SysFile.SysTypes.RTS_IEC_RESULT` and `SysDir.CmpErrors.Errors.ERR_OK`.

## The Experience

The examples use this layout: a TwinCAT solution, with TcUnit's source beside
it.

```text
MySolution/
├── MySolution.sln
├── MySolution/
│   ├── MySolution.tsproj
│   ├── App/App.plcproj            (application, references MyLib)
│   ├── MyLib/MyLib.plcproj        (library)
│   └── MyLibTests/
│       ├── MyLibTests.plcproj     (references MyLib and TcUnit)
│       └── POUs/
│           ├── PRG_TEST.TcPOU     (calls TcUnit.RUN())
│           └── FB_Scale_Test.TcPOU (EXTENDS TcUnit.FB_TestSuite)
└── vendor/
    └── TcUnit/                    (TcUnit's source, unchanged)
```

### 1. Get TcUnit's source, once

The user puts TcUnit's source beside the solution (**D1**). IronPLC's
documentation explains how, for example as a git submodule at the latest
release:

```shell
git submodule add https://github.com/tcunit/TcUnit.git vendor/TcUnit
git -C vendor/TcUnit checkout 1.3.1
```

The test projects keep their `TcUnit` reference.

### 2. Check

```shell
ironplcc check --dialect twincat MySolution vendor/TcUnit
```

- IronPLC loads TcUnit's library project alongside the solution. Each test
  project's `TcUnit` reference resolves to it (REQ-CL-sources-009).
- TcUnit's own references activate IronPLC's bundled compatibility libraries, as
  they do for any TwinCAT project.
- On success the command prints nothing, like any `check`.
- If the user forgets `vendor/TcUnit`, P6011 names the missing `TcUnit` library.
  Its documentation page gets a TcUnit example of the fix.
- A problem reported inside TcUnit's own files means IronPLC cannot compile
  TcUnit 1.3.1. That is an IronPLC defect, not the user's.

### 3. Turn on TcUnit's report

TcUnit writes its report only when `xUnitEnablePublish` is `TRUE`. In TwinCAT's
Library Manager, the user sets it once in the test project's TcUnit parameters.
TwinCAT stores the value in `MyLibTests.plcproj`, and IronPLC reads it from
there. TwinCAT then also writes the report when the tests run there. Whether
this setting is required, or can also be supplied on the command line, is
decision **D7**.

### 4. Run the tests

```shell
ironplcc compile --dialect twincat MySolution/MySolution/MyLibTests MySolution/MySolution/MyLib vendor/TcUnit -o tests.iplc
ironplcvm test tests.iplc --files out --report tcunit_xunit_testresults.xml
```

- **Compile** names the test project and the projects it references, not the
  whole solution, so that only the test project's programs run. This matches
  TcUnit-Runner, which named the task to run. The test project's tasks run its
  programs at their configured cycle times.
- **Test** runs the program under the contract in *The `ironplcvm test`
  Command*. Here that means the following.
  - Time is simulated, so no test waits on the wall clock.
  - The program's storage is `out/`. TwinCAT's `%TC_BOOTPRJPATH%` names that
    directory, so TcUnit's default path writes
    `out/tcunit_xunit_testresults.xml`.
  - TcUnit's messages appear on standard output, verbatim, in the order TcUnit
    wrote them, each marked with its severity.
- **End.** Once TcUnit has written the report and its queued messages have been
  printed, the run ends. The exit status comes from the report: 0 if every test
  passed, 1 if any failed.
- **Report.** The report stays at `out/tcunit_xunit_testresults.xml` for CI to
  publish.

### 5. In CI

The same commands, on any hosted runner, after IronPLC is installed:

```shell
git submodule update --init
ironplcc check --dialect twincat MySolution vendor/TcUnit || exit 1
ironplcc compile --dialect twincat MySolution/MySolution/MyLibTests MySolution/MySolution/MyLib vendor/TcUnit -o tests.iplc || exit 1
ironplcvm test tests.iplc --files out --report tcunit_xunit_testresults.xml || exit 1
```

### 6. In VS Code

- The user opens the solution folder and adds `vendor/TcUnit` as a second
  workspace folder (**File → Add Folder to Workspace**). The extension already
  merges workspace folders into one compilation unit, as the command line merges
  the paths it is given. TcUnit's types therefore resolve, and test files show
  problems as the user types.
- Running tests from the editor is *Later*.

### 7. TcUnit's configuration

The values the test project sets for TcUnit's parameters apply in IronPLC. A
project that raised `MaxNumberOfTestsForEachTestSuite` to 200 runs a 150-test
suite in IronPLC as it does in TwinCAT. The same holds for TcUnit's own
parameter values for `Tc2_System` and `Tc2_Utilities`. This follows from the
portability promise, so it is not an open decision. It does extend the library
mechanism: today a reference activates a library but carries no values into it.

## The `ironplcvm test` Command

`ironplcvm test` runs a compiled program as a test. A test is a program that
writes a JUnit XML report. The command does not know which framework wrote the
report, or whether any framework did.

```text
ironplcvm test <CONTAINER> --files <DIR> --report <PATH> [--time-limit <DURATION>]
```

- **Time.** Simulated. Each round's time is the time the round is due, and the
  command never waits for the wall clock. How time advances for a task with no
  interval is to be defined.
- **Storage.** The program's file operations act on `<DIR>`. Each vendor's way of
  naming its storage maps onto `<DIR>`: TwinCAT's `%TC_BOOTPRJPATH%`, or a
  relative path. A path outside `<DIR>` fails, as the vendor's function fails for
  a file that does not exist (**D6**).
- **Messages.** Each message the program logs (TwinCAT's `ADSLOGSTR`) is written
  to standard output as one line, with its severity, in the order logged.
- **End.** The run ends at the first of:
  - the program has closed `<DIR>/<PATH>` after writing it, and has then logged
    nothing for a settling period of simulated time (default to be chosen). The
    period lets messages the program queued before writing the report be
    printed;
  - the program traps;
  - the simulated time limit passes.
- **Exit status.**

  | Status | Meaning |
  |--------|---------|
  | 0 | The report holds at least one test case, and none failed or errored. |
  | 1 | Any of: a test case failed or errored; the report holds no test case; the report is not JUnit XML; the time limit passed with no report; the program trapped. |
  | 2 | An input or output error: the container cannot be read, or `<DIR>` cannot be used. |

  A failed test case is one with a `failure` or `error` element. The command
  counts `testcase` elements and does not trust summary attributes: TcUnit's
  `tests` attribute counts only successful tests.
- **Output.** After the program's messages, the command writes one line saying
  why the run ended: the report was written, the time limit passed, or the
  program trapped.

### Why a report file is the contract

The command has to learn, without knowing the framework, when the tests are
done and whether they passed. The alternatives considered:

- **Parse the program's messages**, as TcUnit-Runner did. This is specific to one
  framework's message format, and **D2** rules it out.
- **Watch a variable** (`--until <name>`). TcUnit's completion flag is internal,
  and its results are in internal structures. Naming them would couple IronPLC
  to TcUnit's internals.
- **An IronPLC test function** that the program calls to report results. TcUnit
  does not call it, so this would need a modified TcUnit, which is a non-goal.
- **A JUnit report written through the vendor's own file functions.** This is
  the one output TcUnit produces that is all three of: documented by TcUnit, a
  format CI systems already read, and produced by other frameworks too. Its cost
  is a sandboxed file service, which other programs that use files need anyway.

### Backends

The contract is defined by what a *host* gives a program, not by the bytecode VM.
A future WebAssembly backend offers the same command with the same options and
results.

- **Round time.** Every backend already takes each round's time from its host
  (*Runtime Responsibilities* in the
  [backend guide](../steering/backend-guide.md)). Simulated time is therefore the
  host's choice. Compiled code is the same under `run` and `test`.
- **Messages and files.** Library bodies reach host services through
  `__`-prefixed compiler intrinsics
  ([ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md)). Each
  backend maps those to its host: the bytecode VM to its runtime, a WebAssembly
  module to functions its host supplies. WASI's output streams and pre-opened
  directories already have this shape: a module can reach only the directories
  its host opens for it.
- **End and exit status.** The host decides both from the report file, traps and
  the time limit. The program contributes nothing beyond the services it already
  calls.

The same contract fits the playground, with in-memory storage.

## What Differs from TwinCAT

The documentation states these differences:

- **Time is simulated.** The durations in TcUnit's messages and report are
  simulated durations.
- **Storage** is only the directory given to `--files`.
- **What IronPLC does not provide.** Hardware I/O, ADS communication with other
  devices and motion are not provided. A test that depends on them does not
  compile in IronPLC. IronPLC never substitutes a stand-in.

## Decisions

### Decided

Decided by Garret Fick on 2026-12-05:

- **D1: TcUnit's source comes from the user.** IronPLC documents how to get it
  and how to name it alongside a solution. Getting it is the user's manual step.
  IronPLC neither bundles nor fetches it.
- **D2: `ironplcvm test`, and it is not about TcUnit.** The command defines a
  contract that any test program can meet. It has to work with a future
  WebAssembly backend.
- **D3: simulated time only.** A test run never uses the wall clock.
- **D5: only TcUnit's latest release matters.** That is 1.3.1.

### Open

#### D4: Where the report comes from

D4 asked whether the report should be built by the runner or written by TcUnit,
and depended on how TcUnit works. TcUnit 1.3.1 writes its own report through
`SysFile` (*What TcUnit 1.3.1 Does*). A runner-built report would have to parse
TcUnit's messages, which **D2** rules out.

Recommendation: **TcUnit writes the report**, through IronPLC's file service,
and `ironplcvm test` reads it.

#### D6: What file access a program gets

TcUnit needs to write one file. Giving a program file access at all is a
decision of ADR weight, because it lets a program change files on the host.

| Option | Trade-offs |
|---|---|
| **A. Only inside a directory the user names** *(recommended)* | Uses `--files <DIR>`. Each vendor's path conventions map into `<DIR>`, and without the option every file operation fails as it does on a controller with no storage. A program cannot reach a file the user did not offer, and the same rule carries to WebAssembly's pre-opened directories. |
| B. The host's file system, paths as written | Nothing to configure. But any PLC program could overwrite any file the user can, and Windows paths such as `C:\...` mean nothing on Linux. |

Also to decide: whether `ironplcvm run` gets `--files` too. Recommendation: yes,
as the same host service, but in a later change.

#### D7: How a test project turns on TcUnit's report

| Option | Trade-offs |
|---|---|
| **A. In the project** *(recommended)* | The user sets `xUnitEnablePublish` to `TRUE` in TwinCAT's Library Manager, once. IronPLC reads it from the `.plcproj`. No new mechanism, and TwinCAT writes the report too. The project's settings change, though its code does not. |
| B. Also on the command line | Uses `ironplcc compile --library-parameter TcUnit.GVL_Param_TcUnit.xUnitEnablePublish=TRUE`. Works for any library's parameters, and the project needs no change. Cost: a second way to set a parameter, as `--library` is a second way to activate a library. |

## What the Experience Requires (Next Phase)

None of this is designed here. It is listed so the next phase can start from it.
The items come from TcUnit 1.3.1's source.

- **Language.** The features listed under *What TcUnit 1.3.1 Does*. Each is a
  TwinCAT feature other projects use too.
- **Library prefixes.**
  - `EXTENDS TcUnit.FB_TestSuite`: a prefix on a type name, already designed
    (REQ-CL-analyzer-008).
  - `TcUnit.RUN()`: a prefix on a call, still deferred under *Future Goals* in
    [Compatibility Libraries](compatibility-libraries.md).
  - `SysFile.SysTypes.RTS_IEC_RESULT`: a prefix through a library's own
    references. Issue
    [ironplc/ironplc#2590](https://github.com/ironplc/ironplc/issues/2590)
    raises this as its third question.
- **Library parameters.** Read the `<Parameters>` of a reference in a `.plcproj`
  and apply them to the library's parameter list. Values that size arrays must
  be known at compile time.
- **Compatibility libraries.** Each is authored clean-room from its vendor's
  public documentation, which also says which library declares each member.
  - New: `Tc2_Standard`, `SysFile` and `SysDir`. `SysFile` and `SysDir` are
    CODESYS libraries.
  - Growth in what TcUnit calls, including:
    - `ADSLOGSTR` and its message types;
    - `GETCPUCOUNTER`, `GETCURTASKINDEX` and `MEMCPY`;
    - `T_MaxString`;
    - `F_LTrim`, `F_RTrim` and `F_ToLCase`;
    - `FB_FormatString` and `FB_MemRingBuffer`;
    - the `*_TO_HEXSTR` functions.
- **TwinCAT system information.** `TwinCAT_SystemInfoVarList` (`_TaskInfo`,
  `_AppInfo`) and instance paths that match TwinCAT's.
- **Task configuration.** The test project's tasks and cycle times, read from the
  TwinCAT project files.
- **Host services.** Messages with severity, sandboxed storage (**D6**) and
  simulated time.
- **The command.** `ironplcvm test`, as defined above.

Suggested order: make *Check* pass first, since that is what issue #2591 reports.
Then the host services and `ironplcvm test`. Then *Later*.

## Later

- A VS Code Test Explorer: test cases listed from the report, run from the
  editor.
- A test tool in the MCP server, so agents can run a project's tests.
- `ironplcvm test` in the playground, with in-memory storage.
- A library search path, so the user names TcUnit's location once instead of in
  each command, if users ask for one.

## References

- [TcUnit](https://github.com/tcunit/TcUnit): source at tag `1.3.1`, README,
  `docs/` (user guide, API, FAQ, download) and release notes
- [TcUnit-Runner](https://github.com/tcunit/TcUnit-Runner): README and docs,
  archived 2025-10-17
- [ironplc/ironplc#2591](https://github.com/ironplc/ironplc/issues/2591): the
  shim proposal this document answers
- [ironplc/ironplc#2590](https://github.com/ironplc/ironplc/issues/2590): library
  prefixes and references to sibling projects
- [Compatibility Libraries](compatibility-libraries.md): the portability
  promise, activation channels, references to sibling projects
- [Compatibility Library Authoring](../steering/compatibility-library-authoring.md):
  tiers, and authoring from public documentation
- [Backend Guide](../steering/backend-guide.md): the host's runtime
  responsibilities
- [ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md): library
  functions over compiler intrinsics
- [VM CLI](vm-cli.md): `ironplcvm run` options and exit codes
