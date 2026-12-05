# Design: Using TcUnit with IronPLC

status: proposed
date: 2026-12-05

## Overview

This document defines the **user experience** of testing TwinCAT code with
TcUnit in IronPLC: what a user does, and what they see. It does not design how
IronPLC delivers that experience. That is the next step. It will be added here,
or in linked design documents, once the experience is agreed. Requirement IDs
will be added at the same time, when the owning crates are known.

[TcUnit](https://github.com/tcunit/TcUnit) is an MIT-licensed unit-testing
framework for TwinCAT 3. Its latest release is 1.3.1, and its README describes it
as "stable but resting". How it is used in TwinCAT:

- A test suite is a function block that `EXTENDS TcUnit.FB_TestSuite`.
- Each test is a method of the suite. It calls `TEST('name')`, asserts with the
  `Assert*` family, and calls `TEST_FINISHED()`. A test may span several cycles.
- A test program declares the suites and calls `TcUnit.RUN()` every cycle.
- Results go to the XAE Error List. TcUnit-Runner, a separate Windows tool,
  drove TwinCAT from CI and wrote a JUnit/xUnit report. It was archived in
  October 2025.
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
  language features it uses, the Beckhoff library functions it calls and the
  runtime services it relies on. Other TwinCAT libraries and projects need the
  same things. Each gap closed for TcUnit opens IronPLC to more TwinCAT projects.
  A shim opens it to TcUnit only.
- **Every user can get the source.** TcUnit is MIT-licensed and public.

The [authoring policy](../steering/compatibility-library-authoring.md) governs
libraries IronPLC *bundles*. IronPLC does not reproduce TcUnit, so reading
TcUnit's source to find what it needs is part of this work. Bundled Beckhoff
compatibility libraries that grow to serve TcUnit are still authored clean-room,
from Beckhoff's public documentation.

## Goals

- A TwinCAT solution whose projects use TcUnit is checked, compiled and has its
  tests run by IronPLC, with no edit to the solution or to TcUnit. This is the
  [portability promise](compatibility-libraries.md) applied to a third-party
  library.
- Tests run on Windows, macOS and Linux with no TwinCAT installation, license or
  PLC.
- CI gets an exit status that fails the build when a test fails, and a JUnit XML
  report.
- A test gets the same result in IronPLC as in TwinCAT. Where IronPLC cannot
  reproduce what a test does, the test project does not compile. It never runs
  with a stand-in that could let it pass (*Safety first* in
  [Compatibility Libraries](compatibility-libraries.md)).

## Non-Goals

- A TcUnit shim, or a modified copy of TcUnit.
- Reading TwinCAT's `.library` or `.compiled-library` files. Their format is
  proprietary, and IronPLC already documents that it does not read them.
- Fetching TcUnit from the network. A package manager and remote fetch are
  non-goals of [Compatibility Libraries](compatibility-libraries.md).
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

The user puts TcUnit's source beside the solution. They take the release that
matches the `.library` they use in TwinCAT, for example as a git submodule:

```shell
git submodule add https://github.com/tcunit/TcUnit.git vendor/TcUnit
git -C vendor/TcUnit checkout <release tag>
```

Nothing in the solution changes. The test projects keep their `TcUnit` reference.
Where the source comes from is decision **D1**.

### 2. Check

```shell
ironplcc check --dialect twincat MySolution vendor/TcUnit
```

- IronPLC loads TcUnit's library project alongside the solution. A loaded project
  already satisfies a reference to its name (REQ-CL-sources-009), so each test
  project's `TcUnit` reference resolves to it.
- TcUnit's own references to Beckhoff libraries activate IronPLC's bundled
  compatibility libraries, as they do for any TwinCAT project.
- On success the command prints nothing, like any `check`.
- If the user forgets `vendor/TcUnit`, P6011 names the missing `TcUnit` library.
  Its documentation page gets a TcUnit example of the fix.
- A problem reported inside TcUnit's own files means IronPLC cannot compile that
  TcUnit version. That is an IronPLC defect, not the user's. The documentation
  lists the TcUnit versions IronPLC is tested with (**D5**).

### 3. Run the tests

```shell
ironplcc test --dialect twincat MySolution vendor/TcUnit
```

One command compiles, runs and reports, like `cargo test` or `dotnet test`.
Whether IronPLC has a TcUnit-aware command at all is decision **D2**. The command
name is illustrative.

- **What runs.** The test project runs the way TwinCAT runs it after activation.
  Its tasks call the programs they are configured to call, at the configured
  cycle time. Projects loaded alongside (TcUnit, `MyLib`) contribute
  declarations and run nothing. If more than one PLC project in the solution has
  tasks, the user names the one to run. This matches TcUnit-Runner, whose `-t`
  option names the task.
- **Time.** Whether time is simulated or taken from the wall clock is decision
  **D3**.
- **Output.** TcUnit's own messages appear on standard output, verbatim and in
  the order TcUnit wrote them. Each message is marked with its Error List
  severity: error, warning or message. IronPLC adds a line of its own only when
  the run itself went wrong: a timeout, a runtime error, or no results.

  ```text
  <TcUnit's messages, exactly as TcUnit writes them>
  ```

- **End.** The run stops when TcUnit has reported the results of every test
  suite. A `--timeout` limit (default to be chosen) stops a run that never
  finishes.
- **Exit status.**

  | Status | Meaning |
  |--------|---------|
  | 0 | Every test passed. |
  | 1 | A test failed, the run timed out, TcUnit reported no test suites, or the program hit a runtime error. |
  | 2 | An input or output error, as for `ironplcvm run`. |

  A project that does not compile fails as `check` does.

  "No test suites" counts as a failure because it almost always means the test
  program never ran.
- **Report.** `--junit <path>` writes a JUnit XML report with one test case per
  TcUnit test, failures carrying TcUnit's assertion message. Most CI systems can
  display this format. Where the report's content comes from is decision **D4**.

### 4. In CI

The same commands, on any hosted runner, after IronPLC is installed:

```shell
git submodule update --init
ironplcc check --dialect twincat MySolution vendor/TcUnit || exit 1
ironplcc test --dialect twincat MySolution vendor/TcUnit --junit test-results.xml || exit 1
```

### 5. In VS Code

- The user opens the solution folder and adds `vendor/TcUnit` as a second
  workspace folder (**File → Add Folder to Workspace**). The extension already
  merges workspace folders into one compilation unit, as the command line merges
  the paths it is given. TcUnit's types therefore resolve, and test files show
  problems as the user types.
- Running tests from the editor is *Later*.

### 6. TcUnit's configuration

TcUnit is configured through library parameters in its `GVL_Param_TcUnit` list.
Documented parameters include `MaxNumberOfTestsForEachTestSuite` (default 100),
`LogExtendedResults` (default `TRUE`), `TimeBetweenTestSuitesExecution` and,
since 1.3.1, `xUnitFilePath`. A TwinCAT user changes them in the Library Manager,
per project, and TwinCAT stores the values in the referencing `.plcproj`.

IronPLC uses the values the project sets. A project that raised
`MaxNumberOfTestsForEachTestSuite` to 200 runs a 150-test suite in IronPLC as it
does in TwinCAT. The user sets nothing for IronPLC. This follows from the
portability promise, so it is not an open decision. It does extend the library
mechanism: today a reference activates a library but carries no values into it.

### What differs from TwinCAT

The documentation states these differences:

- **Time**, depending on **D3**, including the durations TcUnit reports.
- **What IronPLC does not provide.** Hardware I/O, ADS communication with other
  devices and motion are not provided. A test that depends on them does not
  compile in IronPLC. IronPLC never substitutes a stand-in.

## Decisions for a Person

Each decision changes what IronPLC promises its users. The rest of this document
does not assume an answer.

### D1: Where TcUnit's source comes from

| Option | What the user does | Trade-offs |
|---|---|---|
| **A. The user provides it and names it alongside** *(recommended)* | Adds `vendor/TcUnit` to each command, or as a workspace folder in VS Code. | Works with the existing mechanism (REQ-CL-sources-009) on the command line and in VS Code. The version is the user's choice. IronPLC distributes nothing. Cost: one extra path per command. |
| B. A library search path | Names a directory once (option, environment variable or VS Code setting). IronPLC finds a referenced library's source there by name, like TwinCAT's library repository. | Saves repeating the path, and serves every third-party source library. Cost: a new place a library can come from, so the output has to say which copy was used. |
| C. IronPLC bundles TcUnit's source | Nothing. | Zero setup. But it departs from a recorded decision: the bundled-library mechanism refuses vendored third-party source (Tier C), whatever its license. IronPLC would ship one TcUnit version, which may differ from the user's `.library`. TcUnit updates would reach users only with IronPLC releases. |

Recommendation: **A**. It needs no new mechanism. Add B when users ask for a
persistent setting. Under this recommendation, no new mechanism is built until a
second need appears.

### D2: Whether IronPLC has a TcUnit-aware test command

| Option | Trade-offs |
|---|---|
| **A. A `test` command that understands TcUnit's results** *(recommended)* | Stops when TcUnit is done, sets the exit status from the results and writes JUnit. It does what TcUnit-Runner did for TwinCAT, which has no maintained replacement. The TcUnit knowledge lives in the runner. The compiler, the language and TcUnit stay unchanged. |
| B. No TcUnit knowledge in IronPLC | Users compile, then run `ironplcvm run --scans N` and read TcUnit's messages. Nothing TcUnit-specific in IronPLC. But the exit status does not reflect failed tests, `N` is guessed, and each CI pipeline parses the output itself. |

Recommendation: **A**. Scenario 3, CI, is where IronPLC adds the most: it runs
TcUnit tests where TwinCAT cannot.

### D3: Time during a test run

| Option | Trade-offs |
|---|---|
| **A. Simulated time** *(recommended)* | Each cycle advances the clock by exactly the task's cycle time, and cycles run as fast as the host allows. Results are deterministic, and a test that waits on a 5 s timer finishes in milliseconds. This models TwinCAT's real-time task more closely than a non-real-time host's clock does. TcUnit's reported durations become simulated durations. |
| B. Wall-clock time, as `ironplcvm run` uses today | A run takes as long as in TwinCAT. On a loaded CI runner, cycles can start late, so timing-dependent tests can fail intermittently. |

Recommendation: **A**, for `test` only. `ironplcvm run` keeps the wall clock.
This changes what time-dependent programs compute under `test`, so it may
deserve an ADR.

### D4: Where the JUnit report's content comes from

| Option | Trade-offs |
|---|---|
| **A. The runner builds it from the results TcUnit reports** *(recommended)* | This is how TcUnit-Runner built its report. It works for TcUnit 1.1 and later with `LogExtendedResults` at its default, and needs nothing new from the runtime. |
| B. TcUnit writes its own file (`xUnitFilePath`, 1.3.1) | The report is TcUnit's own. But PLC programs would need file access on the host: which directory, and how a `C:\...` path maps on Linux. That sandbox design is bigger than TcUnit. |

Recommendation: **A**. Whether TcUnit's source calls file functions regardless of
its settings is checked in the next phase. If it does, IronPLC must compile those
calls even under A, and their run-time behaviour then needs its own decision.

### D5: Which TcUnit versions IronPLC promises to support

| Option | Trade-offs |
|---|---|
| **A. The latest release (1.3.1), tested in IronPLC's CI. Older releases best-effort.** *(recommended)* | TcUnit is resting, so the latest release is a stable target. One version to test. |
| B. Every 1.x release, tested | Covers users on older `.library` files. Multiplies the test matrix. |

Either way, the next phase decides how IronPLC's own CI obtains TcUnit's source:
a pinned fetch, or a copy in the repository that keeps TcUnit's MIT notice.

## What the Experience Requires (Next Phase)

None of this is designed here. It is listed so the next phase can start from it.
What TcUnit itself needs is established by surveying TcUnit's source.

- **Language.** Whatever TwinCAT language features TcUnit's source uses.
- **Library prefixes.** `EXTENDS TcUnit.FB_TestSuite` is a prefix on a type name,
  already designed (REQ-CL-analyzer-008). `TcUnit.RUN()` is a prefix on a call,
  which is still deferred under *Future Goals* in
  [Compatibility Libraries](compatibility-libraries.md). Issue
  [ironplc/ironplc#2590](https://github.com/ironplc/ironplc/issues/2590) tracks
  prefix resolution.
- **Library parameters.** Values from the referencing `.plcproj` reach the
  library's parameter list. Where `.plcproj` stores them is to be confirmed
  against a real project.
- **Beckhoff library members TcUnit calls.** The bundled compatibility libraries
  grow, authored clean-room per policy.
- **Runtime services.** A channel for a program's log messages to reach the host,
  with severity. The task configuration from the TwinCAT project files.
  Simulated time, if **D3** is A.
- **Running one project.** When several projects are loaded, only the test
  project's tasks run.
- **Results.** The runner knows when TcUnit has finished and which tests failed
  (**D2**, **D4**).
- **Layout.** Which directory of TcUnit's repository the user names (its
  `TcUnit.sln` is at the root), and whether its `.plcproj` `<Name>` is `TcUnit`.
  Both are to be confirmed.

Suggested order: make *Check* pass first, since that is what issue #2591 reports.
Then *Run* and *Report*. Then *Later*.

## Later

- A VS Code Test Explorer: suites and tests listed, run from the editor, failures
  shown at the failing assertion.
- A test tool in the MCP server, so agents can run a project's tests.
- A library search path (**D1** option B), if users ask for one.

## References

- [TcUnit](https://github.com/tcunit/TcUnit): README, `docs/` (user guide, API,
  FAQ, download) and release notes
- [TcUnit-Runner](https://github.com/tcunit/TcUnit-Runner): README and docs,
  archived 2025-10-17
- [ironplc/ironplc#2591](https://github.com/ironplc/ironplc/issues/2591): the
  shim proposal this document answers
- [ironplc/ironplc#2590](https://github.com/ironplc/ironplc/issues/2590): library
  prefixes and references to sibling projects
- [Compatibility Libraries](compatibility-libraries.md): the portability
  promise, activation channels, references to sibling projects
- [Compatibility Library Authoring](../steering/compatibility-library-authoring.md):
  tiers, and the refusal of vendored third-party source
- [VM CLI](vm-cli.md): `ironplcvm run` options and exit codes
