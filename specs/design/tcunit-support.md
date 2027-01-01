# Design: Using TcUnit with IronPLC

status: partially implemented
date: 2026-12-05

## Overview

This document defines the **user experience** of testing TwinCAT code with
TcUnit in IronPLC: what a user does, and what they see. Where the experience
needs a new command, it also defines that command's contract. It does not design
how IronPLC implements the experience.

What is built: the first pass of `ironplcc test`, which
[The Test Command](ironplcc-test.md) designs with its requirements. What is
not: TcUnit itself does not compile yet, and neither the report nor an exit
status that reflects the tests exists (*Second Pass: the Report*).

[TcUnit](https://github.com/tcunit/TcUnit) is an MIT-licensed unit-testing
framework for TwinCAT 3. Its latest release is 1.3.1, and its README describes it
as "stable but resting". How it is used in TwinCAT:

- A test suite is a function block that `EXTENDS TcUnit.FB_TestSuite`.
- Each test is a method of the suite. It calls `TEST('name')`, asserts with the
  `Assert*` family, and calls `TEST_FINISHED()`. A test may span several cycles.
  The `Assert*` methods are methods the suite inherits from `FB_TestSuite`,
  which a test calls by their bare name (`AssertTrue(...)`): a call of the
  suite's own method, compiled as a call through `THIS^`
  (REQ-CB-analyzer-069). `TEST` and `TEST_FINISHED` are functions, which a
  test calls as a statement that discards the result: a TwinCAT extension
  that `--allow-function-call-statement` enables (REQ-CB-analyzer-071).
  `TEST` is declared without a return type, so it has no result at all: a
  TwinCAT extension that `--allow-function-without-return-type` enables
  (REQ-CB-analyzer-073).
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

First pass:

- A TwinCAT solution whose projects use TcUnit is checked and compiled by
  IronPLC, with no edit to its code or to TcUnit. This is the
  [portability promise](compatibility-libraries.md) applied to a third-party
  library.
- Its tests run on Windows, macOS and Linux with no TwinCAT installation, license
  or PLC. The user reads the results in TcUnit's own messages.
- A test gets the same result in IronPLC as in TwinCAT. Where IronPLC cannot
  reproduce what a test does, the test project does not compile. It never runs
  with a stand-in that could let it pass (*Safety first* in
  [Compatibility Libraries](compatibility-libraries.md)).
- Running a program as a test is not specific to TcUnit. It works the same on
  every backend, including a future WebAssembly backend.

Second pass: CI gets an exit status that fails the build when a test fails, and
a JUnit XML report (see *Second Pass: the Report*).

## Non-Goals

- A TcUnit shim, or a modified copy of TcUnit.
- Knowledge of TcUnit in IronPLC's tools: no parsing of TcUnit's messages, no
  reading of TcUnit's internal variables.
- How TcUnit's source gets onto the user's disk. IronPLC needs only that it is
  there.
- Reading TwinCAT's `.library` or `.compiled-library` files. Their format is
  proprietary, and IronPLC already documents that it does not read them.
- Fetching TcUnit from the network. A package manager and remote fetch are
  non-goals of [Compatibility Libraries](compatibility-libraries.md).
- Supporting TcUnit releases other than the latest.
- Running tests on the no-std VM (see *Builds*).
- Running tests on a real PLC, or against hardware I/O, ADS peers or motion.
- In this design: a VS Code Test Explorer, an MCP tool and the playground. See
  *Later*.

## Users and Scenarios

1. **Check** (first pass). A TwinCAT developer has test projects that use
   TcUnit next to their application and library projects. They want
   `ironplcc check` to pass on the test projects too, in CI and in VS Code.
   Issue #2591 reports a corpus with 40 test suites in four `*Tests` projects.
   Those projects pass 0 of 49 files today.
2. **Run locally** (first pass). The developer runs the tests on a laptop, macOS
   or Linux included, without TwinCAT, and reads the results.
3. **Run in CI** (second pass). The developer runs the tests on every commit, on
   an ordinary hosted runner. A failing test fails the build, and the CI system
   shows per-test results. Today in TwinCAT this needs a Windows machine with
   Visual Studio, the XAE and a PLC license, plus TcUnit-Runner, which is now
   archived.
4. **Edit** (first pass). The developer writes tests in VS Code and sees
   problems as they type.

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
  - TcUnit does not check whether the write succeeded. It reports the export in
    its messages either way.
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
  - Arrays and subranges sized by library parameters, an array whose
    element type is a subrange written in place, a TwinCAT extension that
    `--allow-array-subrange-element` enables, and a subrange written in place
    as a method's return type, which `--allow-subrange-return-type` enables.
  - A `VAR_IN_OUT CONSTANT` parameter, which `--allow-in-out-constant`
    enables.
  - `{attribute 'qualified_only'}` and `{attribute 'pack_mode'}`.
  - Library prefixes that run through a library's own references, such as
    `SysFile.SysTypes.RTS_IEC_RESULT` and `SysDir.CmpErrors.Errors.ERR_OK`.

## The Experience

The examples use this layout: a TwinCAT solution, with TcUnit's source somewhere
on disk.

```text
MySolution/
├── MySolution.sln
└── MySolution/
    ├── MySolution.tsproj
    ├── App/App.plcproj            (application, references MyLib)
    ├── MyLib/MyLib.plcproj        (library)
    └── MyLibTests/
        ├── MyLibTests.plcproj     (references MyLib and TcUnit)
        └── POUs/
            ├── PRG_TEST.TcPOU     (calls TcUnit.RUN())
            └── FB_Scale_Test.TcPOU (EXTENDS TcUnit.FB_TestSuite)

path/to/TcUnit/                    (TcUnit 1.3.1's source, unchanged)
```

### 1. TcUnit's source is on disk

The user has TcUnit 1.3.1's source on disk, anywhere (**D1**). IronPLC needs
only that it is there. How it got there (a download, a clone, a copy) is not
IronPLC's concern. The documentation says where TcUnit publishes its source and
which release IronPLC supports. The test projects keep their `TcUnit` reference.

### 2. Check

```shell
ironplcc check --dialect twincat MySolution path/to/TcUnit
```

- IronPLC loads TcUnit's library project alongside the solution. Each test
  project's `TcUnit` reference resolves to it (REQ-CL-sources-009).
- TcUnit's own references activate IronPLC's bundled compatibility libraries, as
  they do for any TwinCAT project.
- On success the command prints nothing, like any `check`.
- If the user forgets `path/to/TcUnit`, P6011 names the missing `TcUnit` library.
  Its documentation page gets a TcUnit example of the fix.
- A problem reported inside TcUnit's own files means IronPLC cannot compile
  TcUnit 1.3.1. That is an IronPLC defect, not the user's.

### 3. Run the tests

```shell
ironplcc test --dialect twincat MySolution/MySolution/MyLibTests MySolution/MySolution/MyLib path/to/TcUnit --duration 5m
```

- **One command** compiles and runs, like `cargo test` (**D8**).
- **What runs.** The command names the test project and the projects it
  references, not the whole solution, so that only the test project's programs
  run. This matches TcUnit-Runner, which named the task to run. The test
  project's tasks run its programs at their configured cycle times.
- **Time** is simulated (**D3**). Five minutes of simulated time take as long as
  the host needs to compute them, usually far less than five minutes.
- **Messages.** TcUnit's messages appear on standard output, verbatim and in the
  order TcUnit wrote them, each marked with its severity. The user reads TcUnit's
  summary (`| Failed tests: ...`) for the result.
- **End.** The run ends when the simulated duration has passed, or when the
  program traps. In the first pass, the exit status says whether the program ran,
  not whether its tests passed. The second pass adds that.

### 4. In CI

In the first pass, CI can check the test projects and run the tests to show
their output. A failed test does not fail the build until the second pass.

```shell
ironplcc check --dialect twincat MySolution path/to/TcUnit || exit 1
ironplcc test --dialect twincat MySolution/MySolution/MyLibTests MySolution/MySolution/MyLib path/to/TcUnit --duration 5m || exit 1
```

### 5. In VS Code

- The user opens the solution folder and adds TcUnit's source folder as a second
  workspace folder (**File → Add Folder to Workspace**). The extension already
  merges workspace folders into one compilation unit, as the command line merges
  the paths it is given. TcUnit's types therefore resolve, and test files show
  problems as the user types.
- Running tests from the editor is *Later*.

### 6. TcUnit's configuration

The values the test project sets for TcUnit's parameters apply in IronPLC. A
project that raised `MaxNumberOfTestsForEachTestSuite` to 200 runs a 150-test
suite in IronPLC as it does in TwinCAT. The same holds for TcUnit's own
parameter values for `Tc2_System` and `Tc2_Utilities`. This follows from the
portability promise, so it is not an open decision. It does extend the library
mechanism: today a reference activates a library but carries no values into it.

## The Test Command

The command runs a program as a test. Nothing in it is specific to TcUnit or to
any other framework. It is `ironplcc test` (**D8**).

```text
ironplcc test [OPTIONS] <PATHS>... --duration <DURATION>
```

The `<PATHS>` and the compiler options (`--dialect`, `--library`, `--allow-*`)
are those of `ironplcc compile`.

First-pass contract, which [The Test Command](ironplcc-test.md) designs in
detail:

- **Time.** Simulated. Each round's time is the time the round is due, and the
  command never waits for the wall clock. A task with no interval needs
  `--freewheeling-interval` (**D9**).
- **Messages.** Each message the program logs (TwinCAT's `ADSLOGSTR`) is written
  to standard output as one line, with its severity, in the order logged.
- **Storage.** None in the first pass. A file operation fails as it does on a
  controller with no storage. The command then says once that the program tried
  to use storage, so a user whose project enables TcUnit's report is not misled
  by TcUnit's export message.
- **End.** The run ends when `<DURATION>` of simulated time has passed, or when
  the program traps. A scan that never finishes traps when its fuel is spent
  (**D10**).
- **Exit status.**

  | Status | Meaning |
  |--------|---------|
  | 0 | The program ran for the whole duration. In the first pass a failed test does not change this. |
  | 1 | The program trapped. |
  | 2 | An input or output error. |

  A project that does not compile fails as `ironplcc compile` does, with
  status 1. That includes a source file that cannot be read.
- **Output.** After the program's messages, the command writes one line saying
  how the run ended and how much simulated time passed.

### Builds

Running tests requires the **std** build of IronPLC: the desktop `ironplcc`
that runs on developer machines and CI runners. The **no-std** VM variant, for
embedded targets, does not offer the test command or the host services it uses:
simulated time, messages on standard output and, later, storage.

The no-std VM itself does not change. Its caller already passes in each round's
time (`run_round`'s `uptime`, which the VM's documentation says the caller
may simulate). The caller also supplies the clock that times tasks for the
watchdog. Host services are supplied by the std host the same way, and the std
host is where the test command's logic lives.

### Backends

The contract is defined by what a *host* gives a program, not by the bytecode VM.
A future WebAssembly backend offers the same command with the same options and
results.

- **Round time.** Every backend already takes each round's time from its host
  (*Runtime Responsibilities* in the
  [backend guide](../steering/backend-guide.md)). Simulated time is therefore the
  host's choice. Compiled code is the same whether it runs under test or not.
- **Messages.** A library body writes them to a buffer in the program's memory,
  which every backend has and its host reads
  ([ADR-0098](../adrs/0098-a-library-keeps-log-messages-in-the-programs-memory.md)).
- **Storage.** Library bodies reach it through `__`-prefixed compiler intrinsics
  ([ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md)). Each
  backend maps those to its host: the bytecode VM to its runtime, a WebAssembly
  module to functions its host supplies. WASI's pre-opened directories already
  have this shape.
- **Choosing the host.** `ironplcc` already chooses the backend (*Wire in* in the
  backend guide's walkthrough), so `ironplcc test` can choose the matching host.
- **End and exit status.** The host decides both from what it observes:
  simulated time, traps and, in the second pass, the report. The program
  contributes nothing beyond the services it already calls.

## Second Pass: the Report

The second pass gives CI what it needs: an exit status that reflects the tests,
and a JUnit report. It is deferred because it is a separate piece of work:

- a storage service in the host, confined to a directory;
- mapping each vendor's paths into it (TwinCAT's `%TC_BOOTPRJPATH%`);
- reading JUnit XML in the command;
- decisions **D6** and **D7**.

The first pass needs none of these. It does still need `SysFile` and `SysDir` to
compile, because TcUnit calls them whatever its settings.

What the second pass adds to the command:

```text
ironplcc test [OPTIONS] <PATHS>... --files <DIR> --report <PATH> [--duration <DURATION>]
```

- **Storage.** The program's file operations act on `<DIR>`. Each vendor's way of
  naming its storage maps onto `<DIR>`, so TcUnit's default path writes
  `<DIR>/tcunit_xunit_testresults.xml`.
- **End.** The run ends at the first of:
  - the program has closed `<DIR>/<PATH>` after writing it, and has then logged
    nothing for a settling period of simulated time. The period lets messages
    the program queued before the report be printed;
  - the program traps;
  - the duration passes.
- **Exit status.**

  | Status | Meaning |
  |--------|---------|
  | 0 | The report holds at least one test case, and none failed or errored. |
  | 1 | Any of: a test case failed or errored; the report holds no test case; the report is not JUnit XML; the duration passed with no report; the program trapped. |
  | 2 | An input or output error. |

  A failed test case is one with a `failure` or `error` element. The command
  counts `testcase` elements and does not trust summary attributes: TcUnit's
  `tests` attribute counts only successful tests.
- **The report stays** at `<DIR>/<PATH>` for CI to publish.

With TcUnit, the user turns on `xUnitEnablePublish` (**D7**) and runs:

```shell
ironplcc test --dialect twincat MySolution/MySolution/MyLibTests MySolution/MySolution/MyLib path/to/TcUnit --files out --report tcunit_xunit_testresults.xml
```

### Why a report file is the contract

The command has to learn, without knowing the framework, when the tests are
done and whether they passed. Without a report, the first pass can only run for
a given time. The alternatives considered:

- **Parse the program's messages**, as TcUnit-Runner did. This is specific to one
  framework's message format, and **D2** rules it out. Severity alone does not
  work: TcUnit writes its summary at error severity even when every test passes.
- **Watch a variable** (`--until <name>`). TcUnit's completion flag is internal,
  and its results are in internal structures. Naming them would couple IronPLC
  to TcUnit's internals.
- **An IronPLC test function** that the program calls to report results. TcUnit
  does not call it, so this would need a modified TcUnit, which is a non-goal.
- **A JUnit report written through the vendor's own file functions.** This is
  the one output TcUnit produces that is all three of: documented by TcUnit, a
  format CI systems already read, and produced by other frameworks too. The
  report is TcUnit's own, which settles **D4**: the command reads it and builds
  nothing.

## What Differs from TwinCAT

The documentation states these differences:

- **Time is simulated.** The durations in TcUnit's messages, and in its report
  once there is one, are simulated durations.
- **Storage** is none in the first pass. In the second pass it is only the
  directory given to `--files`.
- **What IronPLC does not provide.** Hardware I/O, ADS communication with other
  devices and motion are not provided. A test that depends on them does not
  compile in IronPLC. IronPLC never substitutes a stand-in.

## Decisions

### Decided

Decided by Garret Fick on 2026-12-05:

- **D1: TcUnit's source comes from the user.** IronPLC needs only that the source
  is on disk. It neither bundles nor fetches it, and it does not prescribe how
  the user gets it.
- **D2: a test command that is not about TcUnit.** The command defines a contract
  that any test program can meet. It has to work with a future WebAssembly
  backend.
- **D3: simulated time only.** A test run never uses the wall clock.
- **D5: only TcUnit's latest release matters.** That is 1.3.1.
- **Scope: no report in the first pass.** The xUnit/JUnit report, and the exit
  status that depends on it, move to a second pass.
- **Builds: std only.** The test command requires the std build. It is not
  available on the no-std variant.
- **D8: the test command is `ironplcc test`.**
  - It compiles and runs in one command, like `cargo test`, with no
    intermediate container.
  - `ironplcc` already embeds the VM to run programs for VS Code
    (`lsp_runner.rs`), with the std clock from `cli-support`.
  - The compiler chooses the backend, so it can choose the matching host when a
    WebAssembly backend exists.
  - `ironplcvm` and the no-std VM stay unchanged.

  Rejected:
  - `ironplcvm test`, because it puts test logic in the production VM's command
    line.
  - A separate runner binary beside `ironplcvmd`, because it needs two commands
    per run and a runner for each backend's artifact.

Decided by Garret Fick on 2027-01-01, for the first pass:

- **D9: a task with no interval needs an option.** The command refuses to run a
  program with such a task unless `--freewheeling-interval` gives the time
  between its scans. It assumes no rate.
- **D10: each scan has a fuel limit by default.** A scan that spends it ends the
  run as a trap. `--fuel-per-scan` changes the limit.
- **D11: the VM crate does not change for the test command.** The program's
  messages are in its own memory.
- **The second pass waits.** Only the first pass is built. D6 and D7 stay open.

### Deferred to the Second Pass

#### D6: What file access a program gets

| Option | Trade-offs |
|---|---|
| **A. Only inside a directory the user names** *(recommended)* | Uses `--files <DIR>`. Each vendor's path conventions map into `<DIR>`, and without the option every file operation fails, as in the first pass. A program cannot reach a file the user did not offer, and the same rule carries to WebAssembly's pre-opened directories. |
| B. The host's file system, paths as written | Nothing to configure. But any PLC program could overwrite any file the user can, and Windows paths such as `C:\...` mean nothing on Linux. |

#### D7: How a test project turns on TcUnit's report

| Option | Trade-offs |
|---|---|
| **A. In the project** *(recommended)* | The user sets `xUnitEnablePublish` to `TRUE` in TwinCAT's Library Manager, once. IronPLC reads it from the `.plcproj`. No new mechanism, and TwinCAT writes the report too. The project's settings change, though its code does not. |
| B. Also on the command line | Uses `--library-parameter TcUnit.GVL_Param_TcUnit.xUnitEnablePublish=TRUE`. Works for any library's parameters, and the project needs no change. Cost: a second way to set a parameter, as `--library` is a second way to activate a library. |

## What the Experience Requires (Next Phase)

None of this is designed here. It is listed so the next phase can start from it.
The items come from TcUnit 1.3.1's source, and all are first pass unless marked.

- **Language.** The features listed under *What TcUnit 1.3.1 Does*. Each is a
  TwinCAT feature other projects use too.
- **Library prefixes.**
  - `EXTENDS TcUnit.FB_TestSuite`: a prefix on a type name, already designed
    (REQ-CL-analyzer-008).
  - `TcUnit.RUN();`: a prefix on a function called as a statement, designed
    (REQ-CL-analyzer-014).
  - `SysFile.SysTypes.RTS_IEC_RESULT`: a prefix through a library's own
    references. Issue
    [ironplc/ironplc#2590](https://github.com/ironplc/ironplc/issues/2590)
    raises this as its third question.
- **Library parameters.** Read the `<Parameters>` of a reference in a `.plcproj`
  and apply them to the library's parameter list. Values that size arrays must
  be known at compile time.
- **Compatibility libraries.** Each is authored clean-room from its vendor's
  public documentation, which also says which library declares each member.
  - New: `SysFile` and `SysDir`. They are CODESYS libraries. In the first
    pass, their file operations fail as on a controller with no storage.
  - Growth in what TcUnit calls, including:
    - `ADSLOGSTR` and its message types;
    - `GETCPUCOUNTER`, `GETCURTASKINDEX` and `MEMCPY`;
    - `T_MaxString`;
    - `F_LTrim`, `F_RTrim` and `F_ToLCase`;
    - `FB_FormatString` and `FB_MemRingBuffer`;
    - the `*_TO_HEXSTR` functions.
- **`Tc2_Standard`.** TcUnit calls the names `Tc2_Standard` declares by its
  input names, such as `LEN(STR := s)`. TcUnit is compiled with the `twincat`
  profile, whose base set does not declare those names, and its
  reference to `Tc2_Standard` supplies them
  ([ADR-0075](../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md),
  proposed). How IronPLC provides `Tc2_Standard` is
  [ADR-0074](../adrs/0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md)'s
  question.
- **TwinCAT system information.** `TwinCAT_SystemInfoVarList` (`_TaskInfo`,
  `_AppInfo`) and instance paths that match TwinCAT's.
- **Task configuration.** The test project's tasks and cycle times, read from the
  TwinCAT project files. Designed in [TwinCAT Task Files](twincat-task-files.md).
- **Host services (std).** Simulated time and messages with severity are built
  ([The Test Command](ironplcc-test.md)). Storage is second pass.
- **The command.** Built, with the first-pass contract.
- **Second pass.** Storage confined to a directory, path mapping, and reading the
  report.

Suggested order:

1. Make *Check* pass, since that is what issue #2591 reports. This is most of
   the work: language, prefixes, parameters and libraries.
2. Add the host services and the first-pass test command.
3. Add the report.

## Later

- A VS Code Test Explorer: test cases listed from the report, run from the
  editor.
- A test tool in the MCP server, so agents can run a project's tests.
- The test command in the playground, with in-memory storage.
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
  responsibilities, and where a backend is chosen
- [ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md): library
  functions over compiler intrinsics
- [no-std VM](no-std-vm.md): the always-no-std VM crate and its std host
- [Debugger Support](debugger-support.md): `ironplcvmd`, the debugger's separate
  runner
- [VM CLI](vm-cli.md): `ironplcvm run` options and exit codes
