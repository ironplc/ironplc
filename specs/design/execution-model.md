# Design: The Resolved Execution Model

status: implemented
date: 2026-10-09

## Overview

An IEC 61131-3 library says what runs, and when, through its `CONFIGURATION`:
the resources it declares, the `TASK`s each resource schedules, the `PROGRAM`
instances bound to those tasks, and the `VAR_GLOBAL`s they share (see
[Task Support](61131-task-support.md)). Which configuration is built, which
program runs under which task, what a task's parameters mean, and which globals
exist are language decisions.

Codegen's driver used to make these decisions while it compiled, reading
`ConfigurationDeclaration`, `ResourceDeclaration`, `TaskConfiguration` and
`ProgramConfiguration` nodes from the library. This design moves them out of
codegen, and makes them the first part of the
[Lowered Program](lowered-program.md):

- **`ironplc-ir`**, a new crate, holds the **execution model**: what runs and
  when, as plain data.
- **Lowering** builds it from a clean analysis, in its `execution_model`
  module, and the lowered program holds it. The analyzer checks the task
  parameters that can make a program invalid, as rules: a negative
  `INTERVAL`, and a `SINGLE` that names no `BOOL` global.
- **Codegen** reads the model from the lowered program, builds the task
  table, the program instance and the global variables from it, and never
  reads the configuration's declarations.

A second backend reads the same model, so it cannot decide differently. This
follows ADR-0056: backends lower; they do not decide what the language means.

## Crates

| Crate | Holds | Depends on |
|---|---|---|
| `ironplc-ir` (new) | The execution model's types, in a module `execution` | `ironplc-dsl`, for `SourceSpan` alone (see [Source positions](#source-positions)); `time` |
| `ironplc-analyzer` | The two task rules | Its dependencies today |
| `ironplc-lowering` | `execution_model`, which builds the model, with the declaration behind each of its ids | `ironplc-analyzer`, `ironplc-ir` |
| `ironplc-codegen` | The capability checks; the task table and globals, built from the model the lowered program holds | `ironplc-ir` |

### Where the model is built

The analyzer built the model until `ironplc-lowering` existed, a departure
from the lowered program's crates that ADR-0065 records. The module moved
into lowering unchanged once lowering built the whole program, and the
requirements on what the model holds became lowering's (`REQ-EM-lowering-*`).

- **`resolve` reads only what a clean analysis holds**: the library and the
  compiler options, never the analyzer's internals.
- **The model's types did not change** when it moved. They are `ironplc-ir`'s
  from the start.
- **Lowering reports nothing about the model.** The model describes the
  library as it is: a library with no `PROGRAM`, several configurations, or
  an instance of a program declared in another file is a valid library. That
  a backend cannot build one is the backend's check (REQ-LOW-lowering-109).
  The rules that can make a program invalid are the analyzer's under
  ADR-0058.

## Representation

This section is the shape of the data a backend receives. It follows the
identity rules of the lowered program (§3.1): nothing is referred to by its
source name, and a name is kept only to label a diagnostic or debug
information.

The model is built to two rules:

- **No source identity is a key.** The model holds no `ConfigurationDeclaration`,
  `ResourceDeclaration`, `TaskConfiguration`, `ProgramConfiguration`, `VarDecl`
  or other declaration node, and no `Id` or `TypeId` that a backend looks
  anything up by. A backend that has the model has every decision already
  made, and nothing to make it again from.
- **A relationship is ownership where it can be, and an id the model allocated
  where it cannot.** A backend never resolves a name, and never searches a
  table for an entry that might be missing.

### The types

```rust
// ironplc-ir, module `execution`

/// What `resolve` built: the library as it is. Whether a backend can build it
/// is the backend's check. The fields are private, so `ExecutionModelBuilder`
/// is the only way to make one.
pub struct ExecutionModel {
    configurations: Vec<Configuration>,   // declared, in source order; or the implicit one
    programs: Vec<ProgramType>,           // indexed by ProgramId
    globals: Vec<Global>,                 // indexed by GlobalId: variable-table order
}
impl ExecutionModel {
    pub fn configurations(&self) -> &[Configuration];
    pub fn program(&self, id: ProgramId) -> Option<&ProgramType>; // None: another model's id
    pub fn global(&self, id: GlobalId) -> Option<&Global>;        // None: another model's id
    pub fn programs(&self) -> impl Iterator<Item = (ProgramId, &ProgramType)>; // in added order
    pub fn globals(&self) -> impl Iterator<Item = (GlobalId, &Global)>;        // variable-table order
}

pub struct Configuration {
    pub name: Option<DebugName>,          // None: the implicit configuration
    pub resources: Vec<Resource>,         // declaration order; implicit one last, if any
}

pub struct Resource {
    pub name: Option<DebugName>,          // None: the implicit resource
    pub tasks: Vec<Task>,                 // declared tasks, then the implicit one
    pub globals: Vec<GlobalId>,           // its own VAR_GLOBAL, declaration order
}

pub struct Task {
    pub name: Option<DebugName>,          // None: an implicit task
    pub priority: u32,                    // as declared
    pub schedule: Schedule,
    pub instances: Vec<ProgramInstance>,  // the instances this task runs, in order
}

pub enum Schedule {
    Cyclic { interval: time::Duration },                          // positive INTERVAL, no SINGLE
    Freewheeling,                                                 // zero or no INTERVAL, no SINGLE
    Event { trigger: Trigger, interval: Option<time::Duration> }, // SINGLE
}

pub enum Trigger {
    Global(GlobalId),                     // SINGLE := <global>
    Constant,                             // SINGLE := <constant>
}

pub struct ProgramInstance {
    pub name: Option<DebugName>,          // None: an implicit instance
    pub program: InstanceOf,
}

pub enum InstanceOf {
    Program(ProgramId),                   // a PROGRAM declaration of the library
    Unresolved(DebugName),                // any other type name, as written
}

pub struct ProgramType {
    pub name: DebugName,
}

pub struct Global {
    pub name: DebugName,
    pub kind: GlobalKind,
}

pub enum GlobalKind {
    System(SystemGlobal),                 // provided by the compiler
    Declared(GlobalScope),                // declared in the source
    Static,                               // a VAR_STAT of a function, block or method
}

pub enum SystemGlobal { UpTime, UpLTime, TimeOfDay }

pub enum GlobalScope { TopLevel, Configuration, Resource }

/// Allocated by `ExecutionModelBuilder`; valid only for the model it builds.
pub struct ProgramId(usize);              // private field: a position
pub struct GlobalId(usize);               // private field: a position

/// The only way to make a model. Adding a program or a global returns its id,
/// so every id names an entry the model holds.
pub struct ExecutionModelBuilder { /* private */ }
impl ExecutionModelBuilder {
    pub fn add_program(&mut self, program: ProgramType) -> ProgramId;
    pub fn add_global(&mut self, global: Global) -> GlobalId;
    pub fn build(self, configurations: Vec<Configuration>) -> ExecutionModel;
}

/// A source name, for a diagnostic or debug information. It is not `Eq`,
/// `Hash` or `Ord`, so it cannot be compared or used as a key.
pub struct DebugName { text: String, span: SourceSpan }
impl DebugName {
    pub fn new(text: impl Into<String>, span: SourceSpan) -> Self;
    pub fn span(&self) -> SourceSpan;
}
impl Display for DebugName { /* the name as written */ }
```

### How each relationship is held

| Relationship | Held by | Why it cannot be wrong |
|---|---|---|
| A configuration belongs to the library | `ExecutionModel::configurations` | Ownership |
| A resource belongs to a configuration | `Configuration::resources` | Ownership |
| A task belongs to a resource | `Resource::tasks` | Ownership |
| An instance runs under a task | `Task::instances` | Ownership: an instance cannot name a task of another resource, or none |
| An instance instantiates a program | `InstanceOf::Program(ProgramId)` | Returned by the builder when the program is added; `resolve` adds only declared `PROGRAM`s. An instance of anything else is `InstanceOf::Unresolved`, which names no entry |
| A task is triggered by a global | `GlobalId` | Returned by the builder when the global is added; an undeclared one is an analysis error |
| A global's place in the variable table | Its position in `globals` | The position is the id |

The two ids are positions in vectors the model owns, never keys into a map.
Their fields are private to `ironplc-ir`, and `ExecutionModelBuilder` is the
only way to make one, so an id always names an entry of the model it came
from. `ExecutionModel` answers `program(ProgramId)` and
`global(GlobalId)` from its own vectors. The only way to miss is to ask one
model about an id another model allocated, which is a compiler defect and is
reported as P9998. A backend that keys its layout by `GlobalId` needs no
lookup at all (REQ-LOW-codegen-123 asks the same of the lowered program).

`instance → task` is the one relationship that has to be either ownership or
an id, and `instance → program` the other. They cannot both be ownership: an
instance has one task and one program type, and several instances share both.
Ownership goes to scheduling, which is what this model is for.

### Decisions in the representation

- **The schedule is one value.** `Schedule` carries the data each kind needs,
  so a cyclic task without an interval, or an event task without a trigger,
  cannot be written. Lowering decides the kind ([Task kind](#task-kind));
  no backend reads `INTERVAL` and `SINGLE` to decide it again.
- **The model describes the library, not what a backend can build.** A
  library with no `PROGRAM`, several configurations or several programs, or
  with an instance of a program another file declares, is valid, and the
  model holds it as it is. Each backend checks the model against what it can
  run, and reports what it cannot ([Backend capability
  checks](#backend-capability-checks)). An instance whose type is not a
  `PROGRAM` of the library says so in its type, `InstanceOf::Unresolved`,
  rather than being left out, so that a backend sees it.
- **Implicit objects are present, not inferred.** A library with no
  `CONFIGURATION` but a `PROGRAM` gets an implicit configuration. A program
  nothing binds runs under a task the model lists, in a resource the model
  lists. Only their names are absent.
- **A system global is named by what it is.** `SystemGlobal::UpTime` tells a
  backend what the runtime writes into it. The backend does not recognise the
  global by its name, or by its type.
- **A global carries no type.** What a backend stores for a declared global is
  the type of the variable the lowered program binds it to, in the program's
  type table, and its starting value is a statement of `init`.
- **The interval is a duration, not microseconds.** Microseconds are the
  container's unit, and the bytecode backend converts.
- **The priority is as declared.** `u32` is what the source can write; the
  container's `u16` is the bytecode backend's limit and its check.
- **Only names carry a position.** A diagnostic about a task's priority or
  interval is labelled at the task's name, so the interval carries no span of
  its own.

### Relationship to the lowered program

The model is the part of the lowered program that says what runs and when,
and is the first thing in `ironplc-ir`:

| Execution model | Lowered program |
|---|---|
| `Resource`, `Task`, `ProgramInstance` | `Program::execution` |
| `ProgramId` | The `PouId` of the program's body |
| `GlobalId` | The `VarId` of the global |
| The storage of a `ProgramInstance` | A global holding the instance (§3.2), which lowering allocates |
| `DebugName` | The names kept on declarations for debug information (REQ-LOW-lowering-021) |

The lowered program's `Program` holds the `ExecutionModel` rather than
repeating it, and binds each `ProgramId` and `GlobalId` to its `PouId` and
`VarId` (`ExecutionBindings`). Lowering resolves the model, with the
declaration behind each id, from the library it lowers, so a backend reaches
no declaration through the model.

Only POUs reachable from a program instance are lowered
(REQ-LOW-lowering-025), so a library with no program instance lowers nothing.
With this model a library has no configuration only in its source: the model
gives it an implicit one, whose instances make its `PROGRAM`s reachable, so it
lowers as it compiles today.

### Alternatives for review

- **Instances owned by their program type** rather than by their task, with a
  task id on each instance. Compiling one body once per type reads naturally
  from it, but every scheduling question goes through an id. Rejected because
  scheduling is what the model is for.
- **One flat list of tasks across resources.** The bytecode container's task
  table is flat, so the bytecode backend flattens the model's resources. A
  flat model would lose which resource a task belongs to, which IEC 61131-3
  scopes task names and resource globals by.
- **The `SINGLE` trigger by `GlobalId` or carried on the task as the global's
  slot.** A slot is the backend's layout, so the model gives the global and
  the backend's layout gives the slot.
- **The types in the analyzer until `ironplc-ir` exists.** Rejected: creating
  `ironplc-ir` now puts the model where the lowered program will hold it, and
  sets up the crate the lowering work needs.
- **`ironplc-lowering` at the start, to build the model.** Rejected at the
  time: it would have held one function. The analyzer built the model until
  lowering existed (see [Where the model is built](#where-the-model-is-built)).
- **A source position type of the model's own.** Rejected; see
  [Source positions](#source-positions).

### Source positions

The model keeps `SourceSpan` rather than a position type of its own, and a
backend reaches one only through `DebugName::span`.

- **A span is not what the identity rule is about.** `SourceSpan` is a file id
  and two offsets. It is not syntax, and nothing is looked up by it. The rule
  keeps declaration nodes and source names from being used as keys, and a
  span is neither.
- **A type of the model's own would be converted straight back.** Every
  problem a backend reports is an `ironplc-dsl` `Diagnostic`, whose labels are
  built by `Label::span(SourceSpan)`, and the debug section finds a source
  file by the span's `FileId`. A position type of the model's own would be
  turned back into a `SourceSpan` at every diagnostic, and the two would be
  one thing under two names, free to drift apart.
- **A span is reachable, not stored.** It is a private field of `DebugName`,
  read through an accessor, so a backend uses it to label a diagnostic and has
  no field it could keep or compare.

For a backend to drop `ironplc-dsl` altogether (REQ-LOW-codegen-002 in the
lowered program design), it is not the span alone that has to come from
elsewhere: `SourceSpan`, `FileId`, `Label` and `Diagnostic` go together.
`ironplc-ir` re-exports them from `ironplc-dsl`, and a backend names them
through `ironplc-ir` (see the lowered program design's
[Position in the Pipeline](lowered-program.md#1-position-in-the-pipeline)).
The execution model's own module still imports `SourceSpan` from
`ironplc-dsl` directly.

## Behaviour

### What the model holds

**REQ-EM-ir-001** The model's types hold no declaration node, no reference into a library, and no `Id` or `TypeId`: a name is a `DebugName`, which implements neither `Eq`, `Hash` nor `Ord`, and every reference between parts of the model is ownership or an id the model allocated.

**REQ-EM-ir-002** `ironplc-ir` depends on no compiler crate but `ironplc-dsl`.

The model holds every configuration, resource, task and instance the library
declares. It does not know that the VM runs one configuration and one program
instance; codegen checks that against it (see [Backend capability
checks](#backend-capability-checks)).

### Binding programs to tasks

**REQ-EM-lowering-012** With no `CONFIGURATION` and at least one `PROGRAM`, the model has one implicit configuration holding one implicit resource, which holds one implicit freewheeling task of priority 0, which runs one implicit instance of every `PROGRAM`, in source order. With no `PROGRAM` either, the model has no configuration.

For a library of one `PROGRAM` this is what codegen did before the model, and
the model keeps it. The default
configuration sketched in [Task Support](61131-task-support.md) has a cyclic
task of 10 ms; the compiler has never built that, and this design does not
adopt it.

**REQ-EM-lowering-011** An instance with no `WITH` clause is owned by an implicit freewheeling task of its resource, listed after the declared tasks and shared by every such instance of that resource.

A `WITH` that names a task the resource does not declare is reported by
`rule_program_task_definition_exists` (P4006); the model binds that instance to
the implicit task, so every instance has a task.

**REQ-EM-lowering-013** A configuration that declares no `TASK`, and none of whose resources has a program instance, gets an implicit resource, after its declared ones, which runs an implicit instance of every `PROGRAM` as REQ-EM-lowering-012 describes. A configuration that declares a `TASK` gets no implicit resource.

A configuration that declares a task says what runs, even when that is nothing:
a TwinCAT task file that calls no program reads as a task with no program
instance (see [TwinCAT Task Files](twincat-task-files.md)), and TwinCAT runs no
program for it.

Every instance in an `ExecutionModel` is owned by exactly one task, so an
instance cannot be bound to no task, or to a task of another resource.

### Task kind

**REQ-EM-lowering-020** A task that declares `SINGLE` has an event schedule, whatever its interval; a `SINGLE` naming a global triggers on that global's `GlobalId`.

**REQ-EM-lowering-021** A task with a positive `INTERVAL` and no `SINGLE` has a cyclic schedule, whose interval is recorded as a duration at the precision written.

**REQ-EM-lowering-022** A task with an absent or zero `INTERVAL` and no `SINGLE` has a freewheeling schedule. A zero interval means "as fast as possible", which is what a freewheeling task does; scheduling it as cyclic with a zero period would leave it permanently overdue.

**REQ-EM-lowering-023** The declared priority is recorded unchanged, whatever its size; whether a backend can represent it is the backend's check.

### Several resources, tasks and instances

**REQ-EM-lowering-030** Every resource, task and program instance of the configuration is resolved: a configuration of two resources with several tasks and several instances resolves completely.

The structured text grammar accepts one `RESOURCE` per configuration; the
PLCopen XML front end gives a configuration as many as it declares.

**REQ-EM-lowering-031** Every `CONFIGURATION` the library declares is in the model, in source order, each resolved as REQ-EM-lowering-030 describes; the model does not pick one.

**REQ-EM-lowering-032** Every `PROGRAM` declaration is a program type of the model, in source order, whether or not an instance runs it.

### Globals

**REQ-EM-lowering-040** The globals in scope are listed system first, then top-level `VAR_GLOBAL` in the order the files were given, then the configuration's, then each resource's in declaration order; a global's `GlobalId` is its position in that list.

**REQ-EM-lowering-041** With `allow_system_uptime_global`, the first globals are the system globals `SystemGlobal::UpTime` and `SystemGlobal::UpLTime` (`__SYSTEM_UP_TIME` and `__SYSTEM_UP_LTIME`); with `allow_system_time_of_day_global`, `SystemGlobal::TimeOfDay` (`__SYSTEM_TIME_OF_DAY`) is next. A base set that names one of them in `system_globals` has the same effect as its flag. With neither there are none.

The VM writes the system globals by slot, which is why they come first.

With several configurations, each configuration's globals, then its
resources', follow the top-level ones, configurations in source order.

**REQ-EM-lowering-042** Each resource lists the `GlobalId`s of its own `VAR_GLOBAL`, in declaration order; the implicit resource lists none.

A resource's globals are visible only to the programs of that resource
(IEC 61131-3, 2.7.1), so a backend needs to know which resource declares each.

**REQ-EM-lowering-043** A located `VAR_GLOBAL` with a name (`lamp AT %QX0.0 : BOOL`) is a global like any other; one with no name (`AT %MW4 : INT`) is not listed, in any scope.

No statement and no `SINGLE` can name a located global with no name, for the
same reason a program's located variable with no name is no field of its
instance (see REQ-LOW-lowering-170 in
[Lowered Program](lowered-program.md#32-program-pous-and-variables)).

**REQ-EM-lowering-044** Each `VAR_STAT` variable is a global of kind `GlobalKind::Static`, named `<POU>.<variable>`, or `<block>.<method>.<variable>` for a method's, listed after every other global: the functions' in source order, then each function block's own and then its methods', in declaration order; no resource lists one.

A `VAR_STAT` variable (a TwinCAT and CODESYS extension) exists once for the
whole application: every call of its function or method and every instance of
its function block share it. It is in no resource's scope because the POU that
declares it may be called from a program of any resource. No identifier can
spell its name, so it never collides with a declared global or a `SINGLE`
name. It takes its initial value in `init`, as every other global does.

**REQ-EM-lowering-055** Each variable of a named global variable list (a TwinCAT `.TcGVL`) is a global of kind `GlobalKind::Declared(GlobalScope::TopLevel)`, named `<list>.<variable>`, listed after the top-level globals and before the configurations' globals: the lists in source order, each list's variables in declaration order; no resource lists one, and no `SINGLE` names one.

A list's variable is a `VAR_GLOBAL` outside any configuration, as a top-level
one is, so it has the same kind. A body reaches it only through the list's
name ([Variable Binding](variable-binding.md), section 6), so it is in no
scope a `SINGLE` names a global from, and two lists may declare one name. It
takes its initial value in `init`, as every other global does.

### Instances of a type the library does not declare as a program

**REQ-EM-lowering-054** A program instance whose type is not a `PROGRAM` declaration of the library, such as a function block or a name declared nowhere, is in the model as `InstanceOf::Unresolved`, with its type name as written.

A configuration is commonly kept in a file of its own, and checking that file
alone must not report the programs it names as missing, which is why this is
recorded rather than reported. `check`, the language server and the MCP server
analyze library files that legitimately declare no `PROGRAM`, or several, for
the same reason; the model holds those as they are too.

### Language rules on tasks

These are errors in the library whatever backend compiles it, so they are
analyzer rules, reported by `check` and in the editor.

**REQ-EM-analyzer-060** A task whose `INTERVAL` is negative is reported as P4078.

**REQ-EM-analyzer-061** A task whose `SINGLE` names a variable that is not a declared global is reported as P4007.

**REQ-EM-analyzer-062** A task whose `SINGLE` names a global that is not `BOOL` is reported as P4079.

Codegen used to reject a negative interval as out of range (P4048), and to
accept an undeclared or non-`BOOL` `SINGLE` until it rejected the event task.

### Backend capability checks

Codegen checks the model against what the VM can run. These checks read the model; they resolve nothing. Only
the task of the instance that runs is checked: a task no instance runs under is
never emitted.

**REQ-EM-codegen-001** The task table entry takes its priority, its type and its interval in microseconds from the task the program instance runs under: a cyclic task's interval, and 0 for a freewheeling task.

The container counts the interval in whole microseconds, so a cyclic interval
shorter than one microsecond is 0 there, and the entry is freewheeling rather
than cyclic with a period of 0, as before the model.

**REQ-EM-codegen-002** A model with more than one program instance, or a library with more than one `PROGRAM` declaration, is P9999 with the help naming #1613. So is a configuration that runs no program instance, such as one whose tasks call no program (REQ-EM-lowering-013), labelled at the configuration's name with a secondary label at each task. The VM runs exactly one program instance; lifting that limit removes this check.

**REQ-EM-codegen-003** An event task is P4047: the VM does not schedule event tasks.

**REQ-EM-codegen-004** A priority above 65535 or an interval that does not fit 64-bit microseconds is P4048, labelled at the task's name: the container stores them in those widths.

**REQ-EM-codegen-008** A model that the container cannot hold is reported, in this order: a model with no `PROGRAM` is P4020, whatever else it holds; a model with more than one configuration is P4081, labelled at the second; and a configuration with an `InstanceOf::Unresolved` instance is P4080, labelled at each such type name. Several `PROGRAM`s are P9999 (REQ-EM-codegen-002).

Codegen used to compile the only `PROGRAM` freewheeling and ignore an instance
of a function block or of an undeclared program; such a library now reports
P4080 instead of compiling. Codegen also used to build the last of several
configurations without a word; that now reports P4081.

**REQ-EM-codegen-006** The container header's system-uptime flag is set exactly when the model lists `SystemGlobal::UpTime`, and its time-of-day flag exactly when the model lists `SystemGlobal::TimeOfDay`.

**REQ-EM-codegen-009** The variable table starts with the system, top-level and configuration globals, then the globals of the resource that runs the program instance, in the model's order, before the program's own variables; the globals of any other resource have no storage.

Codegen used to give a resource's `VAR_GLOBAL` no storage, so a program that
read one through `VAR_EXTERNAL` did not compile. A program that declares a
resource global it never uses now has its own variables one slot later per
such global.

**REQ-EM-codegen-007** `ironplc-codegen` builds the task table and the global variables from the execution model the lowered program holds, and reaches no declaration of the library.

A program that compiled before the model compiles to the same container bytes
under it.
