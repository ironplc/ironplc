# Design: TwinCAT Task Files

status: approved
date: 2026-12-16

## Overview

A TwinCAT PLC project says what runs, and when, in its task files (`.TcTTO`).
Its `.plcproj` lists each one with `<Compile Include>`, like any other file of
the project. A task has a name, a cycle time, a priority, and the programs it
calls each cycle.

IronPLC does not read task files today: a listed `.TcTTO` is reported as P6007,
and the project runs every `PROGRAM` in one implicit freewheeling task of
priority 0 (REQ-EM-lowering-012). This document covers reading a project's task
files into a standard IEC 61131-3 configuration: a `CONFIGURATION` holding a
`RESOURCE`, a `TASK` for each task file, and a program instance `WITH` that
task for each program a task calls. A TwinCAT project's tasks, cycle times and
priorities then come from the project instead of being made up, which running
TcUnit tests at their real cycle times needs (see
[Using TcUnit with IronPLC](tcunit-support.md)).

### Building On

- [ADR-0071](../adrs/0071-twincat-files-are-read-through-their-project.md) and
  [TwinCAT Project Discovery](twincat-project-discovery.md): a TwinCAT file is
  read only when a `.plcproj` names it.
- [The Resolved Execution Model](execution-model.md): how lowering resolves a
  configuration's tasks and program instances.
- [IEC 61131-3 Task Support](61131-task-support.md): the task table the
  container holds and the VM schedules.

> **Requirement markers.** This document carries `REQ-TTF-*` requirement
> markers (area `TTF` = TwinCAT task files). The `sources` crate owns
> `REQ-TTF-sources-*`, the CLI crate, which holds the language server, owns
> `REQ-TTF-cli-*`, and the `plc2plc` crate owns `REQ-TTF-plc2plc-*`. Each crate
> lists this document in its `build.rs`, with the matching `#[spec_test]`
> conformance tests, in the change that implements its requirements.

## What a Task File Holds

Two public projects provide the samples this design is built from: the tests
project of [AstroBROT](https://github.com/BROTLib/AstroBROT) and TcUnit-Verifier
in [TcUnit](https://github.com/tcunit/TcUnit) 1.3.1. Each has one task file:

```xml
<?xml version="1.0" encoding="utf-8"?>
<TcPlcObject Version="1.1.0.1">
  <Task Name="PlcTask" Id="{7c7c761f-fb84-4898-bda3-5668e2308a7d}">
    <!--CycleTime in micro seconds.-->
    <CycleTime>10000</CycleTime>
    <Priority>20</Priority>
    <PouCall>
      <Name>MAIN</Name>
    </PouCall>
    <TaskFBGuid>{f5fe76a7-7ffb-43e2-908e-8f83a87c6a6c}</TaskFBGuid>
    <Fb_init>{49b9334a-8f02-46a9-98f0-76448480633b}</Fb_init>
    <Fb_exit>{90b28388-d13c-4011-a761-5951efd174a0}</Fb_exit>
    <CycleUpdate>{b92df782-d9c0-4c95-9495-8dbcb386d678}</CycleUpdate>
    <PostCycleUpdate>{495bfd9c-85fc-46ab-9f8d-6c29115ad9b6}</PostCycleUpdate>
    <ObjectProperties />
  </Task>
</TcPlcObject>
```

TcUnit-Verifier's file has the same shape, starts with a byte order mark, and
has no `<ObjectProperties />`.

| Element or attribute | Read as |
|---|---|
| `Name` attribute of `<Task>` | the `TASK`'s name |
| `<CycleTime>` | the `TASK`'s `INTERVAL`, in microseconds, as the file's own comment says |
| `<Priority>` | the `TASK`'s `PRIORITY`, unchanged |
| each `<PouCall>`'s `<Name>` | a program the task calls: one program instance `WITH` the task |
| `Id` attribute, `<TaskFBGuid>`, `<Fb_init>`, `<Fb_exit>`, `<CycleUpdate>`, `<PostCycleUpdate>`, `<ObjectProperties>` | nothing: identifiers of TwinCAT's own objects, with no effect on what runs or when |

### The `.tsproj` copy

A project's `.tsproj` repeats each task, under `<System><Tasks>`, in
different units: AstroBROT's `.tsproj` gives the 10000 µs task above as
`CycleTime="100000"`. IronPLC reads the task file and not the `.tsproj`. The
`.plcproj` lists the task file, and IronPLC reads TwinCAT files through the
`.plcproj` (ADR-0071). The `.tsproj` is not an entry point (see
`TWINCAT_MANIFESTS` in `compiler/sources/src/file_type.rs`), and the task file
states its own unit where the `.tsproj` does not.

### Format facts to confirm

The samples show one task with one call, and Beckhoff's documentation could not
be consulted while writing this design. These facts are assumed and are to be
confirmed against it; a fact that turns out otherwise changes the requirement
named.

- A lower `<Priority>` number is a higher priority, as in IEC 61131-3 and the
  VM (REQ-TTF-sources-004).
- A `<Task>` may hold several `<PouCall>` elements, which run in the order
  listed, and a `<PouCall>`'s `<Name>` names a `PROGRAM` without a namespace
  (REQ-TTF-sources-005).
- A task with no `<PouCall>` calls nothing (REQ-TTF-sources-005 and the change
  to REQ-EM-lowering-013).
- A task with a `<CycleTime>` of 0 runs as often as it can
  (REQ-TTF-sources-003).
- The elements in the table are the only ones that carry no scheduling
  meaning. Others, such as an event trigger, are reported
  (REQ-TTF-sources-006).
- A `.tsproj`'s `CycleTime` counts in 100 ns, and TwinCAT keeps it equal to
  the task file's.

## Reading a Task File

A `.TcTTO` file is a TwinCAT file: it is read only when a `.plcproj` names it,
and REQ-TPD-sources-005 and REQ-TPD-sources-006 apply to it as to a `.TcPOU`.
The playground and the MCP server, which read TwinCAT text with no project,
read task file text as they read other TwinCAT text.

- **REQ-TTF-sources-001** A file whose extension is `.TcTTO`, compared ignoring
  case, is a TwinCAT file, read only through a `.plcproj` that names it.
- **REQ-TTF-sources-002** A task file's `<TcPlcObject>` root holds one `<Task>`
  element, whose `Name` attribute names the task. A task file whose XML is not
  well formed is reported as P0006. One with no `<Task>`, or a `<Task>` with no
  `Name`, is reported as P0009.
- **REQ-TTF-sources-003** `<CycleTime>` is the task's interval, in
  microseconds, as a decimal integer. A `<CycleTime>` that is missing, or not a
  non-negative decimal integer, is reported as P0009. A `<CycleTime>` of 0 is an
  interval of 0, which runs as a freewheeling task does, as an `INTERVAL` of 0
  in source already does.
- **REQ-TTF-sources-004** `<Priority>` is the task's priority, copied
  unchanged, as a decimal integer. A `<Priority>` that is missing, or not a
  decimal integer from 0 to 4294967295, is reported as P0009. A priority the VM
  cannot hold is reported by codegen, as for a `PRIORITY` in source.
- **REQ-TTF-sources-005** Each `<PouCall>` names, in its `<Name>`, a program
  the task calls. It gives one program instance, named and typed by that name
  and bound `WITH` the task, in the order the `<PouCall>` elements appear. A
  `<PouCall>` with no `<Name>` is reported as P0009. A task may have no
  `<PouCall>`, and then has no program instance.
- **REQ-TTF-sources-006** The `Id` attribute and the `<TaskFBGuid>`,
  `<Fb_init>`, `<Fb_exit>`, `<CycleUpdate>`, `<PostCycleUpdate>` and
  `<ObjectProperties>` elements are ignored, as are XML comments. Any other
  attribute of `<Task>`, or element under it, is reported as P0009, naming it.
  An element IronPLC does not know may change when or whether the task runs, and
  reading the task without it would run it on a schedule TwinCAT does not.
- **REQ-TTF-sources-007** What is read from a task file is labelled in the task
  file: the task's name at the `Name` attribute's value, its interval at the
  `<CycleTime>` text, its priority at the `<Priority>` text, and a program
  instance at its `<PouCall>`'s `<Name>` text. A P0009 is labelled at the
  element or attribute it concerns, or at the file when there is none.

No new problem code is needed. P0006 and P0009 already cover a TwinCAT file
that is not well formed and one whose structure IronPLC does not accept.

## A Project's Configuration

The tasks of one PLC project are one application: they run on one runtime and
share the project's global variables. IronPLC builds one configuration per
project, not one per task file. One per file would make a two-task project
two IEC configurations, which IEC 61131-3 treats as two separate PLCs.

- **REQ-TTF-sources-008** The task files one `.plcproj` lists form one
  `CONFIGURATION` holding one `RESOURCE`. The resource holds each task file's
  `TASK`, in the order the `.plcproj` lists the files, and each task's program
  instances. The configuration and the resource are both named after the
  project, as REQ-CL-sources-009 names it: its `<Name>`, else its file stem.
  The resource runs `ON PLC`.
- **REQ-TTF-sources-009** A project whose `.plcproj` lists no task file gets no
  configuration from its project files, and runs as it does today.
- **REQ-TTF-sources-010** A configuration read from task files and one written
  in source are independent: both are kept, and neither changes the other.

The configuration and the resource have no text of their own in any file. A
diagnostic about them is labelled at the `.plcproj`.

Several configurations are valid IEC 61131-3. What the container and the VM do
with more than one is unchanged: codegen reports it, as it does for two
configurations written in source.

### A task that calls nothing

REQ-EM-lowering-013 gives a configuration none of whose resources has a program
instance an implicit resource that runs every `PROGRAM`. Applied to a project
whose tasks call nothing, it would run programs TwinCAT does not run. The change
that reads task files amends it to:

> **REQ-EM-lowering-013** A configuration that declares no `TASK`, and none of
> whose resources has a program instance, gets an implicit resource, after its
> declared ones, which runs an implicit instance of every `PROGRAM` as
> REQ-EM-lowering-012 describes. A configuration that declares a `TASK` gets no
> implicit resource.

Only the PLCopen XML front end produces a resource with no program instance
today: the Structured Text grammar requires one. The amendment changes what
runs for a PLCopen XML configuration that declares a task and instantiates
nothing: it now runs nothing, where today it runs every `PROGRAM`.

## The Language Server

The language server opens a project through the same discovery as the CLI, so a
task file the project lists is read with it.

- **REQ-TTF-cli-001** The language server reports a problem in a task file that
  its project lists at the task file, as the CLI does.

## Displaying a Cycle Time

A `DurationLiteral` keeps its full value (REQ-TL-030), but displays it in whole
milliseconds. A 500 µs task therefore shows as `TIME#0ms` in `plc2plc` output,
and a `T#1.5ms` written in source as `TIME#1ms`, though codegen uses the exact
value. Task files give cycle times below a millisecond, so this is fixed, in
its own change, for every duration.

- **REQ-TTF-plc2plc-001** A duration is rendered exactly, as whole milliseconds
  followed by the remaining fraction of a millisecond in decimal with no
  trailing zeros, such as `TIME#10ms`, `TIME#1.5ms` and `TIME#0.5ms`. A duration
  of a whole number of milliseconds renders as it does today. Rendered text
  parses back to the same duration.

A form with `us` is not used, because IronPLC does not accept that unit
(REQ-TL-010).

## Running a Project's Task

Nothing new is needed in codegen or the VM to run one task at its cycle time.
Codegen writes a cyclic task's interval in microseconds and its priority to the
container's task table, and the VM's scheduler runs tasks in priority order at
their intervals ([VM Task Scheduler](vm-task-scheduler.md)). A host that drives
the VM on simulated time does so with `VmRunning::advance_to`
([Advancing the VM to a Host-Given Time](vm-advance-to.md)).

What remains outside this design:

- The VM runs one program instance; codegen reports a project with more than one
  `PROGRAM` or more than one instance (#1613). The AstroBROT tests project and
  TcUnit-Verifier each have one.
- No host runs a program on simulated time yet. Running TcUnit tests at their
  cycle times needs the test command of
  [Using TcUnit with IronPLC](tcunit-support.md#the-test-command).

## Alternatives Considered

- **Read the `.tsproj`.** It names every task of every PLC project in a
  solution. It is not how IronPLC reads a TwinCAT project (ADR-0071), it does
  not state its unit, and it names the task's programs only through object
  identifiers. Rejected.
- **One configuration per task file.** Needs no step that gathers a project's
  task files, but makes a project with several tasks several PLCs. Rejected.
- **Keep REQ-EM-lowering-013 and let a task that calls nothing run every
  program.** Needs no change to the execution model, but runs programs TwinCAT
  does not, against [ADR-0036](../adrs/0036-no-ironplc-dialect.md). Rejected.
- **Drop a task that calls nothing.** A project whose only task calls nothing
  would then get the implicit configuration of REQ-EM-lowering-012, which runs
  every program. Rejected for the same reason.
- **Ignore every element IronPLC does not know.** Keeps reading task files that
  a newer TwinCAT writes, but would run a task on a schedule TwinCAT does not
  when the unknown element changes when it runs. Rejected; an element shown to
  carry no scheduling meaning is added to the ignored list instead.
