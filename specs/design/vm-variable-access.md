# Design: Value-Level Variable Access

status: implemented
date: 2026-12-04

## Overview

The [IEC 61131-3 conformance suite](https://github.com/garretfick/iec61131-conformance)
motivates this design. The suite checks IronPLC against the standard with
programs paired with traces, one record of inputs and expected outputs per scan.
Its harness sets IronPLC's inputs before each scan and reads the outputs after.
It cannot give a `STRING` or `WSTRING` input, because no call writes a string
from outside the VM, so the suite allows strings as outputs only and its tests
build strings inside the program from scalar inputs
([issue 2547](https://github.com/ironplc/ironplc/issues/2547)). The suite's
harness is the first caller of this API (§4).

The suite is one of several callers that drive a program running in the VM from
outside. Today such a caller works with the VM's storage directly:

- it encodes each value into the 64-bit variable-table slot itself and calls
  `VmRunning::write_variable_raw`, so it has to know that an `INT` is
  sign-extended, a `REAL` is the `f32` bits in the low half and a `TIME` is a
  count of milliseconds;
- it finds a string through the debug section's `STRING_LAYOUT` sub-table and
  parses the [ADR-0035](../adrs/0035-length-and-encoding-prefixed-string-layout.md)
  header out of `data_region()` itself;
- it picks a decoding from the debug section's `iec_type_tag`.

Every change to how the VM stores a value is therefore a change to every such
caller. A change that keeps a function's signature, such as a duration held in
another unit, breaks them without a compile error: the caller writes values the
VM now reads differently. The [Variable Inspection Model](variable-inspection-model.md)
already plans to retire `STRING_LAYOUT` and replace `iec_type_tag`. And a
string cannot be written at all, because no call writes one.

Reading had the same problem in four places. The renderer, MCP's
`value_from_raw`, IronPLC's end-to-end test harness and the suite's harness each
decoded slots their own way, and MCP's copy returned `null` for every string.

This design adds an API that works with values. A caller finds a variable by
name, reads a `Value` and writes a `Value`. IronPLC encodes and decodes, so how
a value is stored stays private to IronPLC. It is the one path for values in
IronPLC: every surface that reads or writes a variable's value goes through it
(§2).

### Scope

In scope: program variables and globals of the types in §1.2, among them
`STRING`, `WSTRING`, the date and time-of-day types and enumerations, read in
any VM state and written while the VM runs; and the rule that every surface
uses this API (§2).

Not in scope:

- Designing the surfaces themselves: MCP `run` stimuli and traces, FMI, the
  debugger's `setVariable` and forcing
  ([Writing and Forcing Variables](variable-forcing.md)), the command line. §2 says what each
  takes from this API and what it keeps; each extends the API when it is built.
- Structures, arrays, function block instances and references (§1.2), except
  reading one string of an array (§1.3.1). `Value`
  is `#[non_exhaustive]`, so adding them later does not break a caller.
- Finding a variable of a function or function block by name. They can be
  listed (§1.1.3).
- Names qualified by program instance in the container itself, such as
  `find("Line.Eye")`: the container records no instance names. A host that
  knows them finds a program variable within one program instance instead
  (§1.1.2). Qualified names in the container come with running more than one
  program instance ([issue 1613](https://github.com/ironplc/ironplc/issues/1613)).
- How a value looks as text. `VariableRenderer` stays the one text renderer
  ([Variable Value Rendering](variable-value-rendering.md)); this API only
  reaches it (§1.7).

### Requirements and conformance

Testable claims carry `REQ-VA-<crate>-NNN` identifiers per
[Development Standards — Design Requirement](../steering/development-standards.md#design-requirement).
`VA` is for **V**ariable **A**ccess. The crate slugs are `vm-variables` (the
API), `container` (the debug sub-table and the codec), `codegen` (emitting the
sub-table) and `vm` (the string store).

The conformance suite checks the result from outside IronPLC. Once its harness
uses this API, its records can give `STRING` and `WSTRING` inputs, and a test
of string behaviour no longer has to build its strings inside the program.

## Design Goals

1. **A caller never handles storage**: no slots, data-region offsets, string
   headers or type tags.
2. **One handle and one `Value` type serve reads and writes**, scalars and
   strings alike.
3. **A write stores exactly the value given, or nothing.**
4. **A write never changes a variable the compiled program treats as fixed.**
5. **IronPLC can change how it stores values, and add types, without breaking a
   compiled caller.**
6. **One path**: every surface that reads or writes a value uses this API, so
   all of them agree on what a value is and which writes are allowed (§2).

## 1. The API

A new `std` crate, `ironplc-vm-variables` (`compiler/vm-variables`), built on
`ironplc-vm` and the container's debug section. The API cannot live in
`ironplc-vm`, which is `no_std` with no conditional compilation
([no_std VM](no-std-vm.md)), because the debug section that maps names to
variables is `std`-only. Nor can it live in `ironplc-container`, which
`ironplc-vm` depends on.

```rust
pub struct Variables { /* private */ }

impl Variables {
    pub fn new(container: &Container) -> Result<Variables, AccessError>;
    pub fn find(&self, name: &str) -> Result<Variable, AccessError>;
    pub fn iter(&self) -> impl Iterator<Item = &Variable>;
    pub fn find_in(&self, instance: usize, name: &str) -> Result<Variable, AccessError>;
    pub fn iter_in(&self, instance: usize) -> impl Iterator<Item = &Variable>;
    pub fn iter_function(&self, function: FunctionId) -> impl Iterator<Item = &Variable>;
    pub fn render(&self, variable: &Variable, vm: &impl VariableView) -> RenderedValue;
}

#[derive(Clone, Debug)]
pub struct Variable { /* private */ }

impl Variable {
    pub fn name(&self) -> &str;
    pub fn type_name(&self) -> &str;
    pub fn value_type(&self) -> Option<ValueType>;
    pub fn is_writable(&self) -> bool;
    pub fn read_only_reason(&self) -> Option<ReadOnlyReason>;
    pub fn section(&self) -> Option<VarSection>;
    pub fn read(&self, vm: &impl VariableView) -> Result<Value, AccessError>;
    pub fn read_string_element(&self, vm: &impl VariableView, index: u32)
        -> Result<String, AccessError>;
    pub fn write(&self, vm: &mut VmRunning<'_>, value: &Value) -> Result<(), AccessError>;
}

#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i128),
    Bits(u64),
    Real(f64),
    /// Signed nanoseconds.
    Duration(i128),
    Date(time::Date),
    TimeOfDay(time::Time),
    DateAndTime(time::PrimitiveDateTime),
    String(String),
    /// The name of a member of an enumeration.
    Enumerated(String),
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Bool,
    Sint, Int, Dint, Lint, Usint, Uint, Udint, Ulint,
    Byte, Word, Dword, Lword,
    Real, Lreal,
    Time, Ltime,
    Date, Ldate,
    TimeOfDay, LtimeOfDay,
    DateAndTime, LdateAndTime,
    String { capacity: u16 },
    WString { capacity: u16 },
    Enumerated,
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarSection { Var, Temp, Input, Output, InOut, External, Global }
```

The calendar values are types of the [`time`](https://docs.rs/time) crate.
`ironplc-vm-variables` re-exports `time`, so a caller builds them with the
version the API uses.

The crate also holds `History`, which records the values of the variables
`Variables::iter` lists at the end of each scan and reads back the recent
ones. [Variable History](variable-history.md) §2 specifies it.

A `Variable` is an owned handle: it holds whatever IronPLC needs to reach the
variable, and none of it is public. The same handle reads and writes, and works
the same whether the value lives in a slot or in the data region.

`ValueType` is the IEC type a variable reads and writes as. It is a fact of the
language, not of storage, and a caller that formats values needs it: MCP writes
an `LINT` as a JSON string and a `DINT` as a number, and the conformance suite
compares a `REAL` and an `LREAL` with different tolerances.

### 1.1 Finding a variable

**REQ-VA-vm-variables-001** `Variables::new` builds its lookup from the
container's debug section; for a container without one it returns
`AccessError::NoDebugSection`.

**REQ-VA-vm-variables-002** `find` returns the program variable or global whose
name matches without regard to case, as IEC identifiers do.

**REQ-VA-vm-variables-003** `find` of a name that no program variable or global
has, including a name only a function or function block declares, returns
`AccessError::NotFound`.

**REQ-VA-vm-variables-004** A `Variable` reports its name as declared and its
declared type name, and `is_writable` is `false` exactly when `write` refuses it
under §1.5.

**REQ-VA-vm-variables-005** `value_type` returns the type of §1.2 the variable
reads and writes as: a subrange's base type, and for a string its capacity in
code units. It returns `None` for a type §1.2 does not support.

### 1.1.1 Listing the variables

A host that shows or describes the program's variables, rather than finding
one it already knows, lists them: OIP's manifest, FMI's model description,
MCP's symbol listing, the debugger's variables view and the playground's
variable table.

**REQ-VA-vm-variables-006** `iter` yields every variable `find` can return,
once each: a name `find` accepts is the name of exactly one listed variable,
and `find` of a listed variable's name returns that variable.

**REQ-VA-vm-variables-007** `iter` yields the variables in the order the
container's debug section records them, so the same container always lists the
same variables in the same order.

**REQ-VA-vm-variables-008** `read_only_reason` returns the `ReadOnlyReason`
that `write` refuses the variable with (§1.5), and `None` exactly when
`is_writable` is `true`.

**REQ-VA-vm-variables-009** `section` returns the section the variable is
declared in, as the debug section records it, and `None` for a code this
version does not know.

A listed variable is the same handle `find` returns, so it reads and writes as
one found by name. The section is reported, not acted on: it does not decide
whether a variable can be written (§1.5). A host derives its own notion of
direction from it, as OIP's manifest and FMI's causality do. Should a container
record two variables whose names differ only in case, the list holds the first,
the one `find` returns.

The debug section does not record a variable's direct address (`AT %IX0.0`);
see §2.1.

### 1.1.2 Within one program instance

A host that knows the name of a program instance finds a program variable
among that instance's variables only. OIP's manifest names a program variable
`Instance.Variable`, such as `Line.Eye`. ironplcc knows the instance names from
the lowered program, maps each to the instance's position in the container's
task table (`Line` to 0), and finds `Eye` within that instance. The container
records no instance names.

**REQ-VA-vm-variables-061** `find_in(instance, name)` returns the program
variable of the program instance at position `instance` in the container's
task table, counting from 0, whose name matches `name` without regard to case.
A program variable is the instance's when the debug section records it for the
program, not for a function or function block, and its slot is in the
instance's variable range: the `var_table_count` slots from `var_table_offset`
of the instance's `ProgramInstanceEntry`.

**REQ-VA-vm-variables-062** `find_in` never returns a global (`VAR_GLOBAL`),
even one whose slot is in the instance's variable range: of a name only a
global has, it returns `AccessError::NotFound`.

**REQ-VA-vm-variables-063** `find_in` returns `AccessError::NotFound` naming
`name` when the task table has no program instance at `instance`, and when no
program variable of the instance has the name, including a name only a
function, a function block or another program instance declares.

**REQ-VA-vm-variables-064** `iter_in(instance)` yields every variable
`find_in(instance, ..)` can return, once each: a name `find_in` accepts for the
instance is the name of exactly one listed variable, and `find_in` of a listed
variable's name returns that variable.

**REQ-VA-vm-variables-065** `iter_in` yields an instance's variables in the
order the container's debug section records them.

**REQ-VA-vm-variables-066** `iter_in` of an instance the task table does not
have yields nothing.

`find_in` and `iter_in` return the same handles `find` and `iter` do, which
read and write the same way. Globals are found with `find`. A global's slot
can be in an instance's range, because a container with one program instance
gives that instance every slot, globals included; the section the debug section
records, not the slot, tells a global apart. ironplcc runs one program instance
today ([issue 1613](https://github.com/ironplc/ironplc/issues/1613)), so
instance 0 is the only one, and its program variables are the variables `find`
returns other than the globals.

Two program instances may each record a variable of the same name, and each is
found within its own instance. `find` and `iter` still return the first
variable of a name in the whole container (§1.1, §1.1.1). Should a container
record two program variables of one instance whose names differ only in case,
`find_in` returns, and `iter_in` lists, the first.

`find_in` reports a name it does not find with the same `NotFound` as `find`,
whose text names the variable but not the instance.

### 1.1.3 Of a function or function block

A host that shows a call stack, as the debugger does, lists the variables of
the function each frame runs. It has that function's id from the VM's frame.

**REQ-VA-vm-variables-070** `iter_function(function)` yields every variable the
debug section records for the function, method or function block whose function
id is `function`, once each, in the order it records them.

**REQ-VA-vm-variables-071** `iter_function` yields nothing for a function the
debug section records no variables for, and nothing for the program or for
`FunctionId::GLOBAL_SCOPE`, whose variables `iter` and `iter_in` list.

These are the same handles `find` returns. All calls of a function, and all
instances of a function block, use the same slots, so the variables hold the
values of the call in progress, or of the latest one when there is none. A host
shows them only for a function that has a frame on the call stack.

### 1.2 Values

A variable's declared type decides which `Value` it reads as and accepts.

| Requirement | Declared type | `Value` | A read returns | A write accepts |
|-------------|---------------|---------|----------------|-----------------|
| **REQ-VA-vm-variables-010** | `BOOL` | `Bool` | the value | any `Bool` |
| **REQ-VA-vm-variables-011** | `SINT`, `INT`, `DINT`, `LINT`, `USINT`, `UINT`, `UDINT`, `ULINT` | `Int` | the value at the declared width | an `Int` inside the type's range |
| **REQ-VA-vm-variables-012** | `BYTE`, `WORD`, `DWORD`, `LWORD` | `Bits` | the value at the declared width | `Bits` that fit the width |
| **REQ-VA-vm-variables-013** | `LREAL` | `Real` | the value | any `Real` |
| **REQ-VA-vm-variables-014** | `REAL` | `Real` | the value, widened exactly | a `Real`, rounded to the nearest `REAL` as `LREAL_TO_REAL` rounds; a finite value beyond the range of `REAL` is `OutOfRange` |
| **REQ-VA-vm-variables-015** | `TIME`, `LTIME` | `Duration` | the value | a duration inside the type's range that the type holds exactly: a `TIME` holds whole milliseconds ([ADR-0021](../adrs/0021-time-32bit-ltime-64bit.md)) and an `LTIME` nanoseconds, signed or unsigned as its debug type tag says ([ADR-0087](../adrs/0087-ltime-counts-nanoseconds-and-its-sign-is-a-behavior-policy.md)) |
| **REQ-VA-vm-variables-016** | `STRING`, `STRING[n]` | `String` | the characters | characters from U+0000 to U+00FF |
| **REQ-VA-vm-variables-017** | `WSTRING`, `WSTRING[n]` | `String` | the characters | characters from U+0000 to U+FFFF |
| **REQ-VA-vm-variables-021** | `DATE`, `LDATE` | `Date` | the day | a day inside the type's range; both start at 1970-01-01 today ([ADR-0025](../adrs/0025-datetime-unsigned-representation.md)) |
| **REQ-VA-vm-variables-022** | `TIME_OF_DAY`, `LTIME_OF_DAY` | `TimeOfDay` | the time of day | a time of day the type holds exactly; both hold whole milliseconds today |
| **REQ-VA-vm-variables-023** | `DATE_AND_TIME`, `LDATE_AND_TIME` | `DateAndTime` | the date and time | a date and time inside the type's range that the type holds exactly; both start at 1970-01-01-00:00:00 and hold whole seconds today |
| **REQ-VA-vm-variables-024** | an enumeration | `Enumerated` | the name of the member that holds the value, in upper case | the name of one of its members, matched without regard to case, or as `Int` the number one of its members holds (REQ-VA-vm-variables-069) |

**REQ-VA-vm-variables-018** A subrange variable reads and writes as its base
type. A write is not checked against the subrange's bounds, because no store
the program makes is checked either (REQ-SR-060 in
[Subrange Code Generation](subrange-codegen.md)).

**REQ-VA-vm-variables-019** A variable of any other type returns
`AccessError::Unsupported` on read and on write: a structure, an array, a
function block instance or a reference.

**REQ-VA-vm-variables-020** A value of one kind does not stand in for another:
`Int(1)` written to a `BOOL`, `Int(255)` written to a `BYTE`, or a `String`
written to an enumeration, returns `AccessError::TypeMismatch`. An enumeration
takes a number as well as a name (REQ-VA-vm-variables-069).

An enumeration reads by the names of its members, and writes by a member's
name or by the number its storage holds for the member. That number is not
always a member's position: the members may have explicit values, as in
`(A := 1, B := 5)` ([Enumeration Code Generation](enumeration-codegen.md) §7).
A surface that has no enumeration type, such as the OIP manifest, which shows
one as an integer, works with the number; one that shows the member, such as
the debugger, works with the name. Decided by Garret.

**REQ-VA-vm-variables-069** Writing `Int(n)` to an enumeration stores the
member whose number is `n`, as writing that member's name does; an `n` that no
member holds returns `AccessError::OutOfRange` and stores nothing.

**REQ-VA-vm-variables-025** When two members of an enumeration hold the same
value, a read returns the name of the one declared first. Of
`(A := 1, B := 1)`, a variable holding 1 reads as `A`, whichever of the two
was assigned.

A surface that shows an enumeration as a number, such as the OIP manifest,
which has no enumeration type, takes the number each member's storage holds
from the variable rather than from the container, and reads and writes by the
member's name:

**REQ-VA-vm-variables-067** `Variable::enumeration_members` of an enumeration
yields each member, in declaration order, as its name, spelled as a read
returns it, and the number its storage holds for it.

**REQ-VA-vm-variables-068** `Variable::enumeration_members` of a variable that
is not an enumeration returns `None`.

**REQ-VA-vm-variables-026** A read gives a time of day as a clock shows it
and a date as a calendar shows it. A `TIME_OF_DAY` or `LTIME_OF_DAY` the
program computed past midnight wraps within the day:
`ADD_TOD_TIME(TOD#23:00:00, T#2h)` reads as 01:00:00. A `DATE` or `LDATE` that
holds a part of a day reads as that day.
[Variable Value Rendering](variable-value-rendering.md) shows these values the
same way.

The character rule for strings is the compiler's rule for string literals
([Character String Literals](string-literals.md), problem P4052): a write of a
text stores what assigning the literal of that text would store. The only
difference is length: a text too long for the variable is refused, not cut
(§1.4).

### 1.3 Reading

**REQ-VA-vm-variables-030** `read` accepts any VM state that implements
`VariableView` (running, stopped or faulted), as `read_variable_raw` does.

**REQ-VA-vm-variables-031** A read changes nothing in the VM.

**REQ-VA-vm-variables-032** A `WSTRING` whose content holds a surrogate code
unit that is not part of a pair returns `AccessError::Unrepresentable`, because
a Rust `String` cannot hold it.

**REQ-VA-vm-variables-033** An `LDATE` or `LDATE_AND_TIME` after 9999-12-31,
the last day a `time::Date` holds, returns `AccessError::Unrepresentable`, and
so does an enumeration variable that holds a value none of its members holds.
A program can compute such a date:
`ADD_LDT_LTIME(LDT#9999-12-31-23:00:00, LTIME#2d)`.

### 1.3.1 Reading a string of an array

A host that prints the messages a program logs reads them from arrays of
strings ([The Test Command](ironplcc-test.md), *The Message Buffer*). An array
is not a `Value`; this reads one of its strings.

**REQ-VA-vm-variables-080** `read_string_element` returns the string at a
position, counting from 0, of a variable declared `ARRAY OF STRING` or
`ARRAY OF WSTRING`, in any VM state.

**REQ-VA-vm-variables-081** `read_string_element` of a variable of any other
type returns `AccessError::Unsupported`.

**REQ-VA-vm-variables-082** `read_string_element` of a position whose storage
is not a string of the array's capacity and encoding returns
`AccessError::ContainerMismatch`.

The container does not record an array's bounds for a variable, so the caller
keeps the position within them. A position past the end can reach another
variable's string when it happens to have the same layout. The
[Variable Inspection Model](variable-inspection-model.md) plans to record the
bounds.

### 1.4 Writing

**REQ-VA-vm-variables-040** `write` takes a running VM only, as
`write_variable_raw` does. Before `start()` the init functions have not run,
and they would overwrite the value.

**REQ-VA-vm-variables-041** A refused write stores nothing: the variable, and
every other variable, keeps its value.

**REQ-VA-vm-variables-042** After a write the VM holds what it would hold had
the program assigned that value to the variable: the slot, or the string's
header and content, are byte-for-byte the same, and a read returns the value
written.

**REQ-VA-vm-variables-043** A `STRING` or `WSTRING` value with more code units
than the variable's capacity returns `AccessError::TooLong`, which gives the
capacity and the value's length. It is not cut to the capacity, as an
assignment in the program would cut it.

**REQ-VA-vm-variables-044** A string write first checks that the string's
header in the data region has the capacity and encoding the debug section
records for the variable. A mismatch, such as a handle used with a VM that runs
a different container, returns `AccessError::ContainerMismatch` and stores
nothing.

### 1.5 Which variables can be written

A write is refused when the compiled program, or the VM, depends on the
variable not being changed from outside:

**REQ-VA-vm-variables-050** A variable declared `CONSTANT`.

**REQ-VA-vm-variables-051** A variable the compiler inferred to be `CONSTANT`
because nothing in the program writes it
([Constant Variable Inference](constant-variable-inference.md),
REQ-CVI-analyzer-001 and REQ-CVI-analyzer-030). Code generation may use such a
variable's initial value instead of reading it. For example, `LEN(cmd)` of a
`cmd : STRING := 'IDLE'` that the program never assigns compiles to `4` today,
so after a write some reads would see the new value and others the old one.
That design requires a build that infers constants to refuse to change one.

**REQ-VA-vm-variables-052** A global the VM maintains, such as
`__SYSTEM_UP_TIME` and `__SYSTEM_UP_LTIME`, which the VM overwrites before
every scan.

**REQ-VA-vm-variables-053** Every variable of a container whose debug section
does not record read-only variables (§3.1). Such a container comes from a
compiler older than this design, and nothing says which of its variables are
safe to change. A reason the container records that this version does not know
(REQ-VA-container-015) makes the variable read-only in the same way.

Each returns `AccessError::ReadOnly` with the reason. The section a variable is
declared in (`VAR`, `VAR_INPUT`, `VAR_OUTPUT`, `VAR_GLOBAL`) does not decide
whether it can be written, because the conformance suite drives variables
declared in any of them. A caller that wants a narrower rule applies it itself.
A variable meant to be driven from outside can be declared `VAR_INPUT`, which
is never inferred constant (REQ-CVI-analyzer-004).

### 1.6 Errors

```rust
#[non_exhaustive]
pub enum AccessError {
    NoDebugSection,
    NotFound { name: String },
    Unsupported { variable: String, declared_type: String },
    TypeMismatch { variable: String, declared_type: String },
    OutOfRange { variable: String, declared_type: String },
    CharacterNotRepresentable { variable: String, character: char, position: usize },
    TooLong { variable: String, capacity: u16, length: usize },
    ReadOnly { variable: String, reason: ReadOnlyReason },
    ContainerMismatch { variable: String },
    Unrepresentable { variable: String },
    Vm { variable: String, trap: Trap },
}

#[non_exhaustive]
pub enum ReadOnlyReason { Constant, MaintainedByVm, NotRecorded }
```

Every error from `find`, `read` or `write` holds the name of the variable, so a
caller can report it without keeping the handle beside the error. A caller
matches the fields it needs and `..` for the rest.

`OutOfRange` is a value of the right kind that the type cannot hold exactly: an
integer outside the type's range, bits wider than its width, a finite value
beyond the range of `REAL`, a duration outside the type's range or finer than
a millisecond, a date or date and time outside the type's range, a time of day
or date and time finer than the type holds, or a name that is not a member of
the enumeration. `CharacterNotRepresentable` counts `position` in characters
of the value, from 0.

**REQ-VA-vm-variables-060** The `Display` text of an error from `find`, `read`
or `write` names the variable, and for `TypeMismatch`, `OutOfRange` and
`Unsupported` its declared type.

`Vm` reports a VM check of §3.2 that the checks above did not already
make. Reaching it means a corrupt data region or a defect in this crate.

### 1.7 Values as text

A host that shows values rather than working with them renders a handle:

**REQ-VA-vm-variables-072** `render` returns the text and validity that
`VariableRenderer` gives the variable, for a variable of any type, those §1.2
does not support among them.

**REQ-VA-vm-variables-073** `render` of a variable the VM has no slot for
returns the placeholder `<unavailable>`, marked as not valid.

The handle comes from the `Variables` that renders it. `render` accepts any VM
state, as `read` does.

## 2. One path for values

Every IronPLC surface that reads or writes the value of a variable does so
through this API: the conformance suite's harness, IronPLC's own end-to-end
tests, MCP's `run` tool, the debugger, FMI, and any surface that comes after
them. A surface does not encode or decode storage itself. When a surface needs
something the API does not offer yet, such as a type, a kind of variable or
another way of finding one, the change that builds the surface extends the API
rather than adding a conversion of its own.

The rule covers reading too. `VariableRenderer` stays the one text renderer,
and it decodes through the same code as `read` (§3.3).

What the API owns and what each surface keeps:

| This API | Each surface |
|----------|--------------|
| `Value`, and how each type is stored | The form values arrive and leave in: trace text, JSON, IEC literal text, FMI's C types |
| The checks of §1.2 and §1.4, and the variables no caller may write (§1.5) | Which of the other variables its callers may touch, such as MCP's inputs only or FMI's inputs by causality |
| Where a variable's value lives | When writes happen: before a scan, while the VM is paused, or on every scan to force a value |

A write takes effect when it is made; the surface decides when to make it.
Keeping timing out of the API keeps the API from growing a mode for each
surface.

### 2.1 Extension points

These are recorded so that the surfaces extend this API in ways that fit
together. None is designed here, because none has a caller yet: a shared shape
is extracted when its second or third caller arrives
([Development Standards — Prefactoring](../steering/development-standards.md#prefactoring)).

- **Other ways to find a variable.** FMI finds a variable by value reference,
  from the I/O metadata the compiler generates, and does not use the debug
  section, which can be stripped. A second finder returns the same kind of
  `Variable`.
- **Other places a value lives.** Once the `%I`/`%Q` process image of the
  [FMI design](fmi-co-simulation-support.md) exists, a write to a variable
  located in `%I` has to go to the input image: written to the variable
  itself, it would be overwritten at the next input snapshot. The handle hides
  that, so every surface sees the same result. The debugger needs fields and array
  elements, once the [Variable Inspection Model](variable-inspection-model.md)
  records their layout.
- **More types.** MCP's JSON and the debugger need structures and arrays.
  `Value` and `ValueType` are `#[non_exhaustive]` for this.
- **Direct addresses.** OIP's manifest and FMI's model description want a
  located variable's `AT` address. The debug section does not record it, and
  recording it changes the container's contents. The surface that first needs
  it adds it, most likely through the I/O metadata FMI finds variables by
  (above), and `Variable` gains an accessor for it.
- **Names qualified by program instance.** A host that knows the instance
  names from the compiler, as ironplcc does when it writes OIP's manifest,
  finds a program variable within one program instance (§1.1.2). Names
  qualified by instance in the container itself, for a host that holds only a
  container (`ironplcvm`, the debugger, MCP running a container it did not
  compile), come with running more than one program instance
  ([issue 1613](https://github.com/ironplc/ironplc/issues/1613)). MCP's names
  are qualified by program type, not by instance.

### 2.2 Raw storage stays

`read_variable_raw` and `write_variable_raw` remain, for an embedder that copies
storage rather than setting values, such as restoring `RETAIN` variables or an
I/O driver on a target without the standard library. Such an embedder cannot
use a `std` crate, and `Value::String` needs a heap, which the VM's targets do
not have ([ADR-0010](../adrs/0010-no-std-vm-for-embedded-targets.md)). This is
not a second way of setting values. If an embedded surface ever needs values
rather than storage, the core of this API moves into a crate that needs no heap
at that point.

## 3. What changes underneath

### 3.1 Read-only variables in the debug section

The debug section records which variables §1.5 refuses, in a new sub-table,
tag 11 `READ_ONLY_VAR`. Tag 11 is the next unused tag: tags 5 and 10 are taken
by the [Variable Inspection Model](variable-inspection-model.md), and tags 7
and 8 are reserved. A reader skips a tag it does not know, so existing tools
keep reading containers that carry it, and the container format version does
not change.

| Requirement | Offset | Field | Type | Description |
|-------------|--------|-------|------|-------------|
| **REQ-VA-container-010** | 0 | count | u16 | Number of entries |
| **REQ-VA-container-011** | 2 | entries | [ReadOnlyVarEntry; count] | 4 bytes each |

| Requirement | Offset | Field | Type | Description |
|-------------|--------|-------|------|-------------|
| **REQ-VA-container-012** | 0 | var_index | u16 | A program variable or global |
| **REQ-VA-container-013** | 2 | reason | u8 | 0: `CONSTANT`, declared or inferred; 1: maintained by the VM |
| | 3 | reserved | u8 | Zero |

**REQ-VA-container-014** A debug section read without a tag 11 payload records
that read-only variables are unknown, which is not the same as an empty table
(`DebugSection::read_only_vars` is `None`).

**REQ-VA-container-015** A reader treats a `reason` it does not know as
read-only.

**REQ-VA-codegen-010** Code generation that emits a debug section always emits
the tag 11 payload, with no entries when no variable is read-only.

**REQ-VA-codegen-011** It emits an entry with reason 0 for every program
variable and global that is `CONSTANT` after constant inference.

**REQ-VA-codegen-012** It emits an entry with reason 1 for every global the
compiler provides.

The lowered program does not record `CONSTANT` today: `lowering/src/variables.rs`
folds the qualifier into `Retention::None`. The change carries it into the
lowered program's variable declarations, with what the
[Backend Guide](../steering/backend-guide.md) requires of a change to the
lowered program.

### 3.2 Writing a string in the VM

The VM gains one store that keeps the string invariants of ADR-0035. Its only
intended caller is `ironplc-vm-variables`.

```rust
// ironplc-container, no_std
pub struct StringRef<'a> { /* char_width, bytes */ }

impl<'a> StringRef<'a> {
    pub fn narrow(latin1: &'a [u8]) -> StringRef<'a>;
    /// `None` when `utf16le` has an odd number of bytes.
    pub fn wide(utf16le: &'a [u8]) -> Option<StringRef<'a>>;
}

// ironplc-vm
impl VmRunning<'_> {
    pub fn write_string(&mut self, data_offset: u32, value: StringRef<'_>) -> Result<(), Trap>;
}
```

**REQ-VA-vm-010** `write_string` returns `Trap::DataRegionOutOfBounds` when the
string's header or its capacity lies outside the data region,
`Trap::InvalidCharWidth` when the header's `char_width` is not 1 or 2, and
`Trap::EncodingMismatch` when it differs from the value's.

**REQ-VA-vm-011** A value with more code units than the header's `max_length`
returns the new `Trap::StringCapacityExceeded`. It is a V9xxx code: the check in
§1.4 comes first, so reaching this one is a defect in the caller.

**REQ-VA-vm-012** On success `write_string` copies the value's bytes after the
header and sets `cur_length`. It leaves `max_length`, `char_width`, the
variable's slot and every other byte of the data region unchanged.

**REQ-VA-vm-013** A `write_string` that returns an error changes nothing.

The method lives in a new module of `ironplc-vm`, not in `vm.rs`, which is
already past the 1000-line limit. A mutable `data_region_mut()` was rejected:
it would let any embedder break the header invariants, after which string
operations read the bytes of neighbouring variables.

### 3.3 One encoding of storage

How a value sits in storage is decided in one place, shared by the VM, the
renderer and this API:

- **The slot.** `Slot` moves from `ironplc-vm` to `ironplc-container` (no_std),
  and `ironplc-vm` re-exports it unchanged. The codec encodes and decodes slots
  through it, as the VM does.

  **REQ-VA-container-016** A `REAL` fills its slot as every value of 32 bits
  does: its bits in the low half, extended by their sign, so the slot of a
  `REAL` is the slot of the `DINT` with the same bits. It used to leave the
  high half zero, so a negative `REAL` read as a `DINT` through a reference and
  widened to `LINT` came out positive.
- **The string header.** `container/src/string_layout.rs`, already the single
  definition of the layout, gains the function that reads a string's header and
  content from a data region. The renderer's `read_string_value` and this API
  both use it.
- **The codec.** `ironplc-container`'s `debug_format` gains `Value`,
  `ValueType` and the decoding and encoding of each type of §1.2.
  `VariableRenderer` decodes a slot through the codec and then formats the
  result, so the rendered text and the value read cannot disagree about what a
  slot holds. `ironplc-vm-variables` re-exports `Value` and `ValueType`.
  An enumeration is decoded and encoded through the members and values its
  type's `ENUM_DEF` and `ENUM_VALUE` entries record, which its `ValueType`
  does not carry. The calendar types are decoded and encoded with the `time`
  crate, which `ironplc-container` depends on under its `std` feature, the
  feature the codec already needs.

## 4. Example: the conformance harness

What the harness calls today to write an `INT` input and read a `STRING`
output:

```rust
let speed = debug.program_variable("speed").unwrap();
let raw = (-5i64) as u64;                         // its own copy of the slot encoding
running.write_variable_raw(speed.var_index, raw)?;

let label = debug.program_variable("label").unwrap();
let layout = debug.string_layouts.iter()
    .find(|l| l.var_index == label.var_index).unwrap();
// then it parses [max_length][cur_length][char_width] out of running.data_region()
```

What it calls with this design:

```rust
let vars  = Variables::new(&container)?;
let speed = vars.find("speed")?;      // INT input
let cmd   = vars.find("cmd")?;        // STRING[10] input
let state = vars.find("state")?;      // BOOL output
let label = vars.find("label")?;      // WSTRING output

speed.write(&mut running, &Value::Int(-5))?;
cmd.write(&mut running, &Value::String("START".into()))?;

running.run_round(cycle * period_ms * 1000, &mut clock)?;

assert_eq!(state.read(&running)?, Value::Bool(true));
let label_now = label.read(&running)?;          // Value::String(..)

// A value too long for STRING[10] is refused and nothing is stored:
// Err(AccessError::TooLong { variable: "cmd".into(), capacity: 10, length: 15 })
cmd.write(&mut running, &Value::String("START_THE_MOTOR".into()));
```

Where the harness needs the declared type, as for its different `REAL` and
`LREAL` tolerances, it asks `value_type()`.

The harness no longer depends on slot encodings, data-region offsets, the
string header or the debug sub-tables. It still calls the VM's life cycle
directly (`Container::read_from`, `VmBuffers::from_container`, `Vm::load`,
`start`, `run_round` with its `Clock`, and `scan_count`). Turning trace text
into a `Value`, and a `Value` back into trace text, stays the suite's own
business.

## 5. Design decisions

- **One path for values.** The project maintainer decided on 2026-12-05 that
  every surface reads and writes values through this API (§2). Four decoders
  of slots already exist and disagree: MCP's returns `null` for strings. None
  of the surfaces that would write values exists yet, so consolidating now costs
  no rework.
- **Extension points recorded, not designed.** The surfaces that need them are
  not built, and designing for them now would be guessing what they will need
  (§2.1).
- **Timing stays with each surface.** The surfaces write at different times:
  before a scan, while paused, on every scan. An API that owned timing would
  need a mode for each.
- **Values, not raw string calls.** The first proposal added
  `write_string(data_offset, ..)` beside `write_variable_raw`. That would have
  kept the API uniform with today's, but it would also have added data-region
  offsets and string encodings to what a caller must know, which is the
  coupling this design removes.
- **An over-long string is refused, not cut.** The project maintainer decided
  this on 2026-12-04. A write from outside is not an assignment in the program.
  Cutting the value would hide a wrong input, for the same reason problem P4052
  refuses to substitute a character. The error reports the capacity.
- **Values by kind, not one variant per type.** A caller that parses text knows
  that it has an integer, not always which width the variable has. The range is
  checked against the declared type when writing.
- **Durations in nanoseconds.** The unit is independent of how a duration is
  stored (milliseconds for a `TIME`, nanoseconds for an `LTIME`), and an
  `i128` holds any `LTIME` in nanoseconds, signed or unsigned.
- **Calendar values as `time` crate types.** The project maintainer decided on
  2026-12-08 that the date and time-of-day types read and write as
  `time::Date`, `time::Time` and `time::PrimitiveDateTime`. The alternative was
  a count in a fixed unit, as a duration is, which would make every caller know
  the epoch and the unit. A `time::Date` ends at 9999-12-31, so a later
  `LDATE` is unrepresentable (REQ-VA-vm-variables-033). The project maintainer
  decided on 2026-12-10 that the renderer then shows the count of seconds its
  slot holds, as it shows the number of an enumeration value no member holds,
  rather than keeping a calendar of its own for these values.
- **Enumerations by member name.** The project maintainer decided on
  2026-12-08 that an enumeration reads and writes the name of a member, not the
  number its storage holds. With explicit member values that number is not the
  member's position, so a caller would need the type's member table to use it.
  A read gives the name in upper case, the form the debug section records; a
  write matches the name without regard to case, as IEC identifiers are
  matched.
- **The first of two members with the same value names it.** The project
  maintainer decided on 2026-12-10 that a value two members hold reads as the
  first declared (REQ-VA-vm-variables-025), which the renderer shows too. It had
  shown the last declared, by accident of how it built its lookup.
- **Constants refused.** This follows the contract that
  [Constant Variable Inference](constant-variable-inference.md) sets for any
  build that lets a variable change while the program runs.
- **A sub-table of its own for read-only variables.** The Variable Inspection
  Model revises `VarNameEntry`, and a reason field could join it there. A
  separate table keeps this design independent of when that work lands.
- **`#[non_exhaustive]` on `Value`, `ValueType`, `AccessError` and
  `ReadOnlyReason`**, so IronPLC can add types and reasons without breaking a
  compiled caller.
- **The debugger lists by function and renders through this API.** The project
  maintainer decided on 2026-12-26 that the debugger's variables view goes
  through this API, which gains the listing of a function's variables (§1.1.3)
  and the text of a handle (§1.7), rather than reading the debug section and
  calling the renderer itself.
- **Errors carry the variable's name.** The project maintainer decided on
  2026-12-08 that each variant of `AccessError` holds the name, and the
  declared type where it is the reason, as fields (§1.6). The alternatives were
  a struct holding the name beside a kind, which every caller would match
  through `kind()`, and errors that do not name the variable at all.
- **No surface writes an inferred constant.** The project maintainer decided on
  2026-12-05 that a global the compiler infers to be constant is not writable
  from MCP or any other surface. REQ-TOL-mcp-213 in [MCP Server](mcp-server.md)
  made such a global an input; it is amended (§6). A write to one could change
  a value the compiled program has already folded into its code.
- **Listing reports the section, not the address.** The project maintainer
  decided on 2026-12-12 that `Variable` reports the section a variable is
  declared in, which the debug section already records, and that recording
  direct addresses waits for the surface that needs them (§2.1), so the
  listing (§1.1.1) changes nothing in the container.
- **Program variables found within an instance, not by a qualified name.** The
  project maintainer decided on 2026-12-23 that OIP's manifest names a program
  variable `Instance.Variable`, that ironplcc maps each instance name to the
  instance's position in the task table, and that this API finds the variable
  among that instance's variables (§1.1.2), with no change to the container or
  to what any surface shows. Mapping `Line.Eye` to the bare name `Eye` instead
  would reach the wrong variable once two instances declare `Eye`
  ([issue 1613](https://github.com/ironplc/ironplc/issues/1613)), because
  `find` returns the first variable of a name. Recording instance names in the
  container waits for that issue.
- **An instance by its position in the task table, not its `instance_id`.**
  The VM loads and runs program instances by position, the debug section's
  TASK_NAME sub-table names a task by its position rather than its `task_id`,
  and a position names exactly one instance. Nothing checks that two entries
  hold different `instance_id`s, so a lookup by id would need a rule for two
  that hold the same one.
- **FMI writes through this API.** The project maintainer decided on
  2026-12-05 that FMI reads and writes values through this API. Phase 1 of the
  [FMI design](fmi-co-simulation-support.md) had proposed a typed setter on
  `VmRunning` for each integer and float width; those setters are not added.

## 6. Amendments to other documents

| Document | Section | Change |
|----------|---------|--------|
| [Bytecode Container Format](bytecode-container-format.md) | Debug section tag registry | Tag 11 `READ_ONLY_VAR` (§3.1) |
| [Variable Value Rendering](variable-value-rendering.md) | Ownership; calendar types; enumerations | The renderer decodes slots, the calendar types and enumerations among them, through the shared codec (§3.3); an `LDATE` or `LDT` after 9999-12-31 shows the count of seconds its slot holds; a value two members of an enumeration hold shows the first declared |
| [VM Runtime Error Codes](vm-error-codes.md) | V9xxx | `StringCapacityExceeded` |
| [Variable Inspection Model](variable-inspection-model.md) | §1.2 | When `VarNameEntry` is revised, `Variables` resolves strings from it instead of `STRING_LAYOUT`; callers see no change |
| [MCP Server](mcp-server.md) | `run` tool | Trace values come from this API; stimuli write through it when built; REQ-TOL-mcp-213: a global the compiler infers to be constant is not an input, and appears in `outputs` only |
| [FMI Co-Simulation Support](fmi-co-simulation-support.md) | Why the Architecture Fits; Implementation Phases | FMI reads and writes values through this API; no typed setters are added to `VmRunning` |
| [Debugger Support](debugger-support.md) | Variable forcing | `setVariable` and forcing write through this API when built |
