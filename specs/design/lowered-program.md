# Design: Lowered Program

status: proposed
date: 2026-10-01

## Overview

This design adds one stage between semantic analysis and code generation. The
stage, **lowering**, turns an analyzed `Library` into a **lowered program**: a
tree in which every decision the language makes has already been made and every
name already refers to the thing it names. A code generator (a **backend**)
consumes the lowered program and nothing else. The lowered program is written
in IronPLC's **intermediate representation (IR)**, which this design defines
(see [Names](#names)).

Two things motivate it.

The first is that the bytecode backend re-derives what analysis already
established. It looks variables up by name, matches standard function blocks
by spelling, re-checks argument counts, and asks the analyzer's overload
resolver the same question a second time. Each of those is a place where a
state the analyzer has ruled out is still representable, so each needs an error
path, and the project's rule that every enum and `Option` variant is handled
directly cannot be met without writing arms for states that cannot occur.

The second is that a backend emitting WebAssembly is planned, and one emitting
native code through LLVM is possible. Whatever the bytecode backend decides for
itself today, every other backend would have to decide again, and two
implementations of one decision can disagree. A program that
behaves differently on two targets is a safety defect in a PLC, which is what
[ADR-0005](../adrs/0005-safety-first-design-principle.md) exists to prevent.

The analyzer and lowering divide the work by one rule. A decision whose outcome
can make a program invalid is made by the analyzer and recorded in the analyzed
tree, because analysis is where problems are reported. Lowering makes the
remaining decisions, translates the recorded ones into a form a backend can
consume without checking, and never reports that a program is invalid.

The design builds on:

- **[ADR-0005](../adrs/0005-safety-first-design-principle.md)**: safety decides
  trade-offs. A decision made once and consumed twice is safer than a decision
  made twice.
- **[ADR-0001](../adrs/0001-bytecode-integer-arithmetic-type-strategy.md)**:
  two operation widths with explicit narrowing. The lowered program makes the
  narrowing an explicit node rather than something a backend remembers to emit.
- **[ADR-0013](../adrs/0013-expression-type-annotation-via-wrapper-struct.md)**
  and **[ADR-0055](../adrs/0055-concrete-type-ids-numbered-by-debug-tag.md)**:
  expressions carry a type by identity. Lowering is the last reader of that
  annotation.
- **[ADR-0048](../adrs/0048-semantic-rules-cannot-fail.md)**: a stage that only
  produces diagnostics accumulates them. Lowering reports every problem it
  finds in one run.
- **[ADR-0042](../adrs/0042-library-functions-over-compiler-intrinsics.md)**
  and **[ADR-0008](../adrs/0008-unified-builtin-opcode.md)**: the compiler's
  intrinsic surface is the IEC 61131-3 standard functions. The lowered program
  names each one by an enum, not by its spelling.
- **[Expression Type Resolution](expression-type-resolution.md)** and
  **[Arithmetic Operator Overloads](arithmetic-operator-overloads.md)**: where
  expression types and operator results are decided today.
- **[ADR-0056](../adrs/0056-analyzer-records-implicit-conversions-in-the-ast.md)**,
  **[Implicit Conversions](implicit-conversions.md)** and
  **[Comparison Operand Type](comparison-operand-type.md)**: the analyzer
  records implicit conversions, first those of a comparison and now most
  others, as `ExprKind::ImplicitConversion` nodes, and codegen compiles what
  is recorded.
  This design extends that arrangement to every decision that can make a
  program invalid; see [Relationship to ADR-0056](#relationship-to-adr-0056).

## Problem

All figures are from the non-test source of `compiler/codegen/src` at commit
`7001b4a` (about 15,000 lines, blank lines and comments included). Three
commits have changed that source since: `784ff7f` and `0a625a0`, which record
the conversions of a comparison in the analyzer (ADR-0056), and `a5bfad8`. The
figures are not re-taken, because they show the shape of the problem rather
than a target.

Prefactors toward this design have since changed part of what the figures
describe:

- Standard functions are dispatched on an enum that the analyzer attaches to
  their signatures, not on their names.
- `collect_positional_args` is defined once.
- `SavedFbScope` has given way to a `Scope` value.
- Analysis now reports every problem only codegen found. `rule_constant_range`
  reads each literal's recorded type rather than predicting it, so codegen
  raises no `ConstantOverflow`.
- Codegen takes a clean analysis, so no caller can skip the check (see
  [The Clean-Analysis Gate](#2-the-clean-analysis-gate)).
- The analyzer records most implicit conversions and the types of untyped
  literals (ADR-0056): those of operands, assigned values, the arguments of
  functions, methods and function block calls, loop bounds, and the results
  of calls and dereferences. It types a function of several inputs, such as
  `MAX`, and the bitwise operators by the type every input widens to, and
  records the conversion of a subscript, a shift count and a string
  position. Codegen compiles every expression at its own type and makes no
  conversion of its own. Codegen asks the overload resolver a second time only
  for an operand pair with a typed overload, such as time arithmetic.
- Bit and partial access, and assignments to most targets that occupy one
  slot, compile through one addressing path (`Place`).
- The analyzer resolves the execution model: which configuration is built,
  which program instance runs under which task, how each task is scheduled
  and which globals exist ([The Resolved Execution Model](execution-model.md)).
  It is plain data in `ironplc-ir`, and codegen builds the task table and
  globals from it without reading a configuration's declarations.
- The analyzer's `xform_resolve_initial_values` completes every initializer
  with the whole starting value of its declaration
  ([Initial Values Completed by the Analyzer](initial-values.md)). Codegen
  runs it on a copy of the library as the first step of `compile`, and stores
  each value as the completed initializer states it.

The rest of this section describes the problem as it was measured, because
that is what the design answers.

`codegen::compile` reads the analyzed `Library`. The `Library` is the same
tree the parser built, annotated in place by the analyzer. That one type
serves three consumers with incompatible needs:

| Consumer | Needs the tree to be |
|---|---|
| `plc2plc` | Faithful to the source. `Assignment::ref_bind` exists so the renderer can reproduce `REF=`. |
| Language server | Able to hold a broken program. Best-effort transforms leave a declaration they could not transform unchanged or as a placeholder. |
| Code generation | Total. Every node resolved, every type known. |

A type that can hold a broken program cannot also promise a resolved one, so
code generation checks at run time. What that costs:

| Symptom | Count | Example |
|---|---|---|
| Sites raising P9999 or P9998 | 145 | `Diagnostic::todo_with_span(func.name.span())` after an argument count check |
| `_ =>` match arms | 91 | Some are over integers, where Rust requires one |
| Probes of maps keyed by variable or POU name | 43 | `ctx.struct_vars.get(&root_name)` |
| Silent `unwrap_or(DEFAULT_OP_TYPE)` fallbacks | 14 | An unknown type compiles as a signed 32-bit integer |
| `collect_positional_args` calls, each followed by a count check | 26 | The analyzer has already enforced the count. The function itself is defined twice, identically, in `compile_call.rs` and `compile_string.rs` |
| Sites raising a user-facing problem code | 23 | 14 are `ConstantOverflow` |

The fallbacks fall into five kinds, and only the first is about missing types:

1. **Phase leftovers.** `Expr::expr_type` is an `Option`, `ExprKind::LateBound`
   is compiled as a variable read, `InitialValueAssignmentKind::LateResolvedType`
   is an internal error, and `Assignment` carries four `bool` flags of which two
   are documented as mutually exclusive.
2. **Name resolution.** `CompileContext` holds nine maps keyed by name
   (`variables`, `var_types`, `string_vars`, `fb_instances`, `array_vars`,
   `struct_vars`, `struct_array_vars`, `user_functions`, `user_fb_types`), and
   a set of names (`in_out_params`). A variable's kind is whichever map it is found in. `SavedFbScope` saves and
   restores seven of them around each function block body because bare names
   collide across scopes.
3. **Call resolution.** `compile_function_call` dispatches on the lower-case
   function name, and `lookup_builtin` matches the upper-case name again to
   pick a `func_id`.
4. **Typing decisions.** An untyped literal reaches codegen as
   `ExprType::Literal(ANY_INT)`, so an operation type is threaded top-down
   through `compile_expr`. Implicit conversions outside comparisons are chosen
   in `compile_arith.rs` and `compile_value_arg`.
5. **Shape cross products.** Assignment through bit access and partial access
   is eight functions (about 540 lines of `compile_expr.rs`), one per pair of
   access kind and base shape.

Three decisions are already implemented twice, once in the analyzer and once in
codegen, and kept in step by comments and tests:

- `rule_constant_range` pushes the expected type down to literals because
  that "is how the backend compiles them: one operation type covers both
  operands", so that it predicts what `compile_constant` will do.
- `compile_arith.rs` calls `resolve_arithmetic_overload` with
  `ctx.compiler_options`, a field documented as holding the same options the
  analyzer used.
- Standard function signatures live in the analyzer's `FunctionEnvironment`
  keyed by name; their codegen lives in `lookup_builtin` keyed by name.

A second backend would add a third copy of each. The operand type of a
comparison shows the way out: since ADR-0056 the analyzer records it on the
operands, and codegen compiles what is recorded (`compile_comparison.rs`).

Two further consequences:

- `compile` returns `Result<Container, Diagnostic>`, so a program with five
  unsupported constructs reports one per run.
- `ironplcc check` stops after analysis, so a problem found only during code
  generation is not reported by `check`.

## Design Goals

1. **One implementation of each language decision.** What a program means is
   decided once, upstream of every backend, and what each lowered operation
   does is specified once, for every backend.
2. **States that cannot occur cannot be written.** A backend's matches over
   the lowered program are exhaustive without wildcard arms, and none of the
   arms is an error path for a state analysis has ruled out.
3. **Target neutral.** Nothing in the lowered program names a slot, an offset,
   a size, an opcode or a function id of the bytecode VM.
4. **Small.** Each construct in the lowered program is a construct every
   backend must implement, so source constructs that can be expressed with
   others are.
5. **Problems are reported by analysis.** Every problem with the program as
   written is reported by analysis, where `check` and the language server show
   it beside every other problem. Lowering reports only what the compiler
   cannot generate yet and compiler defects.
6. **Analysis output can still hold a broken program.** The `Library` remains
   source faithful, apart from the decisions the analyzer records in it
   (ADR-0056), and remains able to hold a broken program.
7. **Deliverable in behaviour-preserving steps.** The existing end-to-end
   tests pass unchanged at every step.

## Scope

**In scope:** the lowered program's data model and the meaning of its
operations, the lowering stage, the division of decisions between the analyzer
and lowering, the gate between analysis and lowering, the contract a backend
works to, what becomes of the structures in `compiler/codegen` today, how
the result is tested, and what the lowered program must allow so that
sequential function charts and the graphical languages can be lowered later.

**Out of scope:**

- The WebAssembly and LLVM backends themselves. They are constraints on this
  design, not part of it.
- Compiling sequential function charts, ladder diagrams, function block
  diagrams and instruction lists. They are constraints too (see
  [Sequential and Graphical Languages](#11-sequential-and-graphical-languages)).
- Any change to the bytecode instruction set, the container format or the VM.
  Two such changes are needed to meet this design fully, and each is designed
  separately:
  - addressing function block fields in place
    ([issue 2120](https://github.com/ironplc/ironplc/issues/2120); see
    [Instance fields](#instance-fields));
  - sizing each temporary string buffer from the value it holds
    ([issue 2118](https://github.com/ironplc/ironplc/issues/2118); see
    [String capacity](#string-capacity)).
- Changing what an operation does. [Meaning of operations](#310-meaning-of-operations)
  starts from what the bytecode VM does today.
- Removing `Expr::expr_type` or `VarDecl::type_id` from the AST. The analyzer's
  rules read them.
- Any particular optimization pass. Where optimizations live, and what they
  may assume, is in scope (see [Optimization](#10-optimization)).
- A control-flow graph or any other non-tree form (see
  [Alternatives Considered](#alternatives-considered)).
- How IronPLC represents time. `TIME` counts milliseconds
  ([ADR-0021](../adrs/0021-time-32bit-ltime-64bit.md)), `LTIME` nanoseconds
  ([ADR-0087](../adrs/0087-ltime-counts-nanoseconds-and-its-sign-is-a-behavior-policy.md)), and the VM's clock
  counts microseconds; that representation will change, and this design uses
  it as it stands (see [Scalar expressions](#35-scalar-expressions)).
- Operation widths other than those of
  [ADR-0001](../adrs/0001-bytecode-integer-arithmetic-type-strategy.md) (see
  [Value classes](#33-value-classes)).
- Pointer arithmetic, which lowering reports as P9999, and sizes that follow a
  backend's layout rather than the language's storage widths.
- Checking a backend's limits in a pass of their own before emission. A
  backend reports what its target cannot do as it emits
  (REQ-LOW-codegen-113).
- Debug information beyond what the bytecode debug section holds today, such
  as stepping through expressions. A debugger shows what a backend allocated,
  so a variable an optimization removed does not appear.
- Running lowering in the language server. It reports what analysis reports,
  as it does today.
- Declarative initial values and warm restart. `init` stays a list of
  statements; both are revisited with support for `RETAIN` variables.
- Tasks that preempt each other (see
  [Meaning of operations](#310-meaning-of-operations)).
- Showing the power flow of a ladder diagram, or the value on each wire of a
  function block diagram, while the program runs.
- Reporting an error in `ENO` rather than trapping (see
  [EN and ENO](#en-and-eno)).
- How the bytecode VM dispatches a call through an interface, which
  [pull request 1870](https://github.com/ironplc/ironplc/pull/1870) designs, and
  `__QUERYINTERFACE` and `__QUERYPOINTER`.

---

## 1. Position in the Pipeline

```
parse ──▶ analyze ──────────▶ gate ──▶ lower ──────────────┬──▶ bytecode backend:  layout ──▶ emit
          resolve, check,     clean    translate, desugar, ├──▶ WebAssembly backend (planned)
          decide and record   only     allocate ids        └──▶ LLVM backend (possible)
          (ADR-0056)                   └── `check` ends here
```

Lowering is two new crates:

- **`ironplc-ir`** is the IR: its data model, the
  constructors that check it ([Invariants by construction](#39-invariants-by-construction)),
  the `Intrinsic` enum, and the expansions a backend may call instead of
  implementing a node (REQ-LOW-ir-068). It depends only on `ironplc-dsl`, for
  ids, source spans and diagnostics, and re-exports what a backend needs from
  it: `SourceSpan`, `FileId`, `Label` and `Diagnostic`; `Id` and `Located`,
  for the names the program keeps; and `LineColumn`, for a debug line map.
  A backend names them
  through `ironplc-ir`, so it needs no dependency on `ironplc-dsl`
  (REQ-LOW-codegen-002).
- **`ironplc-lowering`** is the pass that builds a lowered program, a program
  in the IR, from a clean analysis.

| Crate | Depends on |
|---|---|
| `ironplc-ir` | `ironplc-dsl` |
| `ironplc-analyzer` | `ironplc-dsl`, and its dependencies today |
| `ironplc-lowering` | `ironplc-dsl`, `ironplc-analyzer`, `ironplc-ir` |
| A backend | `ironplc-ir` |

The analyzer and the IR each name a built-in function with an enum of their
own, and neither crate depends on the other:

- **The analyzer's `BuiltinFunction`** says which function a call resolved to:
  `SQRT`, `CONCAT`, `INT_TO_REAL`. Each built-in function signature carries one
  (REQ-LOW-analyzer-070).
- **The IR's `Intrinsic`** says which operation at which operand types:
  `SqrtF32` or `SqrtF64` (REQ-LOW-ir-145).

The analyzer knows a call's function as soon as it resolves the call, but the
operand types only once it has recorded them. Lowering reads both, so it maps
each call to its `Intrinsic` (REQ-LOW-lowering-147). The cost is one
exhaustive match in lowering. In exchange, the analyzer does not depend on the
IR, and its dispatch does not change when an operation gains an operand type.
No stage after the analyzer matches a function's name.

Rust lets a crate name only its direct dependencies. A backend whose manifest
lists `ironplc-ir` alone cannot reach `SemanticContext`,
`TypeEnvironment`, any resolver or the AST, however convenient that would be
at a given call site, and does not compile the analyzer at all. The lowered
program carries its own type table (see
[Program, POUs and variables](#32-program-pous-and-variables)), so a backend
needs nothing more.

`ironplc-ir` holds the execution model (see
[The Resolved Execution Model](execution-model.md)), which lowering builds
([ADR-0065](../adrs/0065-the-analyzer-builds-the-execution-model-until-lowering-exists.md)
records that the analyzer built it until lowering existed). Until lowering
generates the standard function blocks, the analyzer depends on `ironplc-ir`
too, contrary to the table above, for the identity of a standard function
block that the lowered program names (REQ-LOW-ir-203).

**REQ-LOW-lowering-001** The lowering entry point takes a clean analysis (see
[The Clean-Analysis Gate](#2-the-clean-analysis-gate)) and returns either a
lowered program or a non-empty list of diagnostics.

**REQ-LOW-codegen-002** `ironplc-codegen` has no dependency on
`ironplc-analyzer`, `ironplc-parser`, `ironplc-lowering` or `ironplc-dsl`
outside `[dev-dependencies]`.

**REQ-LOW-codegen-003** The public entry point of `ironplc-codegen` takes a
lowered program.

**REQ-LOW-project-004** `ironplc_project` runs lowering as part of what
`ironplcc check` reports, so a construct the compiler cannot generate yet, in
a POU reachable from a program instance, is reported without generating code.

**REQ-LOW-project-005** `ironplc_project::compile` passes the lowered program
that `check` produced to the backend; it does not lower a second time.

A backend still emits debug information. Everything the bytecode debug section
holds today ([Debug Info in the IPLC Container](debug-info-in-iplc-container.md))
comes from the lowered program and from the source text, which the backend
reads through `SourceLookup` by the file id of a span, as it does now. No
backend reads the AST to build it.

**REQ-LOW-lowering-006** Every variable of the lowered program carries its
source name, its owning POU, its section, its type and the span of its
declaration; every field of a structure, function block or program type carries
its name, its section where it has one and the span of its declaration, or for
a synthesized field the span of the element it was synthesized for;
every POU carries its source name and span; and the type table carries each
type's declared name and each enumeration's value names. Those, with statement
spans, are what the variable name, function name, line map and enumeration
tables of the debug section are built from. String layouts are the backend's
own layout.

**REQ-LOW-codegen-007** The debug section the bytecode backend builds from the
lowered program names every variable, field and POU of the lowered program,
maps the span of every statement to the instructions emitted for it, and lists
every source file, string layout and enumeration definition the program uses.

A debugger shows what the backend allocated. An optimization that removes a
variable removes it from the lowered program a backend receives, or from the
backend's own output, and the debugger does not show it.

The instructions themselves change during this work (see
[Backend Contract](#7-backend-contract)), so the line map is checked by what it
covers, not compared byte for byte with the one built from the `Library`.

## 2. The Clean-Analysis Gate

Lowering runs behind the gate. A clean analysis,
`ironplc_analyzer::CleanAnalysis`, borrows the `Library` and the
`SemanticContext` and can be constructed only when the context holds no
diagnostics. `ironplc_lowering::lower` takes one, so a caller cannot forget
the check, and `ironplc_codegen::compile` takes the lowered program it gives.
Every caller builds one: `ironplc_project`'s analysis, which `check`,
`compile`, the MCP server and the playground share, `lsp_runner.rs`, the
benchmarks, and the tests of codegen and of the VM command line.

```rust
pub struct CleanAnalysis<'a> {
    library: &'a Library,
    context: &'a SemanticContext,
}

impl<'a> CleanAnalysis<'a> {
    // The error is the context's diagnostics.
    pub fn new(library: &'a Library, context: &'a SemanticContext)
        -> Result<Self, &'a [Diagnostic]>;
    pub fn library(&self) -> &'a Library;
    pub fn context(&self) -> &'a SemanticContext;
}
```

Lowering resolves the execution model from the library the clean analysis
holds, with the declaration behind each of the model's ids (see
[Where the model is built](execution-model.md#where-the-model-is-built)), so
the model a backend reads is always that library's.

**REQ-LOW-analyzer-010** Constructing a clean analysis from a
`SemanticContext` that holds any diagnostic fails.

**REQ-LOW-lowering-011** Lowering has no entry point that accepts a `Library`
without a clean analysis.

`CleanAnalysis` meets REQ-LOW-analyzer-010 today.

The gate guards against a mistake, not an adversary. It stops a caller from
forgetting the check; it does not prove that the `SemanticContext` describes
the `Library`, or that the semantic rules ran. A context built by
`SemanticContextBuilder`, or returned by `stages::resolve_types`, has been
through no rule, so it holds no diagnostics and the gate accepts it. A caller
can also pair a context with a library it was not built from. The
documentation of `CleanAnalysis` says both.

So lowering does not trust the gate further than it reaches. Behind it, a
state analysis rules out is a compiler defect, and lowering reports it as
P9998 from one place. It is never a user-facing problem, never a silent
default and never a panic, which is what keeps a hand-built or mismatched
context from crashing the compiler. Codegen keeps defensive error
paths of its own: a state the lowered program rules out is a P9998 there
too.

Which states analysis rules out is established case by case, not assumed.
Some of what codegen handles is reached by programs analysis accepts. The
analyzer does not record the conversion of a value stored in a directly
represented variable yet (`%QW0 := w`,
[Implicit Conversions](implicit-conversions.md)), so such an assignment
reaches codegen with no conversion. A path like that does not become a P9998
in lowering. The analyzer first either rejects the program or records a
decision for it, as it does for a function block output stored by a call:
it records the value the output stores, converted to its target's type, and
rejects an output its target cannot hold
([issue 2125](https://github.com/ironplc/ironplc/issues/2125)).

## 3. The Lowered Program

The Rust in this section shows shape. Field lists are indicative; the
invariants stated as requirements are the specification.

### 3.1 Identity

Everything is referred to by an id allocated during lowering, never by name.

| Id | Names | Replaces |
|---|---|---|
| `VarId` | One variable that is not a field: a global (including each program instance), a parameter, local or result of a function or method, a `VAR_TEMP` of any body, the instance parameter of a body, or a compiler-provided temporary | `Id` looked up in `CompileContext::variables` and six sibling maps |
| `PouId` | A program, function, function block or method | The lower-case key of `user_functions`, the upper-case key of `user_fb_types` |
| `FieldIdx` | A field of a structure, function block or program, by position. Every variable a function block or program declares, other than `VAR_TEMP` and `VAR_EXTERNAL`, is a field of its instance, and so is every field lowering synthesizes for it (see [Synthesized state](#synthesized-state)) | The lower-case field name in `field_index` and `field_indices` |
| `LoopId` | One `Loop` or `For` | The top of the `loop_labels` stack |
| `TypeId` | A type of the lowered program's type table | The analyzer's `TypeId` (ADR-0055), which lowering maps to one of its own |

Each id is a type of its own, a newtype over an integer such as
`struct VarId(u32)`, and not a type alias. An alias such as `type VarId = u32`
would let a `PouId` be passed where a `VarId` is expected, and the compiler
would accept it; that mix-up is what separate ids exist to prevent.

The lowered program numbers its types itself rather than reusing the
analyzer's `TypeId`. Two types it needs have no analyzer id: the type of a
program's instance, and the non-null reference type of a body's instance
parameter. A backend therefore never sees an analyzer id, which also keeps
it from needing one (REQ-LOW-codegen-002).

**REQ-LOW-ir-019** `VarId`, `PouId`, `FieldIdx`, `LoopId` and `TypeId` are
distinct types, so a value of one cannot be used where another is expected.

**REQ-LOW-lowering-020** Two variables with the same name in different scopes
have different `VarId`s.

**REQ-LOW-lowering-021** No node of the lowered program holds an `Id` or a
string that a backend must resolve; names appear only on the declarations of
variables, POUs, fields and types, for debug information and diagnostics.

**REQ-LOW-lowering-022** A `VAR_EXTERNAL` declaration has no variable of its
own: every access through it names the `VarId` of the global it refers to.

**REQ-LOW-lowering-227** A `VAR_STAT` declaration is one variable with
`Owner::Global` and `Section::Global`, named as its execution model global
(REQ-EM-lowering-044): every body that names it, its own POU's or a method of
its function block, names that `VarId`, and no frame or instance holds it.

**REQ-LOW-lowering-231** A variable of a named global variable list is one
variable with `Owner::Global` and `Section::Global`, named as its execution
model global (REQ-EM-lowering-055): every body that names it through the
list's name names that `VarId`, and it starts with its declared initial
value.

### 3.2 Program, POUs and variables

```rust
pub struct Program {
    pub types: TypeTable,              // TypeId -> TypeEntry (below)
    pub variables: Vec<Variable>,      // indexed by VarId
    pub pous: Vec<Pou>,                // indexed by PouId
    pub init: Vec<Stmt>,               // initial values of every global and instance, run once
    pub execution: ExecutionModel,     // resources, tasks and program instances (execution-model.md)
    pub bindings: ExecutionBindings,   // what each id of the model is in this program
}

pub struct Variable {
    pub name: Id,
    pub owner: Owner,                  // Global or Pou(PouId)
    pub section: Section,              // Global, Input, Output, InOut, Local, Temporary, Instance
    pub ty: TypeId,
    pub location: Option<DirectAddress>, // `AT %IX0.1`
    pub retention: Retention,          // None, Retain, NonRetain or Persistent
    pub constant: bool,                // CONSTANT, declared or inferred
    pub span: SourceSpan,
}

pub struct Pou {
    pub name: Id,
    pub kind: PouKind,                 // Program, Function, FunctionBlock, Method { of: PouId }
    pub instance: Option<VarId>,       // the instance parameter of a program, function block or method
    pub parameters: Vec<VarId>,        // functions and methods: the result parameter, if any, then the declared ones
    pub result: Option<VarId>,         // the function's or method's result variable (see §3.8)
    pub locals: Vec<VarId>,            // locals of a function or method, and VAR_TEMP of any body
    pub body: Vec<Stmt>,
    pub span: SourceSpan,
}

pub struct TypeEntry { pub name: Option<Id>, pub kind: TypeKind }

pub enum TypeKind {
    Bool,
    Integer { bits: u8, signed: bool },
    BitString { bits: u8 },
    Real { bits: u8 },
    Temporal { kind: TemporalKind, bits: u8 },
    Enumeration { underlying: TypeId, values: Vec<(Id, i32)> }, // each value's ordinal
    Subrange { base: TypeId, min: i128, max: i128 },
    String(StringShape),
    Array { element: TypeId, dimensions: Vec<(i32, i32)> },
    Structure { fields: Vec<Field> },
    FunctionBlock { fields: Vec<Field>, body: PouId },
    Program { fields: Vec<Field>, body: PouId },
    Reference { target: TypeId, nullability: Nullability }, // Nullable or NonNull (see §3.4)
    Interface,                         // a value referring to an instance of any implementer (see §3.8)
}

pub struct Field {
    pub name: Id,
    pub section: Option<Section>,      // Internal for a synthesized field
    pub ty: TypeId,
    pub location: Option<DirectAddress>, // a program's `x AT %IX0.1`
    pub retention: Retention,
    pub constant: bool,
    pub span: SourceSpan,
}
```

What runs and when is the execution model that `ironplc-ir` already holds
([The Resolved Execution Model](execution-model.md)). The lowered program
holds it unchanged rather than repeating it, and binds each of its entries to
the program's own: each `ProgramId` to the `PouId` of the program's body,
each `GlobalId` to the `VarId` of the global, and each program instance to
the `VarId` of the global that holds it. A backend reads what runs from the
model and where it lives from the bindings.

**REQ-LOW-ir-029** A lowered program is finished only when every POU has its
parts and its body, but one that stands for a standard function block
(REQ-LOW-ir-203), every function and method its signature, every global of
the execution model is bound to a global variable, and every instance of a
program type is bound to a global variable of that program's type.

**REQ-LOW-ir-203** Until lowering generates the standard function blocks, a
POU that stands for one names the standard function block it is, and has no
parts or body; no other POU names one.

A program, like a function block, has an instance: the global that a program
configuration declares holds it, and the program's variables are the fields of
its type. A program, function block or method body reaches its own instance
through its instance parameter (see [Places](#34-places)). A method's instance
parameter is also its first parameter (see
[Callees, arguments and intrinsics](#38-callees-arguments-and-intrinsics)).

The fields of a program's or function block's type are the variables it
declares, whatever their types, so a block's type is the same whether its body
is lowered or an instance of it is a field of another. A function block's
fields, of a block the library declares and of a standard block alike, are the
ones the analyzer's type environment records for it
(`TypeEnvironment::block_fields`); a standard block also has the ones lowering
synthesizes (see [Synthesized state](#synthesized-state)). A block that
`EXTENDS` another has the fields it inherits as well, first.

**REQ-LOW-lowering-170** The type of a program, or of a function block the
library declares, has one field for each variable it declares other than a
`VAR_TEMP` or a `VAR_EXTERNAL`, in the order it declares them. The type of a
function block that `EXTENDS` another begins with the fields of the base's
type, then has its own, and a body reaches an inherited field as a field of
its instance. A program's
access paths (`VAR_ACCESS`) and its located variables with no name, which no
statement names, are no fields, nor are the global variables a PLCopen XML
program declares in its interface (`<globalVars>`), which are global
variables.

A function block type may record its *base*, the function block type it
extends. It then begins with the base's fields, of the same names, sections
and types, so field `i` of the base is field `i` of the block. A body that
reaches field `i` of its instance parameter reaches the same field whichever
of the two its instance is, and a reference to an instance of the block
passes for a reference to an instance of its base (REQ-LOW-ir-173), with
nothing converted. A backend lays a block's fields out so that its base's
come first, laid out as the base's are.

Lowering records as a block's base the block it `EXTENDS`, and gives the
block the fields of the base's lowered type, then its own, so the fields it
inherits run from the root of its `EXTENDS` chain down, as the type
environment's `instance_fields` lists them. A block whose base is not lowered
is not lowered either, since it holds the base's fields.

**REQ-LOW-ir-176** A function block type that records a base begins with the
base's fields, of the same names, sections and types, and the type table
refuses one that does not.

A type's parts are in the table before it is, with one exception: a function
block can refer to itself through a reference field, the usual linked list
(`next : REF_TO Node` in `Node`). Such a type is declared before it is
defined: the table gives it its id first, a reference to it can then be
added, and the type is defined with its fields at that id.

**REQ-LOW-lowering-195** Lowering declares a function block type when a
reference reaches it again while its fields are being lowered, directly or
through other types, and defines it at that id once they are. It declares a
function block type the same way when a reference reaches it while a block
it extends is being lowered, as `other : REF_TO Derived` in `Base` reaches
`Derived`, whose fields begin with those of `Base`, and defines it once that
block is. A type that reaches itself in any other way is not lowered yet.

**REQ-LOW-ir-194** Only a reference refers to a type that is declared and not
defined; every other part of a type is a type the table defines. A declared
type is defined once, with an entry the table would add. One that is never
defined has no entry, so nothing finds its kind or fields.

The type table describes types as the language defines them. The width of an
`INT` is part of the language; where a field sits in memory, how many slots a
value takes and how wide a reference is are each backend's layout. Today's
`SemanticType` carries one piece of layout: `slot_count` sizes strings with
the container's `string_region_size`. Lowering builds its table from
`SemanticType` and does not carry it.

An enumeration's values carry the ordinals the analyzer decided for them
(`EnumerationMembers`): an explicit value (`GREEN := 5`), or one more than the
value before. An enumerated value lowers to its ordinal as a `Const`, and so
does a `CASE` label naming one. Every enumeration operates as a `DINT`, and
analysis reports an ordinal outside its range (P2044, REQ-EN-codegen-084), so
each ordinal fits one; lowering reports one that does not as P9998.

An enumeration's entry also names its underlying type: the integer or bit
string type its declaration names for its values (`(A, B) WORD`, behind
`--allow-enum-base-type`), or `INT` when it names none, as in CODESYS and
TwinCAT. It is part of the language rather than a layout: it gives `SIZEOF`
its size (REQ-LOW-lowering-103), and changes neither how a backend stores an
enumeration nor how it operates on one.

**REQ-LOW-ir-192** An enumeration's entry names its underlying type, an
integer or bit string type in the table.

**REQ-LOW-lowering-190** An enumeration's underlying type is the type its
declaration names, or `INT` when it names none.

**REQ-LOW-lowering-027** The type table holds no size, offset or slot count,
and refers to the type of every field, element, enumeration, subrange and
reference target by its `TypeId`.

A variable's location and retention are part of the language, not of a
layout: `x AT %IX0.1 : BOOL` says where its value comes from, and `RETAIN`
says that it survives a warm restart. Neither has an effect on the bytecode VM
today. A named located variable is an ordinary slot, a directly represented
variable in an expression is P9999, and `RETAIN` and `PERSISTENT` are parsed
and ignored. A native backend that drives real I/O, or keeps retained variables
in non-volatile memory, needs both, so the lowered program carries them rather
than dropping them a stage earlier.

A program's and a function block's variables are fields of its instance (see
[Program, POUs and variables](#32-program-pous-and-variables)), so a field
carries its location and retention as a variable does. A program's located
variable, and a block's `RETAIN` variable, are fields.

**REQ-LOW-lowering-023** A variable or field declared with a direct address
carries that address.

**REQ-LOW-lowering-024** A variable or field carries the retention qualifier
of its declaration (`RETAIN`, `NON_RETAIN` or `PERSISTENT`), or none if its
declaration has none. `RETAIN PERSISTENT` (in either order) carries
`PERSISTENT`, the retention CODESYS documents the combination as having.

A variable or field also carries whether it is `CONSTANT`. Lowering takes it
after [Constant Variable Inference](constant-variable-inference.md) has run,
so a variable the analyzer infers to be constant, because the program never
writes it, is `CONSTANT` as one declared so is. Code generation may rely on
such a variable keeping its value, so a backend must not let anything outside
the program change it
([Value-Level Variable Access](vm-variable-access.md) §1.5).

**REQ-LOW-lowering-214** A variable or field is `CONSTANT` when its declaration
is, or when the analyzer inferred it to be (REQ-CVI-analyzer-001,
REQ-CVI-analyzer-030); otherwise it is not. A `VAR_INPUT CONSTANT` is not: its
caller sets it ([Constant inputs](constant-variable-inference.md#constant-inputs)).

Initial values are statements because that is how the bytecode VM applies
them: an init function runs once (ADR-0045), and a function re-initializes its
locals in a prologue (ADR-0024). Another backend may prefer to place constant
initial values in a data image, as a WebAssembly data segment would. Statements
do not prevent that: a backend can evaluate an `init` whose values are all
constants at compile time. `init` stays a list of statements. Whether it
should become declarative (a value per place), and how a warm restart that
keeps `RETAIN` variables is expressed, are revisited with support for
`RETAIN` variables (see [Scope](#scope)).

Lowering takes each starting value from a completed initializer. The
analyzer's `xform_resolve_initial_values` completes each declaration's initializer with
its whole starting value: every field and element listed, every scalar a
literal of the type it is stored as
([Initial Values Completed by the Analyzer](initial-values.md)). Lowering runs
it on a copy of the library, as codegen does today, and translates each
completed initializer into statements.

The initial values of an instance's fields are written where the instance is
declared, as statements through the place that holds it, so an instance's own
initializer (`t : MyFb := (x := 7)`) needs no further mechanism. The locals of
a function or method, and the `VAR_TEMP` of any body, are re-initialized by
statements at the head of the body.

**REQ-LOW-lowering-194** `init` stores the completed initializer of every
declared global, in the execution model's order, and then of every field of
every program instance, in declaration order, through the place that holds
it: a scalar with `Assign`, a string with `AssignStr`, and an array, a
structure or a function block instance element by element and field by field.

`init` stores every value, one that leaves its storage cleared included.
Whether a store can be left out because the backend's storage starts cleared
is the backend's to say.

A member initializer that is an expression (`f : Fb := (k := x + 1)`) is
stored as an assignment of it would be. The program's variables it names are
reached through the program instance, as `init` runs in no body and so has
no instance parameter.

`init` holds values only. A backend sets up its own storage before the
statements of `init` run, such as a string's header or the data-region offset
an aggregate's slot holds: that setup is layout, not part of `init`.

**REQ-LOW-codegen-200** The bytecode backend's `init` function sets up the
storage its layout gives each global and each field of the program instance,
in declaration order (a string's header, the data-region offset the slot of
an aggregate or an instance holds, and the offset of each instance an
instance's fields hold), each followed by the statements of `init` that store
into it, and stores nothing else. It leaves out a store that leaves its
storage cleared, and a store into a global its layout keeps no storage for
(REQ-EM-codegen-007). A starting value lowering does not express yet, or a
store the backend does not emit yet, is not supported yet (P9999).

**REQ-LOW-lowering-238** The body of a function or method begins with the
stores of the completed initializer of each of its declarations the analyzer
flags as starting again on every call (`VarDecl::reset_on_call`: its `VAR`,
`VAR_TEMP` and `VAR_OUTPUT`), in declaration order, and then of its result.

**REQ-LOW-lowering-201** The body of a program or function block begins with
the stores of the completed initializer of each of its `VAR_TEMP`, which the
analyzer flags as starting again on every call, in declaration order. A
program is called once each scan.

The statements at the head of a body hold values only, as `init` does. A
backend sets up the storage it gives each variable on every call, such as a
string's header, before them.

**REQ-LOW-codegen-202** The bytecode backend's prologue of a body sets up,
for each declaration that starts again on every call, in declaration order,
and then for a function's or method's result, the storage its layout gives it
on every call (a string's header, and a structure's or an array's data-region
offset and the headers of the strings it holds), each followed by the
statements at the head of the body that store into it, and clears the result
slot of a method that returns nothing. Before them, it copies each structure
or array `VAR_INPUT` of a function or method in from the argument the call
passes (REQ-LOW-codegen-206). It leaves out an empty string stored into a whole string
variable, which its header has just emptied. A structure, an array or an
instance of the body's own that its layout keeps no storage for there
(REQ-LOW-codegen-165) has its slot cleared in place of the stores into its
fields or elements. A function block instance that starts again on every
call, one a function or method declares in `VAR` or `VAR_TEMP` or a function
block or program declares in `VAR_TEMP`, starts each call in its initial
state, as an instance starts when the program is loaded: the prologue zeroes
its fields and those of the instances they hold, which clears a standard
block's hidden state with them, stores the offsets of the instances, strings,
structures and arrays its fields hold again, then stores each starting value
but one that leaves storage cleared. It stores each at the data offset the
instance's static run gives the place: a field of the instance or of an
instance it holds, to any depth, and a field or an element, at constant
subscripts, of a structure or array field of one. When the run is a whole
number of slots, the zeroing and the constant starting values are instead
one copy of a template of that initial state, after which the offsets are
stored again
([ADR-0076](../adrs/0076-a-restarting-instance-is-copied-from-a-template.md)).
One whose layout keeps no
storage for it is not supported yet (P9999), since clearing its slot would
leave its fields as the last call left them. A starting value lowering does
not express yet, or a store the backend does not emit yet, is not supported
yet (P9999).

**REQ-LOW-codegen-206** The bytecode backend gives each structure or array
`VAR_INPUT`, `VAR` and `VAR_TEMP` of a function or method, and each
structure or array `VAR_TEMP` of a function block, a run of the data region
of its own. It gives each function block instance `VAR` and `VAR_TEMP` of a
function or method, and each function block instance `VAR_TEMP` of a function
block, a run of its own too, which holds the instance's fields and the runs of
what they hold. Each run is static as the slots of the body's frame are
([ADR-0046](../adrs/0046-flat-variable-table-for-function-calls.md),
[ADR-0068](../adrs/0068-a-bodys-structures-and-arrays-have-static-storage.md)).
Its fields and elements are read and written there. A call passes the data
offset of a structure or array input's argument in the input's slot, and the
prologue copies the argument into the input's own run, so a store into the
input leaves the caller's variable as it was.

**REQ-LOW-lowering-025** The lowered program contains only POUs reachable from
a program instance or from the type of a global, matching what
`SemanticContext::reachable` gives codegen today. The globals are those of a
top-level `VAR_GLOBAL`, a named global variable list, a configuration and a
resource; for an array or a reference spelled in place, the type is its
element's or the one it refers to.

Every global has its variable (REQ-LOW-lowering-193), so a function block
whose only instance is a global, or that a global points to, is used as
surely as one a program declares an instance of, and its body is lowered.

An unreachable POU is never lowered. Analysis still checks every POU, so
`check` reports a problem in an unreachable POU as it does today. It does not
report a construct the compiler cannot generate yet there, because that POU
is never generated. A library with no program instance therefore lowers
nothing. A library with a `PROGRAM` but no `CONFIGURATION` has instances: the
execution model gives it an implicit configuration whose instances make its
programs reachable.

**REQ-LOW-lowering-193** Every declaration of every reachable POU, and every
global of the execution model, has its variable or field in the lowered
program, whether or not a statement names it, in declaration order within its
POU.

Lowering declares them all before it lowers any statement, so a statement
that names one reaches the variable already declared.

**REQ-LOW-lowering-197** The lowered program gives, for each body, what each
of its declarations declares, in the order the body declares them: a field
of its instance, a variable of its own, or the global a `VAR_EXTERNAL`
names. It gives the variable that holds each function's and method's result,
and tells a variable a declaration declares from a temporary lowering makes.

A backend lays out its storage from them in the order the source declares
it, which neither the type of an instance nor the variable table records
across a body's fields and variables.

**REQ-LOW-lowering-026** Every variable's `ty` is present in the type table.

A function's result is a variable, as in the source, where the result is
assigned through the function's name. `Return` carries no value.

#### Synthesized state

Some state an instance keeps from one round to the next is declared by no one:

- **Standard function blocks.** The bytecode VM's TON keeps the time it started
  and whether it is running in fields 4 and 5 of its instance
  (`vm/src/intrinsic.rs`), which the analyzer's TON does not declare.
- **Sequential function charts.** A chart keeps the activity and elapsed time
  of each step, and the state of each action's control.
- **Ladder diagrams.** A rung keeps the previous value of each edge contact.
- **Function block diagrams.** A network keeps the value on each feedback path.

Each of these is a field of the instance, because it persists across rounds,
which a compiler-provided temporary (a `VarId` of one body) does not. Lowering
synthesizes these fields. A synthesized field has section `Internal`, as the
analyzer already declares the hidden `M` of `R_TRIG`, and a name a debugger can
show: the activity of step `S1` is the field `S1.X`, which is what a debugger
of a chart most needs to show.

**REQ-LOW-lowering-028** A synthesized field has section `Internal`, a name
unique within its type, and the span of the source element it was synthesized
for.

#### Edge inputs

A `BOOL` input of a function block or program declared `R_EDGE` (or
`F_EDGE`) reads, in the body that declares it, as the `Q` of an `R_TRIG` (or
`F_TRIG`) instance whose `CLK` is the value the input holds for the call.
IEC 61131-3 gives the qualifier the meaning of the block written with that
trigger, so lowering writes it: the trigger is the standard block of
REQ-LOW-lowering-077, called as any other call of it is, and an edge input
therefore detects edges exactly as `R_TRIG` and `F_TRIG` do, including the
first execution of `F_TRIG` the behaviour policy selects.

**REQ-LOW-lowering-222** For each input declared `R_EDGE` or `F_EDGE`, the
instance has a synthesized field of type `R_TRIG` or `F_TRIG`, named after
the input and the block (`r.R_TRIG` for `r : BOOL R_EDGE`), with the input's
span and retention. The body's declarations give that field right after the
input's own (REQ-LOW-lowering-197).

The trigger is a field, so its state belongs to the instance and lasts from
one call to the next, and each instance has its own. It shares the input's
retention, so after a restart the trigger compares the values the input
keeps.

**REQ-LOW-lowering-223** The statements of a body that declares edge inputs
begin, for each of them in declaration order, with an `Assign` of the input to
its trigger's `CLK` and an `FbCall` of the trigger. They are statements of the
body, not of its prologue, so they run once on each call of the body, on the
value the input holds for that call.

**REQ-LOW-lowering-224** A read of an edge input in the body that declares it
is a `Read` of its trigger's `Q`. The input itself holds the value the caller
passed, as any other input does: a call that omits it leaves the trigger the
same value as before, and a caller that reads `inst.r` reads that value.

A statement of the body that writes an edge input or takes a reference to it,
and a method of the block that names one, are not lowered yet (P9999). A
method runs without the trigger being called, so neither the input nor the
trigger's `Q` is plainly what it reads.

A function block that `EXTENDS` another inherits its edge inputs, and their
triggers with them, as it inherits any field (REQ-LOW-lowering-170): the
trigger is a field of the base's type, so the block declares none of its own
for it. A call of the block's instance runs the block's body and not the
base's, so the block's body runs the inherited triggers, and each call of an
instance runs each of its triggers once, whichever block it is an instance
of.

**REQ-LOW-lowering-225** The body of a function block that `EXTENDS` another
begins with the statements of REQ-LOW-lowering-223 for each edge input it
inherits, from the root of its `EXTENDS` chain down and each block's in
declaration order, then for each it declares. A read of an inherited edge
input in that body is a `Read` of its trigger's `Q`, and a statement that
writes one or takes a reference to it, and a method that names one, are not
lowered yet (P9999), as for an edge input the block declares
(REQ-LOW-lowering-224).

**REQ-LOW-codegen-225** The bytecode backend lays out a synthesized field of a
user-defined function block or program as it lays out a declared one: a field
of a block has a copy slot, and a field that holds an instance is called
through it (REQ-LOW-codegen-221).

### 3.3 Value classes

A value belongs to exactly one of three classes, and each class has its own
representation. Keeping them apart is what stops an addition of two strings or
a comparison of two arrays from being writable.

| Class | Types | Represented by |
|---|---|---|
| Scalar | `BOOL`, integers, reals, bit strings, time and date types, enumerations, subranges, references, interface values | `Expr`, typed by a `ScalarType` |
| String | `STRING`, `WSTRING` | `StrExpr`, typed by a `StringShape` |
| Aggregate | arrays, structures, function block and program instances | `Place` only; there is no aggregate expression |

`ScalarType` is today's `OpType`, one of four operation widths (32-bit integer,
64-bit integer, 32-bit float, 64-bit float) with a signedness, plus a `BOOL`
kind, a reference kind and an interface kind. Widths narrower than 32 bits
exist only as the storage of a place (ADR-0001). `StringShape` is an encoding
(ADR-0034) and a capacity: today the encoding is the string type the analyzer
records, and `string_width.rs` works out the capacity. Today the capacity may
be unknown; in the IR it is always stated (see
[String capacity](#string-capacity)).

```rust
pub enum ScalarType { Bool, I32(Signedness), I64(Signedness), F32, F64, Ref, Interface }
```

A `BOOL` is a type of its own rather than an integer of some width. Today the
bytecode backend computes and stores a `BOOL` as a signed 32-bit value
(`type_info.rs`), the operation type of a `DINT`. That is that backend's
layout, not the language: another backend may compute a `BOOL` as one byte, or
pack several into the bits of one word, and it can only do so if the lowered
program says which values are `BOOL`s. A `BOOL` becomes an integer only by an
explicit conversion such as `BOOL_TO_INT`, a `Convert`, and an integer becomes
a `BOOL` by a comparison with zero.

The operation widths are ADR-0001's, and this design assumes them. They are
part of what a program means, not a choice a target makes, because an
intermediate result wraps at its operation width (REQ-LOW-codegen-083). For
two `INT`s `a` and `b` of 30000, `(a + b) / 2` is 30000 computed at 32 bits,
and -2768 computed at 16. A backend therefore computes at these widths
whatever its target's native word is. A 16-bit microcontroller emulates a
32-bit addition, as a C compiler does for `long`, and a 64-bit target wraps at
32 bits where the lowered program says 32.

Other widths may be wanted in the future: an `INT` operation computed at 16
bits, as the standard's result types suggest, or a 64-bit operation for every
integer. Either changes what programs mean, so it would be a decision recorded
here and made in lowering, and `ScalarType` would gain the width. No backend
chooses a width on its own.

A reference has no width in the lowered program. The bytecode VM stores one as
a 64-bit variable-table index (`codegen/src/type_info.rs`); a 32-bit
WebAssembly target would store a 32-bit address. Which applies is the
backend's layout.

An interface value has no width either, and no visible parts. It refers to
one function block instance and knows that instance's concrete type (see
[Calls through an interface](#calls-through-an-interface)). How it is stored
is the backend's layout. For the bytecode VM,
[pull request 1870](https://github.com/ironplc/ironplc/pull/1870) proposes an
index into a read-only table of instances in the container. A native backend
might store a pointer and a type id.

The four numeric kinds are also the four value types of WebAssembly, with
signedness on the operation in both targets, so the scalar model maps onto
both without translating types. That the two targets then compute the same
results is a separate matter, specified in
[Meaning of operations](#310-meaning-of-operations).

### 3.4 Places

A place is where a value lives: a variable and a path into it.

```rust
pub struct Place { pub root: VarId, pub path: Vec<Projection>, pub ty: TypeId }

pub enum Projection {
    Field(FieldIdx),      // structure, function block or program field
    Index(ArrayIndex),    // one subscript per dimension
    Deref,                // through a reference
}

pub struct ArrayIndex {
    pub subscripts: Vec<Expr>,
    pub element: TypeId,              // the array's element type
    pub dimensions: Vec<(i32, i32)>,  // the array's bounds, per dimension
}
```

`ty` is the type of the located value, so a backend never walks the path to
learn what it is loading. An `Index` also carries the shape of the array it
selects from, which a backend needs to address the element: the shape is
read from the projection, not looked up from the type of the place it
applies to, so a backend has no case for an index of something that is not
an array.

Inside a program, function block or method body, the instance's own variables
are fields reached through the body's instance parameter, a variable of
reference type: `x` in the body of `MyFb` is
`Place { root: this, path: [Deref, Field(x)] }`. A field therefore has one
identity, whether it is named inside the body or as `inst.x` outside it, and
`THIS^` is the place `this^`. A backend that runs the body of every instance
from one copy of the code, as both targets do, receives the instance it needs
to address. `this^` is the instance itself, not a copy of it (see
[Instance fields](#instance-fields)).

**REQ-LOW-lowering-233** `THIS` used as a value in the body of a function
block or a method is a `RefTo` of the instance the body runs on, `this^`. It
is the reference `ADR(inst)` gives for the same instance, so the two compare
equal.

**REQ-LOW-lowering-030** A `Field` projection applies only to a place whose
type is a structure, function block or program, and its index is within that
type's field list.

**REQ-LOW-lowering-031** An `Index` projection applies only to a place whose
type is an array, and carries exactly one subscript per dimension.

**REQ-LOW-ir-207** An `Index` projection carries the element type and the
bounds of each dimension of the array it applies to, as that array's type
states them.

**REQ-LOW-lowering-032** A `Deref` projection applies only to a place whose
type is a reference.

**REQ-LOW-lowering-202** What a reference a reference refers to refers to is
a `Deref` of the `Deref`: `pp^^` on a `REF_TO REF_TO DINT`, as an expression
and as the dereferenced variable of `pp^^ := v`, lowers to the place `pp`
with two `Deref` projections, read and written as the `DINT` it names, and
`pp^` to the place with one, read and written as the reference it names.

**REQ-LOW-codegen-203** The bytecode backend follows a reference that is not
in a variable by loading it and then what it refers to: a read of `pp^^`
loads the reference variable `pp`, follows it to the reference `pp^` with
`LOAD_INDIRECT`, and follows that with another; a store to `pp^^` pushes the
value, loads the reference `pp^` the same way, and stores through it with
`STORE_INDIRECT`. Each level null-checks as a reference in a variable does
(V4004), and is checked against the variable it names (V4012, V4013).

**REQ-LOW-lowering-033** A `VAR_IN_OUT` parameter is a variable of reference
type, every access to it carries an explicit `Deref`, and the matching argument
at each call site is the place passed by reference
([VAR_IN_OUT Parameters](var-in-out-parameters.md)).

**REQ-LOW-lowering-034** Inside a program, function block or method body,
every access to a field of the current instance is a place rooted at the body's
instance parameter, followed by `Deref` and `Field`.

A reference is either nullable or non-null, and the type says which, so the
two cannot be confused:

- **Nullable.** A `REF_TO` or `POINTER TO` variable can hold `NULL`, so a
  `Deref` through one is checked.
- **Non-null.** A `VAR_IN_OUT` parameter, the instance parameter of a body,
  and the result and output parameters of
  [Callees, arguments and intrinsics](#38-callees-arguments-and-intrinsics)
  are each bound by their call to a place that exists, and are never
  assigned, so none can hold `NULL`. A `Deref` through one needs no check, and
  a backend can tell its target so, as LLVM's `nonnull` and `dereferenceable`
  attributes do.

Keeping them apart by type means a check cannot be dropped from a nullable
reference by mistake, and `NULL` cannot reach a non-null one.

**REQ-LOW-lowering-035** The type of a `REF_TO` or `POINTER TO` is a nullable
reference; the type of a `VAR_IN_OUT` parameter, an instance parameter, a
result parameter or an output parameter of a function or method is a non-null
reference.

**REQ-LOW-lowering-036** No statement assigns a variable of non-null reference
type, and no `Null` has a non-null reference type; such a variable is bound
only by an argument of a call.

A place says nothing about storage. Whether a variable occupies a slot, a run
of the data region or an address in linear memory is the backend's layout.
Codegen's `Place` (`compile_place.rs`) and `ResolvedAccess` (`compile_array.rs`)
are the bytecode backend's answer to that question, and they stay in that
backend (see [Existing Structures](#8-existing-structures)).

#### Instance fields

A program, function block or method body works on its instance's fields in
place. Each instance has one storage for its fields, which lives as long as
the program, so:

- **A write is visible at once,** through every path to the field.
- **A reference to a field stays valid** for the life of the program. That
  holds for `REF(x)` taken inside the body and for a reference to `inst.x`
  taken outside it.
- **A method called on the current instance,** through `THIS^` or `SUPER^`,
  works on the same fields.
- **When a body traps,** the writes it made before the trap stay, as writes to
  globals do.

Safety is what decides this. A reference must never be able to outlive what
it names. That is the purpose of P2029, "No REF of ephemeral variables"
([REF_TO](ref-to.md)), which accepts a reference to a function block's field
because the field is persistent. Fields in place make that true for every
backend, and they are what a WebAssembly or LLVM backend does without extra
work.

**The bytecode VM does not do this yet.** It copies an instance's fields into
slots that belong to the function block type before the body runs (`FB_CALL`
and `METHOD_CALL` in `vm/src/vm.rs`). It copies them back when the body
returns (`handle_frame_return`). Every instance of the type reuses those
slots, and a VM reference can only name such a slot. So the copy differs from
the meaning above in three ways:

- **References.** A reference to a field that outlives the body reads and
  writes whichever instance of the type ran last.
- **Traps.** A trap inside a body discards the writes the body made.
- **Shared slots.** A body that reached another instance of its own type would
  overwrite its own copy.

Removing the copy is a change to the VM of its own,
[issue 2120](https://github.com/ironplc/ironplc/issues/2120). Until it lands,
the bytecode backend keeps the copy for every statement of a body (see
"One field model per body" under
[Delivery Constraints](#delivery-constraints)). The bytecode backend meets
REQ-LOW-codegen-037 and REQ-LOW-codegen-038 once issue 2120 lands.

**REQ-LOW-codegen-037** A program, function block or method body reads and
writes its instance's fields in place. A write is visible at once through
every path to the field, and a reference to a field stays valid for the life
of the program.

**REQ-LOW-codegen-038** When a trap ends the round, every write made before
the trap stays, including writes to the fields of an instance whose body was
running.

### 3.5 Scalar expressions

```rust
pub struct Expr { kind: ExprKind, ty: ScalarType, span: SourceSpan }

pub enum ExprKind {
    Const(Const),                                   // I32, I64, F32 or F64
    Read(Place),
    Convert(Box<Expr>),                             // to `ty`, from the operand's type
    ConvertChecked(Box<Expr>),                      // as `Convert`, trapping when the value does not fit `ty`
    Truncate { bits: u8, value: Box<Expr> },        // wrap to a storage width (ADR-0001)
    Unary { op: UnaryOp, value: Box<Expr> },        // Neg, BitNot, BoolNot
    Binary { op: BinaryOp, lhs: Box<Expr>, rhs: Box<Expr> },
    Compare { op: CompareOp, lhs: Box<Expr>, rhs: Box<Expr> },
    ShortCircuit { op: ShortCircuitOp, lhs: Box<Expr>, rhs: Box<Expr> },
    Call { callee: Callee, args: Vec<Arg> },
    InPlaceCall(InPlaceCall),                       // a call, then the stores of its outputs; see In-place calls
    Store { place: Place, value: Box<Expr> },       // stores the value in a whole variable, and is the value
    RefTo(Place),
    InterfaceOf(Place),                             // the interface value for a function block instance
    Null,                                           // a null reference or a null interface value
    RoundTime,                                      // the time of the current round
}
```

`Read(Place)` is the value currently at a place. It says nothing about a
stack, a register or memory. The split it keeps is between a place, which can
be written and passed by reference, and a value, which cannot; every target has
that split. On the bytecode VM a `Read` becomes a load opcode. On WebAssembly
it becomes a local read or a load from linear memory. On a register machine it
names a register when the backend allocated the variable to one, and loads
from memory otherwise. Which of those applies is the backend's layout, so a
place the backend keeps in a register costs nothing to read.

`Store` stores its value in a variable, as an `Assign` does, and is the
value it stored. Lowering uses it where a construct uses one value more than
once and the source evaluates that value once: it stores the value in a
temporary of the body the first time and reads the temporary after that, so
the value is not computed again and any call in it runs once. An expression
cannot run a statement, and storing the value in a statement before the one
that holds the expression would evaluate it at another time than the source
does: before the other operands of the expression, once rather than on every
iteration of a loop's condition, and even where a short circuit skips the
operand that holds it.

**REQ-LOW-ir-208** A `Store` stores its value in a whole variable, a place
with no path, and has the type of its value, which is what an `Assign` to the
place could store (REQ-LOW-lowering-046, REQ-LOW-lowering-060,
REQ-LOW-lowering-036). It is the value the variable then holds, so a value
narrowed to a place's range fits it as a `Read` of the variable does.

**REQ-LOW-lowering-219** A temporary lowering keeps a value in for a later
read is a `VAR_TEMP` of its body: the temporary a `Store` keeps a value in,
and the one a selection stores its selector or an input in
(REQ-LOW-lowering-204). The body's declarations give it after the body's own
(REQ-LOW-lowering-197), so a backend gives it storage as it gives any
`VAR_TEMP`. It is still a temporary lowering makes, which no declaration in the
source declares, and no statement at the head of the body stores into it. The
type of a `Store`'s temporary is one a `Store` does not narrow to: `DINT`,
`UDINT`, `LINT`, `ULINT`, `REAL`, `LREAL` or `BOOL`, for its value's operation
type.

`RoundTime` is the time the host gave the current round: an unsigned 64-bit
count of microseconds, the `uptime` that the bytecode VM's `run_round`
receives as a `Duration` and counts in whole microseconds. No source program names it. Lowering reads it where what a construct
means depends on time: the timers among the standard function blocks, which
lowering generates (see [Standard function blocks](#standard-function-blocks)),
and the step times and timed action qualifiers of a sequential function chart.
Today the time reaches only the VM's timer intrinsics (`vm.rs`), so without a
node every backend would need its own route to it. The system uptime variables
of [ADR-0030](../adrs/0030-dual-uptime-system-variables.md) hold the same time
in milliseconds, which is too coarse: the VM's TON records its start in
microseconds and converts only the elapsed time to milliseconds.

IronPLC will change how it represents time. `TIME` and `LTIME` count
milliseconds ([ADR-0021](../adrs/0021-time-32bit-ltime-64bit.md)), the VM's
clock counts microseconds, and neither is settled. Fixing that is not part of
this design (see [Scope](#scope)). `RoundTime` is defined as the clock the
timers read today, and its unit follows whatever replaces it.

**REQ-LOW-lowering-040** Every scalar expression has a `ScalarType`; the type
is not optional and is never a generic category such as `ANY_INT`.

**REQ-LOW-lowering-041** A `Const` holds a value representable in its
`ScalarType`.

**REQ-LOW-lowering-042** The operands of a `Binary` have the type of the
`Binary` itself.

**REQ-LOW-lowering-043** The operands of a `Compare` have the same type as each
other, and the `Compare` itself has the type `Bool`.

Today codegen computes a `BOOL` at the operation type of a `DINT`, and a
`UDINT` and a `DWORD` share the unsigned one, so it chooses between a logical
and a bitwise operator from the signedness alone (`compile_expr.rs`). In the
lowered program a `BOOL` has its own `ScalarType`, so the logical operators
apply only to `Bool` and the bitwise ones only to integers, and a constructor
refuses any other pairing (REQ-LOW-lowering-048). No `BOOL` is converted to or
from a number implicitly.

**REQ-LOW-lowering-044** A `Convert` changes type: its operand's type differs
from its own.

**REQ-LOW-lowering-045** Every implicit conversion the language permits
([ADR-0029](../adrs/0029-implicit-integer-widening.md),
[ADR-0031](../adrs/0031-expanded-implicit-type-widening.md)) appears as a
`Convert` node; a backend never converts between operation types on its own
initiative.

**REQ-LOW-lowering-241** A conversion the analyzer recorded as narrowing is the
value converted to the target's operation type, where that differs, and then
narrowed to the target's storage as a stored value is (REQ-LOW-lowering-046):
the `DINT` of `INT_TO_REAL(d)` is a `Truncate` to 16 bits.

**REQ-LOW-lowering-046** A value stored to a place whose type is narrower than
its operation width is produced by a `Truncate` to that width, is a `Const`
within the place's range, or is a `Read` of a place whose type's range lies
within it.

**REQ-LOW-lowering-047** `Read` of a place has the operation type of the
place's type.

**REQ-LOW-lowering-048** Logical and bitwise forms of `AND`, `OR`, `XOR` and
`NOT` are distinct operators, chosen by lowering from the operand type.

### 3.6 String expressions

```rust
pub struct StrExpr { kind: StrExprKind, shape: StringShape, span: SourceSpan }

pub enum StrExprKind {
    Literal(Vec<char>),
    Read(Place),
    Call { callee: Intrinsic, args: Vec<Arg> },   // a standard string function
    InPlaceCall { call: InPlaceCall, result: VarId }, // the string a user function writes to `result`
}
```

A user function's string result is returned through a result parameter, to
a temporary its caller passes (see
[Callees, arguments and intrinsics](#38-callees-arguments-and-intrinsics)).
A call of the function is a string in-place call, the string the function
wrote to the temporary (see [In-place calls](#in-place-calls)).

**REQ-LOW-lowering-052** The callee of a string `Call` expression is an
`Intrinsic`.

**REQ-LOW-lowering-050** The string operands of one operation share an
encoding. Analysis reports a mismatch (`StringEncodingMismatch`, ADR-0034);
lowering reports one it meets as P9998.

**REQ-LOW-lowering-051** A string literal's characters fit its encoding
([ADR-0016](../adrs/0016-string-encoding.md)).

**REQ-LOW-lowering-188** The string a reference refers to, `rs^`, or an
element of an array of strings a reference refers to, `rsa^[i]`, is a `Read`
of the place through the `Deref`, and a store to it is an `AssignStr` to that
place, as for any value a reference refers to. `REF(s)^`, and `ADR(s)^`,
which the analyzer makes `REF(s)^`, is a `Read` of `s`.

Temporary buffers, their pool size and their release
([ADR-0052](../adrs/0052-temp-string-buffers-released-on-consume.md)) are how
the bytecode backend evaluates a `StrExpr`. They do not appear in the lowered
program.

#### String capacity

Every string type and every string expression has a capacity: the most code
units its value can hold. A `StringShape` always states it, so the lowered
program has no string of unknown capacity.

- **A declared string** has the capacity its declaration gives, as in
  `STRING[80]`. If the declaration gives none, it has the default capacity.
  The analyzer applies the default when it resolves the type, so every string
  type it records has a capacity, and lowering copies it into the type table.
- **The default capacity** is a compile-time choice: the default string
  length policy, which the profile selects (254 for the IEC profiles, 80 for
  `rusty`, `codesys` and `twincat`; see
  [Behavior Policies](behavior-policies.md#fourth-application-the-default-string-length)).
  A different default changes only the capacities the analyzer records. No
  backend assumes a value: a backend sizes storage from the capacities in
  the lowered program, and the bytecode VM learns from the container at load
  time how much memory to allocate.
- **An intermediate result** has the capacity lowering gives it. This covers
  every `StrExpr` that is not a `Read` of a place: a literal, or the result of
  `CONCAT` or a conversion. A backend sizes the storage it evaluates the
  expression into from that capacity, never from the program's declarations.

A value is cut only when it goes into a place or an intermediate result whose
capacity is smaller than the value. It keeps its first code units.

Today codegen computes a bound for each string expression
(`string_width.rs`): a declared capacity, a literal's length, `m + n` for
`CONCAT` of a `STRING[m]` and a `STRING[n]`, and 254 code units where it knows
none. It sizes the copy of an operand that is not a plain variable from that
bound. But every temporary buffer has one size, that of the largest string the
program declares or copies, so the size of a buffer is a property of the
program, not of the expression
([issue 2118](https://github.com/ironplc/ironplc/issues/2118)).

At first, lowering gives each intermediate result the bound codegen computes
for it today, so the move is behaviour preserving. A later change to how
lowering chooses a capacity is a change to lowering and no backend.

**REQ-LOW-lowering-167** The result of a standard string function that
yields a string has the sum of the capacities of its string arguments: room
for every code unit `CONCAT`, `INSERT` and `REPLACE` join, and for every one
`LEFT`, `RIGHT`, `MID` and `DELETE` can keep of their one string.

**REQ-LOW-lowering-168** The result of a conversion to a string has the
default capacity.

**REQ-LOW-lowering-242** A conversion of a `TIME`, `LTIME`, `TOD`, `DATE` or
`DT` to a `STRING` calls the intrinsic of its kind, and for a duration of its
sign (`TimeToString`, `UTimeToString`, `LTimeToString`, `ULTimeToString`,
`TodToString`, `DateToString`, `DtToString`), not the conversion of the count
it is stored as. The long date and time types have no conversion to a
`STRING`.

The bytecode backend cannot meet REQ-LOW-codegen-055 yet, and lowering cannot
fix that. The VM's pool of temporary buffers is sized once, by two container
header fields, `num_temp_bufs` and `max_temp_buf_bytes`
([ADR-0052](../adrs/0052-temp-string-buffers-released-on-consume.md)), so
every buffer has the same size. Sizing each buffer from the capacity of the
value it holds is a change to the container format and the VM, which this
design does not make (see [Scope](#scope)). It needs a design of its own,
issue 2118. Until then the bytecode backend gives every buffer one size, as it
does today.

**REQ-LOW-analyzer-053** Every string type the analyzer records has a
capacity: the one its declaration gives, or the default capacity.

**REQ-LOW-lowering-054** Every `StringShape` in the lowered program states a
capacity, and no backend applies a default.

**REQ-LOW-codegen-055** A backend sizes the storage for a string value from
the capacity the lowered program gives that value, never from the capacities
of other strings in the program.

**REQ-LOW-codegen-056** A string value that goes into a place or an
intermediate result with a smaller capacity keeps its first code units, up to
that capacity.

**REQ-LOW-codegen-189** The bytecode backend's reference to a string is a
data-region reference to the string's header
([var-in-out-parameters.md](var-in-out-parameters.md#references)), whether a
`RefTo` or a reference variable's starting value makes it. The backend reads
and writes the string a reference refers to with `STR_LOAD_ARRAY_DEREF` and
`STR_STORE_ARRAY_DEREF`: a string is the one element of a one-element array of
the reference's capacity, and an element of an array of strings is reached
with that array's descriptor.

### 3.7 Statements

```rust
pub struct Stmt { kind: StmtKind, span: SourceSpan }

pub enum StmtKind {
    Assign { place: Place, value: Expr },
    AssignBits { place: Place, shift: u8, bits: u8, value: Expr },
    AssignStr { place: Place, value: StrExpr },
    Copy { dst: Place, src: Place },                          // whole aggregate
    Call { callee: Callee, args: Vec<Arg> },                  // result discarded
    FbCall { instance: Place, block: PouId },                 // runs the body; inputs and outputs are assignments around it
    If { cond: Expr, then: Vec<Stmt>, otherwise: Vec<Stmt> },
    Case { selector: Expr, arms: Vec<CaseArm>, otherwise: Vec<Stmt> },
    For { id: LoopId, control: Place, from: Expr, to: Expr, step: Const, body: Vec<Stmt> },
    Loop { id: LoopId, body: Vec<Stmt>, continuing: Vec<Stmt> },
    Exit(LoopId),
    Continue(LoopId),
    Return,
}

pub struct CaseArm { labels: Vec<CaseLabel>, body: Vec<Stmt> }

pub enum CaseLabel { Value(Const), Range(Const, Const) }      // a range includes both ends
```

`Loop` repeats `body` then `continuing` until an `Exit` leaves it. `Continue`
skips the rest of `body` and runs `continuing`. That is enough for `WHILE` and
`REPEAT` (see [Desugaring](#5-desugaring)), and it is the shape WebAssembly's
structured control flow takes directly.

`Loop` and `For` are the only statements that repeat, and no call is
recursive, since analysis reports a recursive cycle. So between two iterations
of any loop a body runs a bounded number of statements, and a backend that must
bound the run time of a round checks there. The bytecode VM's watchdog measures
a task only after the task finishes (`vm.rs`), and codegen never sets a
watchdog time, so an infinite loop is never interrupted. A native backend has
no interpreter loop to check from at all. It checks a deadline at each
iteration of a `Loop` or `For`.

**REQ-LOW-lowering-059** Every repetition in the lowered program is a `Loop` or
a `For`, and no POU calls itself directly or through other POUs.

**REQ-LOW-lowering-060** The type of an `Assign`'s value is the operation type of
its place's type.

**REQ-LOW-lowering-061** The two places of a `Copy` have the same type or types
of identical shape, as `value_type::check` accepts today.

The destination of a `Copy` is an array, a structure or a function block
instance. Two arrays have the same shape when their dimensions are the same
and their elements have the same shape, and two structures when their fields
have the same names, in order, and the same shapes; a function block instance
is copied only from one of its own type. `ProgramBuilder::copy` reports a
P9998 for places that break this.

An instance assigned from another, `f := g`, lowers to a `Copy` of the whole
instance, so `f` gets the values of `g`'s fields in storage of its own
(REQ-LOW-codegen-165). The bytecode backend copies it field by field, with
`FB_LOAD_PARAM` and `FB_STORE_PARAM`: every field of the block, including the
ones a standard block keeps for itself, such as a timer's start time. So
`f` is not an alias of `g`: a later call of `f` leaves `g` as it was.

An output of a function block type stored by a call, `g(ob => f)`, lowers to a
`Copy` of the instance the field `ob` holds, as `f := g.ob` does.

**REQ-LOW-codegen-196** The bytecode backend gives the instance that a field
of a function block type holds storage of its own, and a `Copy` of an instance
copies the instance each such field holds into the one the destination's field
holds. A `Copy` from or to such a field, `f := g.ob`, `g(ob => f)`,
`g.ob := f` or `g(inner := f)`, copies the instance it holds.

The layout reserves the fields of a held instance after those of the instance
that holds it, to any depth, and the setup block stores their offset in the
field's slot, so the field's slot holds what an instance's slot holds.

Inside a function, function block or method body, that backend's layout
gives a structure or array `VAR_INPUT`, `VAR` or `VAR_TEMP` of a function or
method, and a structure or array `VAR_TEMP` of a function block, a data
region of its own (REQ-LOW-codegen-206), so a `Copy` into or out of one moves
its bytes, as for a program's variable. So does a structure or array field
of the block (REQ-LOW-codegen-219), but one that holds a string, for which
the layout keeps no data region yet. A string field of the block has a run
of its own too (REQ-LOW-codegen-235). It calls an instance
that a field of the block holds (REQ-LOW-codegen-221), but not one in its
`VAR_TEMP`, which has no storage yet. The backend compiles no read inside a
structure or array field that holds a string there, and no call of an
instance in `VAR_TEMP`, and it makes no reference to such a field
(REQ-LOW-codegen-240). So for a `Copy` to such a field, it stores the
source's slot in the destination's, and no program tells that from a
copy. A `Copy` from such a field into a variable that has a data region of
its own, or the field passed as a structure or array input, is not supported
yet (P9999). A field of the block that holds an instance is not such a
variable: a caller copies from it (`g(ob => f)`). A `Copy` from one such
field to another, `ob := loc`, copies the instance the source holds into the
one the destination holds (REQ-LOW-codegen-196), and a `Copy` to one from
anything else is not supported yet (P9999).

**REQ-LOW-codegen-219** The bytecode backend gives each structure or array
field of a function block instance that holds no string a run of the data
region of its own, which the layout reserves after the instance's fields, as
it reserves the fields of an instance a field holds (REQ-LOW-codegen-196),
and whose offset the setup block stores in the field's slot
([ADR-0068](../adrs/0068-a-bodys-structures-and-arrays-have-static-storage.md)).
A call copies the slot into the block's copy slot and back, so the block's
body and its methods read and write the field's fields and elements in the
run of the instance they work on, as a program reads and writes its own
structure or array. Each instance keeps its own run, and the run keeps its
values from call to call.

**REQ-LOW-codegen-240** The bytecode backend makes no reference to a
structure or array field of the current function block instance that holds a
string, which has no run of its own (REQ-LOW-codegen-219): `REF(names)` in
the block's body, in a method of the block and in the body of a block that
extends it, and the field bound to a `VAR_IN_OUT` of a call, `g(x := names)`,
which assigns a `RefTo` of it (REQ-LOW-lowering-232), are not supported yet
(P9999). A reference to a structure or an array names the variable's slot,
and an access through the reference reads and writes the region whose offset
the slot holds. The slot of such a field holds no offset of the field's own:
it holds zero, where the data region starts, or the offset of the caller's
variable, which a call stores there for an input. So an access through a
reference to the field would read and write another variable. A reference to
a structure or array field that has a run of its own, and to a structure or
array in the block's `VAR_TEMP` (REQ-LOW-codegen-206), names that variable.

**REQ-LOW-codegen-220** The bytecode backend copies a whole structure or
array into or out of a structure or array field of an instance it calls as
a variable that has a run of its own (REQ-LOW-codegen-219), `f.p := q`,
`q := f.p`, `f(p := q)` and `f(p => q)`, with `COPY_REGION`: the field's
offset is the one its slot holds, and the destination is named by a scratch
slot of the scope, which first takes that offset. The layout gives the
program, each function, each function block and each method one such slot
when a reachable block has such a field. It passes such a field as a
structure or array input of a function or method by that offset, which the
callee's prologue copies in (REQ-LOW-codegen-206). A `Copy` of a whole
instance copies the run each such field of the source holds into the run the
destination's field holds, sized by the descriptor of the field's type, so
`g := f` leaves `g` no alias of `f`. A field or element inside such a field
of another instance, `f.p.a` or `f.d[i]`, is not reached from outside the
block yet (P9999), except by `init` (REQ-LOW-codegen-227).

**REQ-LOW-codegen-235** The bytecode backend gives each `STRING` or
`WSTRING` field of a function block instance, of any section, a run of the
data region of its own, sized by the field's capacity, which the layout
reserves after the instance's fields, as it reserves the run of a structure
or array field (REQ-LOW-codegen-219), and whose offset the setup block stores
in the field's slot
([ADR-0068](../adrs/0068-a-bodys-structures-and-arrays-have-static-storage.md)).
The setup block writes the string's header there, empty, before any starting
value is stored, for an instance the layout keeps as a variable and for each
instance its fields hold, to any depth. The block's body and its methods
reach the string at the offset the field's copy slot holds, as the one element
of a one-element array of strings, with `STR_LOAD_ARRAY_ELEM` and
`STR_STORE_ARRAY_ELEM`. Each instance keeps its own string, and the string
keeps its value from call to call. A reference to the field taken in the body,
`REF(t)`, refers to it through the copy slot, as a reference to any other
field of the block does
([ADR-0062](../adrs/0062-a-body-works-on-its-instances-fields-in-place.md)).

**REQ-LOW-codegen-229** The bytecode backend reads and writes a string field
of an instance it reaches, other than the current instance, `s := f.t`,
`f.t := s`, `f(i := s)` and `f(t => s)`, at the offset the field's slot
holds: it first stores that offset in the scope's region scratch slot
(REQ-LOW-codegen-220), which the string instructions read it from. A string
stored in the field keeps the code units its capacity holds
(REQ-LOW-codegen-056). A `Copy` of a whole instance copies the run each
string field of the source holds into the run the destination's field holds,
with `COPY_REGION`, as it copies a structure or array field's.

**REQ-LOW-codegen-227** The bytecode backend's `init` stores a starting
value inside an instance that a field of the program instance holds, through
any number of instances that fields hold (`f.i.x`), and into an element or
field of a structure or array field of such an instance (`f.a[k]`,
`f.i.s.x`), as the block's body reaches it: it first stores, in the block's
copy slot for each field the place goes through, the data offset the layout
gives the instance, structure or array that field holds, which it knows when
it compiles. A copy slot holds what a call gave it only while the block's
body runs, and `init` runs before any body, so this changes nothing a call
sees. A run of stores through the same copy slots stores the offsets once,
unless a store computes its value.

**REQ-LOW-lowering-062** Every `Exit` and `Continue` names a `Loop` or `For`
that encloses it.

**REQ-LOW-lowering-063** Every statement has the span of the source statement
it was lowered from, so a backend can build a line map without the AST.

**REQ-LOW-lowering-064** The labels of a `Case` are constant values or constant
ranges of the selector's type.

**REQ-LOW-lowering-065** `AssignBits` names a bit range that lies within the
storage width of its place's type.

`AssignBits` replaces the `bits` bits of the place's value that start at bit
`shift` with the low `bits` bits of its value, and leaves the other bits as
they were. The value is a `BOOL` for one bit, a 32-bit integer for up to 32
bits, and a 64-bit integer for more.

An `AssignBits` reads the value at its place before it evaluates its value,
so a write the value makes to the place is lost: `w.3 := F(x := 1, n => w) >
0` replaces bit 3 of the value `w` had before the call, and the output `F`
stores in `w` is overwritten.

**REQ-LOW-codegen-185** An `AssignBits` reads the value at its place before it
evaluates its value, and stores that value with its bits replaced.

The arms of a `Case` are tried in order and the first arm with a matching
label runs.

`AssignBits` is the one read-modify-write statement. It exists as a node, and is
not desugared to an `Assign` of a masked `Read`, because that would name the
place twice and so evaluate its subscripts twice. The bytecode backend emits
the place's address once and keeps it for the store (`Place::emit_update` in
`compile_place.rs`, REQ-LOW-codegen-121).

`For` stays a node rather than becoming a `Loop`, so that its control
variable, bounds and step stay visible: the bytecode backend uses them to fuse
the loop test and to drop the control variable's truncation when the bounds
prove it in range (`body/stmt.rs`), and a vectorizing pass would match them
(see [Vectorized operations](#vectorized-operations)). Its meaning is stated
here so that every backend does the same.

**REQ-LOW-lowering-066** A `For` assigns `from` to `control` once and then
repeats: it evaluates `to`; it leaves the loop when `control` is greater than
`to` for a positive `step`, or less than `to` for a negative one; it runs
`body`; and it assigns `control + step`, wrapped to the storage width of
`control`'s type, to `control`. A `Continue` naming the `For` goes on to that
assignment.

**REQ-LOW-lowering-067** The `step` of a `For` is a nonzero constant of the
operation type of `control`, and `control` is a variable, a field of the
current instance, or what a reference variable refers to, as a function's or
method's `VAR_OUTPUT` parameter does. A `FOR` whose step is not a constant,
and one whose control variable is a `VAR_IN_OUT`, is reported as P9999, as it
is today.

**REQ-LOW-lowering-237** `control` may also be an element, by subscripts that
are all constants, of an array that is a variable or a field of the current
instance: a `FOR` that counts with an array element (under
`--allow-array-element-for-control`) lowers to a `For` whose `control` is
that element. The analyzer holds each such subscript to an integer literal
(P4135), so the element is the same one on every iteration. An element of
what a `VAR_IN_OUT` refers to is reported as P9999, as the `VAR_IN_OUT`
itself is.

The analyzer holds the control variable to an integer, `ANY_INT` or a subrange
of one (P4091), so a `For` never counts with a real, a bit string, a duration,
a `BOOL` or an enumeration; and it holds a constant step to a nonzero value
(P4093), so a `For` never counts by zero. The analyzer judges a step that
names a constant by the value the symbol environment records for it
(REQ-CVI-analyzer-060); lowering does not read that value, so such a step is
a read of a variable to it, and is reported as P9999 like any other. The
analyzer also rejects an untyped real literal as the `from`, `to` or `step`
of such a loop (P4094), so the literal a backend compiles at the control
variable's type is never a real one.

`to` is evaluated on every iteration, and the control variable wraps, so a
`FOR` whose bound is the largest value of the control variable's type does not
end. Both are today's behaviour, recorded rather than changed.

**REQ-LOW-ir-068** `ironplc-ir` provides the expansion of a `For`
into an `Assign` and a `Loop` with the same meaning, so a backend with no use
for the bounds implements `For` by expanding it.

A function block call is three steps in order. Its inputs are assigned to the
instance's fields, the block's body runs (`FbCall`), and its outputs are
assigned from the instance's fields to their targets. Each assignment is an
ordinary `Assign`, `AssignStr` or `Copy`, and a `VAR_IN_OUT` input is an
`Assign` of a `RefTo`, so an output whose target has a wider type carries the
`Convert` the analyzer recorded. The analyzer records an output's assignment
on the output itself: the value it stores, the call's output converted to the
target's type ([Call Binding](call-binding.md)). Lowering lowers each output
to the assignment of that value to its target, with the call's output a read
of the instance's field. Every statement a call lowers to has the call's
span.

**REQ-LOW-lowering-069** A function block call lowers to the assignments of
its inputs to the instance's fields, in the order of the call's normal form
([Call Binding](call-binding.md)), then an `FbCall`, then the assignments of
its outputs from the instance's fields, in that order.

**REQ-LOW-lowering-230** A call of an element of an array of function block
instances (`arr[i](...)`, under `--allow-array-element-fb-call`) selects the
element once, before its inputs: each subscript that is not a constant is
assigned to a temporary first, in order, and the instance of every part of
the call reads those temporaries. So the call's inputs, its `FbCall` and its
outputs all act on that element, even when an input or output changes what
a subscript reads (`arr[i](q => i)`).

**REQ-LOW-ir-171** The instance of an `FbCall` is a place whose type is a
function block, and its block is that type's body.

A function block's `VAR_IN_OUT` is a field of its instance that holds a
reference to the variable the call binds it to
([VAR_IN_OUT Parameters](var-in-out-parameters.md#function-blocks)). Unlike a
function's, the reference is nullable: the field is null until the first
call binds it, and each call assigns it, which REQ-LOW-lowering-036 rules out
for a non-null reference. The analyzer has every call bind every
`VAR_IN_OUT` of the instance (P4061) and refuses one named from outside it
(P4125), so the body never follows a null or an earlier call's reference.

**REQ-LOW-lowering-232** A function block's `VAR_IN_OUT` field has a
nullable reference type to the type it is declared with, every access to it
in the block's body or methods carries a `Deref`, the starting value of an
instance stores `Null` in it, and a call that binds it assigns it a `RefTo`
of the variable the call names, with the call's other inputs.

Not lowered yet, and so reported as P9999:

- a call whose input or output lowering does not store yet, such as a
  structure output.

Until lowering generates the standard function blocks
([issue 2288](https://github.com/ironplc/ironplc/issues/2288)), a call of one
lowers as any other call does, to an `FbCall` of a POU that stands for the
block: it has no parts or body, and names the standard function block it is
(REQ-LOW-ir-203), and the bytecode backend calls the VM's own block on the
instance. That `FbCall` names a standard function block, which
REQ-LOW-lowering-077 rules out once lowering generates them.

The bytecode backend emits the stores of a call's inputs and its `FbCall`
together (`compile_fb_call.rs`): the instance pushed once, each input
narrowed and stored in its field, then `FB_CALL` on the instance's slot. The
VM copies the instance's fields in and out around the body for every
statement of it (see "One field model per body" under
[Delivery Constraints](#delivery-constraints)). The backend calls an
instance its layout keeps as a variable, an element of an array of instances
its layout keeps as a variable (REQ-LOW-codegen-231), and an instance, or an
element of an array of instances, that a field of a function block holds, in
the block's body and its methods (REQ-LOW-codegen-232). A call
of any other instance, such as one reached through `VAR_EXTERNAL`
([issue 1858](https://github.com/ironplc/ironplc/issues/1858)), is not
supported yet (P9999).

**REQ-LOW-codegen-231** The bytecode backend keeps an array of function
block instances that a program declares in `VAR` or `VAR_TEMP`, or that is
a global, as one run of the data region: each element an instance, its
fields and then the runs of what they hold, one after another at a fixed
stride of a whole number of slots, at least one. The array's slot holds the
data offset of the first element, and the setup stores the offsets each
element's fields hold, as it does for an instance variable. An element
(`arr[i]`) is the instance at that offset plus its position times the
stride, the position checked against the array first (REQ-LOW-codegen-099);
a call of the element, a read or write of one of its fields and a call of
one of its methods push that offset where they push an instance variable's.
An array in `VAR_TEMP` starts again on every scan, as an instance there does
(REQ-LOW-codegen-202). A starting value of a field of an instance an element
holds is stored at the data offset the element's constant subscripts give,
by `init` and by a prologue, as a starting value of an instance of a body's
own is; a string field of an element is reached through the element, as a
string field of an instance variable is (REQ-LOW-codegen-229). An array of
instances that a function or a method
declares, or that a function block declares in `VAR_TEMP`, is not laid out
yet (P9999).

**REQ-LOW-codegen-232** An array of function block instances that a field
of a function block holds is laid out in each instance of the block, as an
instance a field holds is (REQ-LOW-codegen-196): its elements follow the
instance's fields, one after another at the stride of REQ-LOW-codegen-231,
and the setup stores the offset of the first element in the field, and what
each element's fields hold in those fields. The block's body and methods
reach an element through the field's copy slot, which holds that offset
while they run (REQ-LOW-codegen-221), as REQ-LOW-codegen-231 reaches one
through an array variable's slot; `init` fills in the copy slot to reach an
element's fields (REQ-LOW-codegen-227). A copy of an instance of such a
block is not compiled yet (P9999): copying the field's slot would make the
destination's array the source's.

**REQ-LOW-codegen-221** The bytecode backend calls an instance that a field
of a user-defined function block holds, calls its methods, and reads and
writes its fields, in the block's body and in the block's methods, through
the field's copy slot. The slot holds the data region offset of the
instance's fields while the body runs (REQ-LOW-codegen-196), as the slot of
an instance the layout keeps as a variable does.

That backend's layout keeps no data region yet for a structure or array
field of an instance that holds a string. It keeps in the field's slot the
region offset of the value last stored in it, and stores and loads it by
`FB_STORE_PARAM` and `FB_LOAD_PARAM`, for a call's input or output and for a
field read or written outside a call. A `Copy` to such a field shares the
source's region rather than meeting REQ-LOW-codegen-165, but the backend
compiles no read of what such a field holds, in the block's body, a method
or a caller, so no program observes the difference. A string field has a run
of its own (REQ-LOW-codegen-235, REQ-LOW-codegen-229). A `Copy` of an instance to a field of a function block type,
`g(inner := f)` or `g.inner := f`, copies it into the instance the field
holds (REQ-LOW-codegen-196), which the block's body calls
(REQ-LOW-codegen-221).

The order of the inputs among themselves is the order of the call's normal
form: the order the block declares them, whatever order the call writes them
in. Codegen evaluates them in that order, as it evaluates the arguments of a
function or a method in the order of the parameters, and the end-to-end tests
record it (`end_to_end_evaluation_order.rs`).

### 3.8 Callees, arguments and intrinsics

```rust
pub enum Callee { User(PouId), Intrinsic(Intrinsic), Interface(InterfaceCallee) }

pub struct InterfaceCallee {
    pub value: Box<Expr>,               // the interface value the call goes through
    pub implementers: Vec<Implementer>, // every concrete type the value can hold
}

pub struct Implementer { pub ty: TypeId, pub method: PouId }

pub enum Arg {
    Value(Expr),        // scalar, by value
    Str(StrExpr),       // string, by value
    Copy(Place),        // array, structure or FB instance, by value
    Ref(Place),         // VAR_IN_OUT, a method's instance, or a result or output temporary
}
```

Arrays, structures and function block instances are never values in the
lowered program. They are places: an element or field is reached by a
`Projection`, a whole one is assigned by the `Copy` statement, and one is
passed to a call as an `Arg`:

- **`Copy`** for a `VAR_INPUT`: the callee receives its own copy, so its
  writes do not reach the caller, as IEC 61131-3 requires of an input.
- **`Ref`** for a `VAR_IN_OUT`: the callee reads and writes the caller's
  place.

Keeping the two apart matters because a backend may implement both by passing
an address. Then the difference is only whether the backend copies first, and
a node that says so cannot be forgotten. Today codegen does not support an
array or structure input to a function or function block. Inside the body
the parameter has no array or structure storage, so reading an element or a
field of it is reported as P9999 (`compile_array.rs`, `compile_struct.rs`).
A call still passes one scalar value for the parameter
(`ParamPassing::Value`), the offset of the argument's region, which is
harmless only because a body that reads the parameter does not compile
yet. Lowering passes such an input of a function or method as an `Arg::Copy`
(REQ-LOW-lowering-075), and the bytecode backend passes that offset for it.
The callee gets a copy of its own once a body that reads the parameter
compiles.

So too a method's input of a function block type, `b.Go(i := f)`, which a
function cannot declare (P4054). The argument is an `Arg::Copy` of the
instance, and the bytecode backend passes the instance's slot, which holds the
data offset of its fields. The backend does not call such an input in the
method's body or read its fields yet
([issue 1553](https://github.com/ironplc/ironplc/issues/1553)). An argument
that is a field of another function block instance, `b.Go(i := g.inner)` or
`SUMP(q := g.p)`, is passed as the value that field's slot holds.

A string is passed by value too. The argument for a `VAR_INPUT` of a `STRING`
or `WSTRING` type is a `Str` of the parameter's encoding, of any capacity
(REQ-LOW-lowering-072). The callee's parameter is a variable of the
parameter's string type, its own copy, and a value longer than its capacity
keeps its first code units (REQ-LOW-codegen-056). A `VAR_IN_OUT` of a string
type is not lowered yet (P9999).

The bytecode backend copies a string argument into the parameter's run of
the callee's data region (`copy_string_arg` in `compile_user_call.rs`):

1. `STR_INIT` of the parameter's header;
2. the argument put in a slot: a string variable is its own slot, and any
   other string is computed into a temporary slot of its capacity;
3. the copy of the slot into the parameter;
4. a dummy value for the slot `CALL` or `METHOD_CALL` pops.

A function whose result is a string or an aggregate returns it through a
result parameter: a hidden parameter of non-null reference type, after a
method's instance parameter and before the declared parameters. Every access
to the result goes through a `Deref`, as for a `VAR_IN_OUT`
(REQ-LOW-lowering-033). At each call, the argument for it is a `Ref` to a
compiler-provided temporary of the result's type: scratch space the caller
owns. A call of a function whose result is a string is a string in-place
call, the string the function wrote to the temporary
([In-place calls](#in-place-calls)). A call of a function whose result is a
structure is assigned whole to a structure, and is a `Call` statement whose
temporary is then copied to the target. A scalar result stays the value of a
`Call` expression, or of a scalar in-place call. A function whose result is
an array is not lowered yet (P9999).

The temporary is what keeps this safe. Passing the destination itself would
let the callee write `s` while it still reads `s`, as `s := f(s)` does, and a
trap in the callee would leave `s` half written. With the temporary, the
destination changes only when the call returns, as it does when a value is
assigned. A backend that can prove nothing else reaches the destination may
write into it directly, as LLVM does when it optimizes an `sret` argument.

**REQ-LOW-lowering-079** A function whose result is a string or an aggregate
has a result parameter of non-null reference type, and every call to it passes
a `Ref` to a compiler-provided temporary of the result's type for that
parameter.

**REQ-LOW-ir-181** A function that returns its result through a result
parameter has no value. Its result parameter is its first parameter, a
non-null reference to a string or a structure, and a call of it is a `Call`
statement or a string in-place call, never a `Call` expression or a scalar
in-place call.

A call of a function whose result is a string is usually part of an
expression: `n := LEN(f(s))`, `s := CONCAT(f(a), f(b))`, `s := f(f('x'))`.
It is an in-place call where the expression uses the call's value, so
`n := LEN(f(s))` lowers to `LEN` of the in-place call of `f` passing a
reference to a temporary `t`: the call writes `t`, and `LEN` reads the string
from it ([In-place calls](#in-place-calls)).

**REQ-LOW-lowering-179** A call of a function whose result is a string lowers
to a string in-place call where the source evaluates the call, passing a
`Ref` to a new temporary for the result parameter, with the stores of its
outputs, if any.

A call of a function whose result is a structure has no value to be part of
an expression; the analyzer types it only where it is assigned whole,
`p := MK(v := 3, n => k)`. The function writes its result to the temporary,
the outputs reach their targets, then the result reaches its target, as the
outputs of a call reach theirs before the value of the call is used.

**REQ-LOW-lowering-186** The assignment of a call of a function whose result
is a structure to a structure lowers to a `Call` statement passing a `Ref` to
a new temporary for the result parameter, then the stores of its outputs, if
any, then a `Copy` of the temporary to the target.

The bytecode backend emits these statements in this order: the
inputs, `CALL`, which leaves the offset of the function's structure on the
stack, the stores of the outputs, then `COPY_REGION` into the target, sized
by the function's descriptor for its result. The temporary has no storage of
its own: it is the structure the function's body writes, which that
backend's layout keeps as the function's variable of the function's name, so
the body's `result^` is that variable. A target that is a field of a
structure is copied into as REQ-LOW-codegen-204 says, and one that is an
element of an array of structures as REQ-LOW-codegen-205 says.

A statement may call a function and discard its result,
`F_T('x');` (REQ-CB-analyzer-071).

**REQ-LOW-lowering-240** A statement that calls a user-defined function lowers
to a `Call` statement, passing a `Ref` to a new temporary for the result
parameter where the result is a string or a structure, then the stores of its
outputs, if any. Nothing reads the result. A statement that calls a standard
function lowers to no statement: the call computes a value and does nothing
else. Where an argument of a standard function calls a user-defined function
or a method, the statement is not supported yet (P9999).

**REQ-LOW-codegen-224** The bytecode backend emits a `Call` statement of a
function that no `Copy` of its result follows as the inputs, `CALL`, the
stores of the outputs, then `POP` of the value, string buffer or structure
offset that `CALL` leaves.

A function declared without a return type (REQ-CB-analyzer-073) has no result.

**REQ-LOW-lowering-226** A function declared without a return type lowers to a
function with no result variable, and a statement that calls it to a `Call`
statement with no result parameter, then the stores of its outputs, if any.

**REQ-LOW-codegen-226** The bytecode backend gives a function with no result
no result slot and ends its body, and an early `RETURN` in it, in `RET_VOID`.
It emits a `Call` statement of such a function as the inputs, `CALL`, which
leaves nothing, then the stores of the outputs, with no `POP`.

A function or method may also declare `VAR_OUTPUT`, which a call assigns to a
place with `=>`. An output is passed the same way as a result: the argument is
a `Ref` to a compiler-provided temporary of the parameter's type, and after
the call an ordinary `Assign`, `AssignStr` or `Copy` moves it to its target.
A function block call treats its outputs the same way (REQ-LOW-lowering-069).

Passing the target itself is what a `VAR_IN_OUT` does, and it would be
simpler. But it differs from an output in three ways a program can observe:

- **Aliasing.** The callee would see its own writes through a global that is
  also the target.
- **Traps.** A trap would leave the target half written.
- **Conversion.** An output whose target has a wider type would be written at
  the parameter's width rather than converted, which needs the `Convert` the
  analyzer records.

Codegen reads a function's or method's outputs from its own output variables
after the call instead, which the flat variable table makes safe
(ADR-0046).

**REQ-LOW-lowering-092** An argument for a function's or method's
`VAR_OUTPUT` parameter is a `Ref` to a compiler-provided temporary of the
parameter's type, and once the call returns an assignment moves the output
from that temporary to its target: a store of the in-place call, or a
statement after a `Call` statement.

The value of a call with outputs has to wait while its outputs are stored.
A call of a function or method with outputs in an expression is an in-place
call: the call, then the store of each output in its target, of the value
the analyzer recorded for it, the call output a read of the output's
temporary. The expression goes on with the call's value where the source has
the call. `r := F(a, q => x)` assigns `r` the in-place call of `F`, whose store
moves `q` to `x`, converted as the analyzer recorded; `r := F(a, q => x) +
F(b, q => y)` adds two in-place calls. A call in the arguments of another is
in place in that argument, so it runs first. A variable that is both an
output's target and `r` ends with the result, since `r` is assigned last.

**REQ-LOW-lowering-172** A call of a function or method with outputs, in an
expression, lowers to a scalar in-place call: the call, passing a `Ref` to a
temporary for each output, then the store of each output the call assigns,
from its temporary to its target.

**REQ-LOW-lowering-174** An in-place call stands in its expression where the
source has the call, so the operands the source evaluates before the call
are evaluated before the call and its stores, and those after it after them
(REQ-LOW-codegen-120).

So `r := a + F(x := 1, n => a)` reads `a`, then calls `F` and stores its
output in `a`, then adds: `r` is the old `a` plus the result. A call with
outputs in a condition, a selector, a bound, a subscript or a function block
call's input is in place there too. A call whose function has an in-out that
is a string is not lowered yet (P9999). An input may be a string, passed as
any input is, and so may an output, stored by an `AssignStr` from its
temporary.

#### In-place calls

```rust
pub struct InPlaceCall { pou: PouId, args: Vec<Arg>, stores: Vec<Stmt> }

// ExprKind::InPlaceCall(InPlaceCall)                         the callee's result
// StrExprKind::InPlaceCall { call: InPlaceCall, result: VarId }  the string written to `result`
```

An in-place call is a call of a user-defined function or method that does
more than yield a value, held where the expression that uses it is
evaluated: a call with outputs, whose outputs are stored once it returns,
and a call of a function whose result is a string, which it writes to the
temporary its caller passes. It holds the call and the stores of the call's
outputs, so the expression runs all of it where the source evaluates the
call:

1. the arguments, in order, as a `Call`'s;
2. the call;
3. each store, in order;
4. the expression goes on with the call's result: the value the callee
   returned, or the string it wrote to `result`.

Each store is an ordinary `Assign`, `AssignBits`, `AssignStr` or `Copy` of
an output: its value is the temporary passed for the output, read whole,
converted or narrowed as the analyzer recorded for its target
(REQ-LOW-lowering-092). A store is never a statement that branches, loops or
leaves, so an expression that holds one still runs from start to end. A
string in-place call names the temporary it passes for the result
parameter, whose type gives the string its shape.

**REQ-LOW-ir-182** An in-place call passes its callee one argument for each
parameter, as a `Call` does. A scalar in-place call calls a function or
method with a value, and has that value's type.

**REQ-LOW-ir-183** Each store of an in-place call is an `Assign`,
`AssignBits`, `AssignStr` or `Copy` whose value is the whole of a place the
call passes by `Ref`, read through any conversions or narrowing.

**REQ-LOW-ir-184** A string in-place call calls a function that returns its
result through a result parameter, passes a `Ref` to the whole of a
temporary for it, names that temporary, and has the shape of the
temporary's type.

Lowering builds one for every call with outputs (REQ-LOW-lowering-172) and
every call of a function whose result is a string (REQ-LOW-lowering-179),
where the source evaluates the call. So the rules of the expression that
holds it decide when it runs, and how many times:

**REQ-LOW-lowering-180** An in-place call runs where, and as often as, the
source evaluates the call: in an `ELSIF` condition, only when the conditions
before it are false; in a `WHILE` or `REPEAT` condition, or the `TO` of a
`FOR`, on every iteration (REQ-LOW-lowering-066); in the selector of a
`CASE`, once (REQ-LOW-codegen-124); on the right of `AND_THEN` or `OR_ELSE`,
only when the left operand does not decide the result; and in the value of
an `AssignBits`, after the statement reads its place (REQ-LOW-codegen-185).

So a call in a `CASE` selector runs once, however many labels the `CASE`
tests (REQ-LOW-codegen-124).

The bytecode backend emits an in-place call where its expression is
evaluated (`compile_user_call.rs`, `compile_method.rs`):

1. a method's instance, with `FB_LOAD_INSTANCE`;
2. the inputs, a string copied into its parameter;
3. `STR_INIT` of a string result, in the callee's data region;
4. `CALL` or `METHOD_CALL`, which leaves the result on the stack: a value, or
   a string in a temporary buffer
   ([ADR-0052](../adrs/0052-temp-string-buffers-released-on-consume.md));
5. each store, the output read from the callee's own variable through a
   reference to it;
6. for a method, the instance beneath the result dropped.

No temporary has storage. The result stays on the stack while the outputs
are stored, and the backend's layout keeps each output in the callee's
variable until the callee is called again (ADR-0046), so the call passes no
reference for it. The operation that uses a string result consumes its
buffer: an `AssignStr` stores it, a
string function's operand is copied into a temporary slot, and a call's
argument into its parameter. Inside a function's body, the result parameter
reaches the string the backend keeps the result in
(`UserFunctionInfo::return_string_info`), and an output is the function's
own variable. The layout records where in the data region each `STRING` or
`WSTRING` output is (`UserFunctionInfo::string_outputs`).

The VM checks a `LOAD_VAR` against the scope of the body that runs it, and the
scope of a function block, method or function covers only its own variables,
not the callee's. A `LOAD_INDIRECT` is checked against the program instance's
scope, which covers them, and against the object table, where the backend
lists the callee's variable (REQ-PMM-codegen-022), as it is for a
`VAR_IN_OUT` argument. So a store
reads a scalar output through a reference to the callee's variable, in every
body, the program's included. A string output is in the data region, which
has no scope, and is read directly.

**REQ-LOW-codegen-175** The bytecode backend emits an in-place call where
its expression is evaluated: its inputs, `STR_INIT` of a string result, `CALL` or
`METHOD_CALL`, then each store, with the result on the stack throughout. It
gives no result or output temporary storage of its own.

**REQ-LOW-codegen-234** The bytecode backend reads a scalar output of a
function or method, to store it, as `LOAD_CONST_I64` of the index of the
callee's variable that holds it, then `LOAD_INDIRECT`, in the body of a
program, function block, method or function alike.

A method is called like a function whose first parameter is its instance, and
the first argument of the call is a `Ref` to the receiver. `inst.m(a)` passes
`inst`; `THIS^.m(a)` passes the caller's own instance, `this^`; and
`SUPER^.m(a)` calls the base type's method with that same receiver. Each of
these is resolved statically, as the first phase of
[ADR-0041](../adrs/0041-staged-method-and-interface-dispatch.md) resolves
`inst.m(a)`. A call through `THIS^` of a method that a block extending the
calling block overrides would run the override on an instance of that
block, which takes dynamic dispatch, so analysis reports it as not
implemented (P9999).

A property is sugar. Reading `inst.P` calls its `GET` accessor, and writing
`inst.P := v` calls its `SET` accessor, each lowered as a method call on
`inst`, so the lowered program has no property node.

**REQ-LOW-lowering-076** The first parameter of a method is its instance
parameter, and the first argument of every call to a method is a `Ref` to the
receiver's place, except a call through an interface (see
[Calls through an interface](#calls-through-an-interface)).

A method's POU records the function block it belongs to from when it is
made, so a backend knows a method's body and calls as the block's. Its body
reaches the block's fields through its instance parameter, as the block's
body does, and its own parameters, locals and result as a function's are.
A call whose result is used is a `Call` expression. One whose result is not
used is a `Call` statement, which discards the result, if the method has
one. A method without a result is called only by a statement. A call with
outputs is lowered as a function's is (REQ-LOW-lowering-092,
REQ-LOW-lowering-172): in an expression it is an in-place call, and a `Call`
statement is followed by the stores of its outputs.

**REQ-LOW-lowering-187** A method whose result is an array or a structure is
declared without a result, and the variable named after it is a variable of
its body. No call reads such a result: assigning one is P2037, so a call of
the method is a statement, which discards it.

The bytecode backend calls such a method with `METHOD_CALL`, which returns
the slot of the result variable, and the statement drops it with the
instance. The backend compiles no write or read inside the result in the
method's body either, so no program sees the result.

**REQ-LOW-ir-173** A `Call` statement passes its callee one argument for
each parameter, as a `Call` expression does, and discards the callee's
result. A method's first parameter is a non-null reference to an instance of
the function block the method belongs to, and a `Ref` to an instance of a
block that extends it passes for it, as for any parameter that refers to a
function block instance.

Not lowered yet, and so reported as P9999:

- a call of a method with an in-out that is a string or an aggregate, or
  with a result that is a string (REQ-LOW-lowering-079). A method whose result
  is an aggregate is lowered (REQ-LOW-lowering-187).

The bytecode backend emits a method's call: the receiver's
instance pushed with `FB_LOAD_INSTANCE`, each input, a string copied into
the method's parameter as for a function, then `METHOD_CALL`,
which copies the instance's fields in and out around the body. The call
leaves the instance beneath the result, which the backend drops once the
outputs are stored. It calls a method only on a receiver its layout keeps
as a variable, so a call on any other instance, such as one declared inside a
function block, is not supported yet (P9999). A method's outputs, strings included, are read from the
method's own variables, as a function's are, and a method's body is asked
for its statements as any other body is.

`FB_CALL` and `METHOD_CALL` count a block's fields by a byte, and
`FB_LOAD_PARAM` and `FB_STORE_PARAM` name one by a byte. The layout that
lays out a block's fields rejects a block with more fields than that,
whatever calls or reads it.

**REQ-LOW-codegen-191** The bytecode backend reports a function block with
more than 255 fields, its inputs, outputs and internal variables together, as
P9997, a limit of its format.

A call of a method the receiver's block inherits is a call of the method of
the block that declares it, as the analyzer resolves it (ADR-0041), with a
`Ref` to the receiver first, which passes for that block's instance
parameter when the receiver's type extends it (REQ-LOW-ir-173).

**REQ-LOW-lowering-177** A call of a method that the receiver's block
inherits from a block its lowered type extends is a `Call` of that block's
method, with a `Ref` to the receiver first.

The bytecode backend finds an inherited method in the layout of the block
that declares it, and pushes the derived instance. Its layout of a block's
fields, the copy slots `FB_CALL` and `METHOD_CALL` copy an instance through,
puts its base's first, in the order the base's layout puts them, then its own
inputs, outputs and locals. So the copy slots of the method's block are the
first of the derived instance's, and `METHOD_CALL` copies the fields the
method's block declares from the start of the derived instance, and back on
return, leaving the fields the derived block declares as they were.

**REQ-LOW-codegen-178** The bytecode backend emits a call of a method a block
inherits, from a block that declares fields or from one that declares none,
on an instance of the derived block.

**REQ-LOW-lowering-221** A call through `THIS^` or `SUPER^` in the body of a
function block or a method is a `Call` of the method it resolves to, with a
`Ref` to the instance the body runs on first, `this^`. Through `THIS^` the
method is the one the calling block declares, or else the nearest block it
extends; through `SUPER^`, the one the block the calling block extends
declares, or else the nearest block that one extends.

The bytecode backend runs a body with its instance's fields in the copy
slots of its block, and the instance in the data region holds them only
once the body returns, so a call on the instance the body runs on copies no
field: the method runs on the copy slots the body reads and writes. The VM
lets a body reach the slots of its block's run of the variable table only,
so the backend lays out each block's run to hold its copy slots, its
`VAR_TEMP`, the slots of each of its methods, and a copy of each method it
inherits that one of its bodies calls on the instance it runs on, and every
body of the block spans the whole run. A copy of an inherited method is the
method's body compiled against the inheriting block's slots: each field of
the method's block is the inheriting block's copy slot at the same position,
and the copy's own variables take slots, and its strings runs of the data
region, of their own. The copy reaches whatever a field holds as the
inheriting block's body does: an array, a structure, a string or an
instance, through that block's copy slot of the field. It takes a scratch
slot of its own where its method takes one (REQ-LOW-codegen-220). A copy
calls the inheriting block's copies of the methods it calls on its instance,
which are laid out too.

**REQ-LOW-codegen-222** The bytecode backend emits a call on the instance
the calling body runs on, of a method of the calling block or of its copy of
a method it inherits, as `METHOD_CALL` of that method or copy that copies
no field. A copy is laid out for a method whose variables and result are
each an elementary value or a string; a call on the instance the calling
body runs on of any other inherited method is not supported yet (P9999).

#### Calls through an interface

An interface value refers to one function block instance whose concrete type
implements the interface. Every implementer is in the program the compiler
sees: compatibility libraries are merged before analysis, and there is no
separate compilation. So a call through an interface goes one of two ways:

- **One possible type.** The analyzer finds the concrete types each interface
  variable can hold, following the instances assigned or passed to it.
  Where only one is possible, lowering gives the variable the type of a
  nullable reference to that function block. A call through it is then a
  direct method call on the instance the reference points at. One type can
  still mean many instances, so the receiver is still found at run time. The
  analyzer makes this decision, because it decides whether a program that
  needs dynamic dispatch is reported when dynamic dispatch is not enabled.
- **Several possible types.** The call is a `Call` whose callee is
  `Callee::Interface`. It carries the interface value and, for every concrete
  type the value can hold, that type's method. Lowering makes that list from
  the whole program. The arguments do not include a receiver; the receiver is
  the instance the value refers to.

What the call means is the same on every target: the method of the value's
concrete type runs with the value's instance as its receiver, and a call
through a null interface value traps. How it dispatches is the backend's
choice. For the bytecode VM, pull request 1870 proposes reading the instance
and its type from a table in the container, then branching to a direct call.
A native backend might use a switch or a table of functions. The lowered
program fixes the meaning and the list of implementers, and leaves the
mechanism to each backend.

An interface value is made from an instance place (`InterfaceOf`). Assigning
it to a variable of an interface that it extends copies it unchanged. Two
interface values are equal when they refer to the same instance, and `Null`
is the null interface value. Analysis rejects an assignment that converts
downward. `__QUERYINTERFACE` and `__QUERYPOINTER` are out of scope (see
[Scope](#scope)).

**REQ-LOW-analyzer-107** For each call through an interface, analysis records
the concrete types the interface value can hold, or that it can hold only one.

**REQ-LOW-lowering-104** An interface variable whose value can hold only one
concrete type has the type of a nullable reference to that function block. A
call through it lowers to a direct method call whose first argument is a `Ref`
to the place the reference points at, so a null value traps there
(REQ-LOW-codegen-088).

**REQ-LOW-lowering-105** Any other call through an interface lowers to a
`Callee::Interface` that lists, for every concrete type the value can hold,
the method that implements the called method.

**REQ-LOW-codegen-106** A call through an interface runs the method of the
value's concrete type with the value's instance as its receiver, and traps
when the value is null.

`Intrinsic` is an enum with one variant per operation the compiler implements
itself, at each set of operand types it takes: the standard functions of
IEC 61131-3 and the extensions ADR-0042 admits. It is defined in `ironplc-ir`
(see [Position in the Pipeline](#1-position-in-the-pipeline)). The analyzer
owns the table of built-in function signatures, and each `FunctionSignature`
for a built-in function names its `BuiltinFunction`: which function, not at
which types. Lowering maps that function and the operand types the analyzer
recorded to one `Intrinsic`. No stage after the analyzer matches a function's
name.

Each variant names one operation at one set of operand types: `SqrtF32` and
`SqrtF64`, not `Sqrt` with the type left to the call, and `ConcatString` and
`ConcatWString` for the two encodings. A combination the language does not
allow, such as the square root of an integer, therefore cannot be written. That
is Goal 2 applied to intrinsics, and the choice
[ADR-0004](../adrs/0004-separate-type-families-over-polymorphic-opcodes.md)
made for the VM's opcodes. With the exhaustive match of REQ-LOW-codegen-074, a
backend that compiles handles every combination. `MUX` takes two or more
inputs after its selector, so its last parameter repeats: `MuxF64` is one
operation on `LREAL`s, whatever the number of inputs. The analyzer resolves a
generic function such as `ADD` on `ANY_NUM` to one type before lowering sees
it.

**REQ-LOW-ir-145** Each `Intrinsic` variant names one operation at one set of
operand types, and a call's arguments have exactly the types its variant
names.

**REQ-LOW-analyzer-070** Every built-in function signature in the
`FunctionEnvironment` identifies its `BuiltinFunction`.

**REQ-LOW-lowering-147** Lowering maps each call of a built-in function to the
one `Intrinsic` variant for its `BuiltinFunction` at the operand types the
analyzer recorded, with a match that has no wildcard arm. A combination with no
variant is P9999.

**REQ-LOW-lowering-206** A call of the extensible `MIN` or `MAX` with three or
more inputs lowers to its two-input `Intrinsic` folded from the left, each
input at the type the call computes at, so `MAX(a, b, c)` is
`max(max(a, b), c)`, as the function form of an operator folds.

**REQ-LOW-lowering-209** A call of the extensible `CONCAT` with three or more
inputs lowers to its two-input `Intrinsic` for the encoding of its strings,
folded from the left, so `CONCAT(a, b, c)` is `concat(concat(a, b), c)`. Each
call has room for every code unit of the strings it joins
(REQ-LOW-lowering-167).

**REQ-LOW-lowering-071** A call's arguments correspond one to one, in order, to
the callee's parameters: its instance parameter, its result parameter and its
declared parameters, each where it has one.

**REQ-LOW-lowering-072** Each argument's class and type match its parameter's:
`Value` at the parameter's operation type, `Str` at its encoding, `Copy` from a
place of its type, `Ref` to a place of its type. A place of a type of the same
shape, as an alias of the type has, is a place of its type here: a
`VAR_IN_OUT` of a `DINT` takes a variable of a type declared as `DINT`, and
the reverse.

**REQ-LOW-lowering-075** An argument for a `VAR_INPUT` parameter of an array,
structure or function block type is a `Copy`, and an argument for a
`VAR_IN_OUT` parameter is a `Ref`.

A scalar `VAR_INPUT` of a function or method is a variable of the callee,
which the call stores its argument in. A value stored narrower than its
operation width is narrowed to that width (REQ-LOW-lowering-046), and so is
one passed for an input of such a type: the caller narrows it, unless it
already fits. `F(i + 1)` of a function declaring `x : INT` passes
`(truncate 16 (add i32s (read i32s v0) (const i32s 1)))`, and `F(i)` of an
`INT` `i` passes `(read i32s v0)`. Narrowing in the caller, rather than in
the callee as it starts, means a parameter never holds a value outside its
type's range, which a store that reads it assumes (REQ-LOW-lowering-046),
and leaves a backend nothing to narrow. A function block's input is a field
of its instance, stored by an assignment before the call, so it is narrowed
as any store is.

**REQ-LOW-lowering-212** A `Value` argument for a parameter whose type is
stored narrower than its operation width is a `Truncate` to that width, a
`Const` within the parameter's range, or a `Read` of a place whose type's
range lies within it.

A formal call of a function may omit a `VAR_INPUT`, which starts from its
initial value ([Call Binding](call-binding.md), "Omitted inputs"). The
analyzer's normal form leaves the input out, and the call still passes an
argument for every parameter: the constant the input's completed
initializer gives, as the prologue reads a local's. A reference initialized
to a variable is not lowered yet (P9999).

**REQ-LOW-lowering-210** The argument for a `VAR_INPUT` a function call omits is a constant of the value its declaration starts with: `F(b := x)` of a function declaring `a : DINT := 7` and `b : DINT` passes `(const i32s 7)` for `a`, and one declaring `s : STRING := 'hi'` passes the string `'hi'` for `s`.

An array, a structure or a function block instance is passed as a `Copy` of
a place (REQ-LOW-lowering-075), and a call is an expression, which runs no
statement before it. So an omitted input of one of those types is a copy of
a variable of the calling body, which the body's prologue stores the value
the input starts with in, as it stores a `VAR_TEMP`'s. Nothing else writes
the variable, and the callee writes only its copy, so it holds that value at
every call that copies it. An input of a standard function that `SEL` or
`MUX` omits is stored where the selection stores the input it selects, by
the arm that selects it, as an initial value is. A value that names a
variable or holds an expression is not lowered yet (P9999): its names are
those where the input is declared, not where the call is.

**REQ-LOW-lowering-211** The argument for a `VAR_INPUT` of a structure type a function call omits is a `Copy` of a variable of the calling body, whose prologue stores the value the input's declaration starts with: `r := F(n := 2)` of a function declaring `p : Point := (y := 5)`, with `Point`'s `x` defaulting to 1, passes `(copy v5)`, and `main`'s prologue stores 1 in `v5.f0` and 5 in `v5.f1`.

**REQ-LOW-lowering-073** A behaviour policy
([ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md))
selects among `Intrinsic` variants, or among the variants of a standard
function block, during lowering; a backend receives no policy options.

An operation with a policy has one variant for each set of operand types,
which carries the alternative lowering selected: `StringToI32(ParsePolicy)`
reads a `DINT` as the `ParsePolicy` it names says, and a backend's match on it
names every alternative; `BcdToIntU8(InvalidDigit)` and
`IntToBcdU8(DigitOverflow)` carry the BCD policies the same way, and
`ShrI32(NegativeShift)` that of a negative right shift. A standard
function block with a policy carries the
alternative the same way: `StandardFunctionBlock::FTrig(FirstCall)` says
whether the block's first execution with `CLK` `FALSE` is an edge.

**REQ-LOW-codegen-074** The bytecode backend maps `Intrinsic` to a `func_id`
with a match that has no wildcard arm, so adding a variant fails to compile
until the backend handles it.

#### Standard function blocks

The standard function blocks are `TON`, `TOF`, `TP`, `SR`, `RS`, `R_TRIG`,
`F_TRIG`, and the counters `CTU`, `CTD` and `CTUD`, each with a form for every
integer width it takes (`CTU_INT` to `CTU_ULINT`). Today the bytecode VM runs
them natively ([ADR-0003](../adrs/0003-plc-standard-function-blocks-as-intrinsics.md)),
and what each does is stated only by the VM's own code (`vm/src/intrinsic.rs`).
A second backend would need a second implementation of every one, which is
the duplication this design exists to remove.

What kept a block out of reach of the lowered program was time: a timer reads
the time of the round, which no source program can name. `RoundTime` gives
lowering that time. So lowering lowers each standard function block the
program uses to an ordinary function block of the lowered program: a POU and
a type, as for a block the program declares. The block's hidden state is
among its fields as synthesized fields (see
[Synthesized state](#synthesized-state)), and a timer reads `RoundTime`. A
call is an `FbCall` like any other.

No backend sees a standard function block, so none implements one, and the
lowered program has no name for one. Each counter's forms come from one
template in lowering, generated for each width the program uses.

**REQ-LOW-lowering-077** Lowering lowers every standard function block the
program uses to a function block POU of the lowered program, and no node of
the lowered program names a standard function block.

The lowered blocks start from what the bytecode VM's intrinsics do today, so
the move changes no program. Each counter counts in its own width and
saturates at its type's bounds ([Counter Widths](counter-widths.md)), as a
lowered counter, which computes at its own width, does.

**REQ-LOW-codegen-078** For every standard function block, the block lowering
generates leaves the instance's visible fields with the values the bytecode
VM's intrinsic leaves, for the same inputs and round times.

### 3.9 Invariants by construction

The fields of `Expr`, `StrExpr`, `Place` and `Stmt` are private to
`ironplc-ir`. Nodes are built through its constructors, which check the
requirements above and return an internal error when one is violated. The
constructors are public, so `ironplc-lowering` and the target-neutral passes
of [Optimization](#10-optimization) can call them, but they are the only way
to build a node.

**REQ-LOW-ir-080** A lowered node can be constructed only through the
constructors of `ironplc-ir`.

**REQ-LOW-ir-081** A constructor that receives operands violating a
requirement of this section returns a P9998 diagnostic that names the
constructor; it does not build the node.

This puts the invariants in one place, upstream of every backend. A backend
relies on them without re-checking, which is what lets its matches be total.

A loop is opened before its body is built and closed by building the `Loop` or
`For` from it. Only the open loop makes an `Exit` or `Continue` naming it, and
closing the loop checks that each one it made is inside its body, so
REQ-LOW-lowering-062 holds by construction.

**REQ-LOW-lowering-082** `ironplc-ir`, `ironplc-lowering` and every backend's code
over the lowered program deny `clippy::wildcard_enum_match_arm`, so a match over
a lowered enum names every variant.

A backend crate denies the lint at its root, as `ironplc-codegen` does in
`src/lib.rs`. The lint does not see a wildcard inside a tuple or
slice pattern, such as the last arm of `match (op, ty, width) { ..., _ => None }`.
Such a match is split into one exhaustive match per enum, which leaves a
wildcard only over a number or a slice length.

### 3.10 Meaning of operations

A lowered operation means the same on every target. Where a target's own
instruction does something else, the backend emits what makes up the
difference; the lowered program does not change. The rules below start from
what the bytecode VM does today (`vm/src/vm.rs`, `vm/src/builtin.rs`), so that
moving onto the lowered program changes no program. The rules, not the VM, are
the reference: the VM has defects of its own, and where a rule turns out to
record one, the rule is corrected and every backend follows. Each rule is
checked by running a program, so each belongs to the end-to-end suite that
every backend runs.

**REQ-LOW-codegen-083** Integer `Add`, `Sub`, `Mul` and `Neg` wrap at the
operation width, in two's complement.

**REQ-LOW-codegen-084** Integer `Div` rounds toward zero, and `Mod` takes the
sign of the dividend. Both trap when the divisor is zero. A signed `Div` of the
most negative value by -1 gives the most negative value, and the matching
`Mod` gives 0.

**REQ-LOW-codegen-085** Real operations follow IEEE 754 with rounding to
nearest. A real division by zero gives an infinity or a NaN and does not trap,
and every comparison with a NaN operand is false except `<>`, which is true.

**REQ-LOW-codegen-086** A `Convert` from a real to an integer truncates toward
zero and saturates at the range of its operation type; a NaN converts to 0. A
`Convert` from an integer to a real rounds to nearest. Between integer
operation types, a `Convert` to a wider type sign-extends a signed operand and
zero-extends an unsigned one, a `Convert` to a narrower type keeps the low 32
bits, and a change of signedness alone keeps the bits. A `Convert` from a
`BOOL` gives 1 for `TRUE` and 0 for `FALSE`.

**REQ-LOW-codegen-087** A `Truncate` keeps the low `bits` bits of its operand,
then sign-extends them for a signed type and zero-extends them for an unsigned
one (ADR-0001; narrowing wraps, ADR-0049).

An explicit conversion from a real to a narrow integer type rounds the real
(REQ-LOW-lowering-213), then is a `Convert` followed by a `Truncate`, so
`REAL_TO_INT(40000.0)` is -25536, as it is today.

**REQ-LOW-codegen-214** An explicit conversion from a real to a type that is
not a real rounds to the nearest integer, and a value halfway between two
integers to the even one, before it converts: `REAL_TO_INT(3.7)` is 4,
`REAL_TO_INT(2.5)` is 2 and `REAL_TO_INT(-3.5)` is -4. IEC 61131-3:2003
requires this of a conversion to a signed integer (Table 22, footnote b), and
leaves a conversion to an unsigned integer, a bit string, a duration, a date
or a time to the implementation; IronPLC rounds those the same way, so that
`TRUNC`, which truncates toward zero (footnote c), is the one function that
truncates. A NaN still converts to 0 and an out-of-range value still
saturates, as REQ-LOW-codegen-086 says.

**REQ-LOW-codegen-088** A place reached through a `Deref` of a nullable
reference that holds `NULL` traps when it is evaluated, whether it is then
read, assigned or passed by reference. A `Deref` of a non-null reference never
traps.

**REQ-LOW-codegen-099** An `Index` traps when the position its subscripts give,
counted across all of the array's dimensions, lies outside the array
([ADR-0023](../adrs/0023-array-bounds-safety.md)).

The run-time check is on that flat position, as ADR-0023 chose. It keeps every
access inside the array, but a combination of subscripts that is out of range
in one dimension and still lands inside the array does not trap: `a[0, 5]` on
`ARRAY[1..3, 1..4]` is the first element. Analysis reports a constant
subscript outside its dimension (REQ-LOW-analyzer-095). Checking every
subscript against its own dimension at run time would catch the rest, and
ADR-0023 leaves that as a future enhancement. An `Index` keeps one subscript
per dimension, so the lowered program can express either check, and changing
this requirement changes every backend at once.

An array of arrays is checked as the array it flattens to (ADR-0023), so the
same holds across its `Index` projections: `rows[1][4]` on `ARRAY[1..2] OF
ARRAY[1..3] OF DINT` is `rows[2][1]`, as `m[1, 4]` on `ARRAY[1..2, 1..3] OF
DINT` is `m[2, 1]`. A check of each subscript against its own dimension
would catch both at once.

How a backend turns subscripts into an address, through the flat position and
the stride, is its own layout. That is what keeps the check safe: the
component that computes the address is the one that checks the position.
[ADR-0054](../adrs/0054-explicit-element-stride-in-array-descriptors.md)
gives the bytecode VM an explicit stride for that reason, so that codegen
never hands the VM an address it has not checked. The lowered program carries
subscripts, never an address or a flat position, so no backend receives an
address it did not check.

Every subscript is a 32-bit signed integer, a `DINT`. The analyzer converts a
subscript of another type to `DINT` (see [Implicit Conversions](implicit-conversions.md)),
so a 64-bit subscript is narrowed, and no backend indexes at 64 bits. No
program IronPLC targets needs an array of more than 2^31 elements, and 64-bit
index arithmetic is slow on the 32-bit targets a PLC runtime often has. The
analyzer rejects a `BOOL` subscript (P4086) and an untyped real literal
subscript (P4094), so neither reaches a backend.

**REQ-LOW-lowering-161** The subscripts of an `Index` are of type `DINT`.

A plain conversion to `DINT` wraps, so a subscript outside the range of
`DINT`, such as a `UDINT` of 4,294,967,295, would become another position,
here -1, and on an array whose bounds include it would select an element
rather than trap. So the conversion of a subscript is checked. Where a
subscript's type holds values `DINT` does not (`UDINT`, `LINT`, `ULINT`,
`DWORD`, `LWORD`), the analyzer records its conversion as a checked one, and
lowering translates that into a `ConvertChecked`. A narrower subscript type
converts exactly and needs no check. The bytecode VM checks such a subscript
with a builtin that traps `V4007` on a value outside the range of `DINT`.

**REQ-LOW-analyzer-162** Analysis records the conversion to `DINT` of a
subscript whose type holds values outside the range of `DINT` as a checked
conversion, and of any other subscript as an ordinary one.

**REQ-LOW-lowering-163** Lowering translates a checked conversion into a
`ConvertChecked`, and an ordinary one into a `Convert`.

**REQ-LOW-codegen-164** A `ConvertChecked` whose operand lies outside the
range of its type traps, as a subscript out of bounds does, and selects no
element: a `UDINT` subscript of 4,294,967,295 traps on `ARRAY[-3..100]`.

**REQ-LOW-codegen-165** After a `Copy`, every element or field of its
destination holds the value the same element or field of its source held
before it, and the source is unchanged. The destination has storage of its
own: a later store to it leaves the source as it is. A `Copy` of a place to
itself changes nothing. The bytecode backend does not meet this yet for a
structure or array field of a function block instance that holds a string,
or for a function block variable of a function, function block or method
body other than a field that holds an instance, which no program reads
inside (see [Statements](#37-statements)).

**REQ-LOW-codegen-193** The bytecode backend copies a whole array or
structure into the one a reference refers to, `p^ := z`, with
`COPY_REGION_DEREF` through the reference `p` holds. The destination is sized
by the descriptor of the array or structure type `p` refers to, which `p`'s
declaration registers.

**REQ-LOW-codegen-204** The bytecode backend copies a whole array or
structure into or out of a structure or array field, to any depth of
structure fields, of a structure its layout keeps as a region, `r.tl := q`
and `q := r.br`, with `COPY_REGION`. The field is the run of the
structure's region it takes: its offset is the structure's plus the
field's, and the destination is named by the structure's scratch slot,
which first takes the field's offset. The field is sized by the descriptor
of its type, which the structure's declaration registers.

**REQ-LOW-codegen-205** The bytecode backend copies a whole array or
structure into or out of an element of an array of structures its layout
keeps as a variable, or as a field of a structure it keeps as a region, or
into or out of a structure or array field of such an element, to any depth
of structure fields, `ps[i] := q`, `q := ps[i]` and `ps[i].tl := q`, with
`COPY_REGION`. The element is the run of the array's slots its subscripts
give: the flat index of the subscripts, counted in slots, is first checked
to lie in the array, so a subscript outside it traps as an `Index` does
(REQ-LOW-codegen-099) before anything is copied; its offset is then the
array variable's plus the element's and the field's, and the destination
is named by the scratch slot of the array's variable, which first takes
that offset. The value is sized by the descriptor of its type, which the
declaration of the array's variable registers. An element of an array of
structures that an element of another holds, `qs[i].ps[j]`, is copied as
REQ-LOW-codegen-218 says.

An array of arrays, `rows : ARRAY[1..2] OF Row` where `Row` is
`ARRAY[1..3] OF DINT`, is laid out as the array it flattens to, as
ADR-0023 lays out a nested array: its dimensions are the outer array's
followed by the inner array's, to any depth, and its element is the
innermost element. A place in it carries one `Index` per array, outermost
first, so `rows[1][2]` is two `Index` projections; the backend reads them
together as the one position they give.

**REQ-LOW-codegen-215** The bytecode backend lays out an array of arrays as
the multi-dimensional array it flattens to
([ADR-0023](../adrs/0023-array-bounds-safety.md)), and addresses an element
of an inner array, `rows[i][j]`, by the subscripts of each of its `Index`
projections together. The position they give is checked against the whole
array, as REQ-LOW-codegen-099 says.

**REQ-LOW-codegen-216** The bytecode backend copies a whole array into or
out of an inner array of an array of arrays its layout keeps as a variable,
or as a field of a structure it keeps as a region, `rows[i] := row`,
`row := rows[i]` and `rows[i] := rows[j]`, with `COPY_REGION`. The inner
array is the run of the array's elements its outer subscripts select: their
flat index is first checked to lie in the array, so a subscript outside it
traps before anything is copied, and the destination is named by the
scratch slot of the array's variable, or of the structure that holds it,
which first takes the inner array's offset. An inner array of STRING is the
run of the strings they select, each string the size of its region
([ADR-0054](../adrs/0054-explicit-element-stride-in-array-descriptors.md)),
and any other inner array the run of the slots they select. The inner array
is sized by the descriptor of its type, which the declaration registers.
An inner array that an element of an array of structures holds,
`recs[i].m[j]`, is copied as REQ-LOW-codegen-218 says.

**REQ-LOW-codegen-218** The bytecode backend copies a whole array or
structure into or out of one that its layout reaches through more than one
array, to any depth, with `COPY_REGION`: an inner array of an array of
arrays that an element of an array of structures holds,
`recs[i].m[j] := row`, and an element of an array of structures that an
element of another holds, `qs[i].ps[j] := p`. The variable whose region
holds the outermost array holds the rest too, so the value is a run of
that region: its offset is the variable's, plus the offset the subscripts
of each array give and the offset of each field between them. The
subscripts of each array are checked against that array before anything
is copied, as each `Index` is (REQ-LOW-codegen-099): `recs[1].m[3]`, where
`m` is `ARRAY[1..2] OF Row`, traps even though the position lies inside
`recs`. The destination is named by the scratch slot of that variable, and
the value is sized by the descriptor of its type, which the variable's
declaration registers.

**REQ-LOW-codegen-089** An `Intrinsic` means what the IEC 61131-3 standard
function means, with these choices where the standard leaves room: the count
of `SHL` and `SHR` is taken modulo the operation width, `SHR` fills with
zeros, except that of a negative signed integer does what the policy its
variant names says (REQ-BS-codegen-002), `EXPT` of a signed integer base by a negative exponent traps while
`EXPT` of unsigned integers reads its exponent as unsigned and never traps,
`ABS` of the most negative value of its operation type wraps to that value, and
`LIMIT(MN, IN, MX)` is `MIN(MAX(IN, MN), MX)`, so `MX` when `MN` is greater
than `MX`, and `MUX` clamps its selector to its inputs, so a selector below
zero gives the first input and one past the last gives the last. Of reals,
`MIN` and `MAX` give the other input when one is NaN, and `LIMIT` gives NaN
when any input is. `BCD_TO_INT` decodes each four bits of its operand's width
as a digit, and `INT_TO_BCD` encodes its operand's bits of its width, read as
an unsigned integer, so `INT_TO_BCD` of a `SINT` of -1 encodes 255; what each
does with four bits above 9, or with more digits than the bit string holds, is
the policy its variant names (see
[behavior-policies.md](behavior-policies.md#third-application-bcd-conversions)).
`LEN` counts
the code units of its string, and `FIND` gives the 1-based position, in code
units, of the first occurrence of its second string in its first, or 0 when
there is none or the second string is empty. `CompareString` and
`CompareWString` give -1, 0 or 1 as their first string is less than, equal to
or greater than their second: the first code unit that differs decides, by
its value, and a string that is a prefix of the other is less. Of the other
string functions,
a negative length counts as 0 and a length past the end of the string stops
at its end; a position of `MID`, `DELETE` or `REPLACE` below 1 counts as 1,
one of `INSERT` below 0 as 0, and a position past the end as the end. A
conversion from a `STRING` reads a number as the policies its variant names
say, and the number is one its target type holds; a conversion to a `STRING`
writes an integer's decimal digits, after a `-` when it is negative, and a
`REAL` or `LREAL` as the shortest decimal that reads back as it, without an
exponent.

**REQ-LOW-codegen-236** A conversion of a time or a date to a `STRING` writes
its literal, the same under every profile: the short keyword (`T#`, `LTIME#`,
`TOD#`, `D#`, `DT#`); for a duration, a `-` when it is negative, then each
unit that is not zero, largest first and in lower case (`d`, `h`, `m`, `s`,
`ms`, and `us` and `ns` for an `LTIME`), or `0ms` (`0ns`) when it is zero;
`hh:mm:ss.sss` for a time of day; `yyyy-MM-dd` for a date; and
`yyyy-MM-dd-hh:mm:ss` for a date and time. The text is the one
[twincat-time-to-string.md](library-interfaces/twincat-time-to-string.md)
establishes, which IEC 61131-3 allows; where that spec does not establish a
case (zero units, zero, days in a `TIME`, `.000`), the text is IronPLC's
choice.

**REQ-LOW-codegen-233** A conversion to a `STRING` writes the whole text of
its number into its result and cuts it only at the result's capacity: the
text of an `LREAL` of 1e300 is 301 digits, and the result holds as many of
them as its capacity does.

A real function such as `SIN` or `EXP` is computed with the target's own
primitive: Rust's `f64` methods on the bytecode VM (`vm/src/builtin.rs`), and
an LLVM intrinsic or the platform's math library on a native target. Results
can differ between targets in the last bits. So backends are compared with a
near check for real values, not bit for bit (REQ-LOW-codegen-132).

**REQ-LOW-codegen-217** A `Store` evaluates its value once, stores it in its
variable, and is that value: a `Read` of the variable after it gives the same
value, until something stores there again.

**REQ-LOW-codegen-096** Every `RoundTime` evaluated during one round has the
value the host gave that round.

A trap faults the whole bytecode VM today: no later statement runs, no later
task in the round runs, and the VM does not resume (`run_round`, `VmFaulted`).

**REQ-LOW-codegen-097** A trap ends the round: no statement after it runs, and
no program instance after it in the round runs.

**REQ-LOW-codegen-098** Every trap is a division by zero, a negative exponent,
a right shift of a negative integer, a null dereference, a call through a null interface value, a subscript out of
bounds, a string that does not convert or a watchdog timeout, and a backend
reports each under the problem code the bytecode VM gives it (V4001 to V4006,
V4011, and the code chosen for a call through a null interface value when the VM
implements one).

After a trap, every variable keeps what was written to it before the trap,
including the fields of an instance whose body was running
(REQ-LOW-codegen-038; see [Instance fields](#instance-fields)).

The program instances of a round run one at a time, each to completion, as the
bytecode VM's cooperative scheduler runs them (`vm/src/scheduler.rs`). The
lowered program assumes it. Two bodies that ran at once would race on the
globals they share, and the memory model of a native target, LLVM's among
them, makes such a race undefined rather than merely unordered. Tasks that
preempt each other are out of scope (see [Scope](#scope)). If they come,
lowering, which knows which program instance runs in which task and which
globals each POU reaches, is where a copy of each shared global per task, or
an atomic access to it, would be decided.

These rules make every operation total: for every operand, an operation either
gives the result stated above or traps. A backend never maps an operation to a
target instruction whose result is undefined for an operand the lowered program
can supply. Where a target's instruction differs, the backend emits the
difference.

A native WebAssembly instruction differs from these rules in three places, and
a WebAssembly backend emits the difference: `i32.div_s` traps on the most
negative value divided by -1, `i32.trunc_f32_s` traps on a NaN or an
out-of-range value where `i32.trunc_sat_f32_s` does not, and address 0 is
readable memory, so a null check is explicit.

LLVM differs in more places. Where it differs, its result is undefined rather
than a trap, so its optimizer may assume the case never happens and miscompile
a program that reaches it:

- `sdiv` and `srem` are undefined for a zero divisor and for the most negative
  value divided by -1. An LLVM backend guards both (REQ-LOW-codegen-084).
- `fptosi` and `fptoui` give poison for a NaN or an out-of-range value.
  `llvm.fptosi.sat` and `llvm.fptoui.sat` give what REQ-LOW-codegen-086
  requires.
- A shift by the operand's width or more gives poison, so the count is reduced
  modulo the width first (REQ-LOW-codegen-089).
- Integer operations carry no `nsw` or `nuw` flag, because they wrap
  (REQ-LOW-codegen-083). Real operations carry no fast-math flag, `<>` is
  `fcmp une`, and every other comparison is ordered (REQ-LOW-codegen-085).
- A load or store through a null or out-of-bounds address is undefined, so the
  null and bounds checks of REQ-LOW-codegen-088 and REQ-LOW-codegen-099 are
  explicit branches.
- LLVM may assume that a function marked `mustprogress` eventually returns or
  performs a volatile, atomic or I/O operation. A `FOR` whose bound is the
  largest value of its control variable's type never ends
  (REQ-LOW-lowering-066), so an LLVM backend does not mark functions
  `mustprogress`.
- `llvm.sin` and its siblings call the target's math library, and LLVM may
  fold a call with a constant operand using the build machine's library. The
  results are compared between backends with the near check of
  REQ-LOW-codegen-132.

## 4. Decisions

A decision whose outcome can make a program invalid is made by the analyzer and
recorded in the analyzed `Library`, because analysis is where `check` and the
language server look for problems. A decision no valid program can get wrong
is made by lowering. Each table's middle column is where the decision is made
today.

**Decisions the analyzer makes and records**

| Decision | Made today in | Recorded as | In the lowered program |
|---|---|---|---|
| Type of an untyped literal | The analyzer (ADR-0056); the literals of a completed initializer are written at the type they are stored as ([Initial Values](initial-values.md)) | The literal's `expr_type`, as `ExprType::Inferred` | A `Const` of that type |
| Implicit conversion | The analyzer for operands, assigned values, the arguments of functions, methods and function block calls, loop bounds, the results of calls and dereferences, subscripts, shift counts and string positions, and the outputs of function block, function and method calls stored by the call (ADR-0056) | `ExprKind::ImplicitConversion`, checked for a subscript that may not fit `DINT` (REQ-LOW-analyzer-162) | `Convert`, or `ConvertChecked` |
| Arithmetic overload | Analyzer's `resolve_arithmetic_overload` | The expression's `expr_type`, and its operands' conversions | A `Binary` at the result type, or the desugared time arithmetic |
| Operand type of a comparison | The analyzer ([Comparison Operand Type](comparison-operand-type.md)) | Its operands' conversions | A `Compare` at that type |
| Argument order and count | `xform_bind_call_arguments` for every call ([Call Binding](call-binding.md)) | The call's normal form: named, in declaration order | `Vec<Arg>` matched to parameters |
| Whether an interface value can hold only one concrete type | Not made; calls through an interface are not compiled | The concrete types the value can hold (REQ-LOW-analyzer-107) | A direct method call, or a `Callee::Interface` |
| Capacity of a string declared without one | Codegen and `slot_count`, from the default string length policy | The string type's capacity (REQ-LOW-analyzer-053) | The capacity of its `StringShape` |
| Enumeration ordinal | The analyzer, when the type enters the type environment (`EnumerationMembers`); codegen looks the ordinal up (`compile_enum.rs`) | Each member's ordinal, explicit (`GREEN := 5`) or counted on from the one before, and the type's default member, on `SemanticType::Enumeration` | `Const` |
| Declaration a variable name refers to | The analyzer's `SymbolEnvironment::resolve_variable` ([Variable Binding](variable-binding.md)); codegen resolves names again, from tables of its own (`layout/names.rs`) | Not in the `Library`: the function answers from the `SemanticContext`, with a `DeclRef` that names the declaration by its scope and its name ([ADR-0066](../adrs/0066-name-resolution-is-an-analyzer-function.md)) | One `VarId` for each `DeclRef` (REQ-LOW-lowering-020, REQ-LOW-lowering-022) |

**Decisions lowering makes**

| Decision | Made today in | In the lowered program |
|---|---|---|
| Narrowing before a store | `emit_truncation` at each store site | `Truncate` |
| Logical or bitwise operator | `emit_not` and the `AND`, `OR` and `XOR` emitters, from the signedness of the operation type | Distinct operators |
| Callee | The analyzer's `BuiltinFunction` on the signature, dispatched by `compile_intrinsic`; then `lookup_builtin` picks a `func_id` from the operation width | `Callee`, with the `Intrinsic` for the operand types (REQ-LOW-lowering-147) |
| Implementers of a call through an interface | Not made; calls through an interface are not compiled | `Callee::Interface` (REQ-LOW-lowering-105) |
| Capacity of an intermediate string result | Codegen: a bound per expression (`string_width.rs`), and a temporary buffer as large as the largest string in the program ([issue 2118](https://github.com/ironplc/ironplc/issues/2118)) | The capacity of the `StrExpr`'s `StringShape` |
| Argument passing mode | `ParamPassing` in `compile.rs` | `Arg` variant |
| Variable and field identity | Nine name-keyed maps; lower-cased field names | `VarId`, `FieldIdx` |
| Default initial value | The analyzer's `xform_resolve_initial_values`, which codegen runs on a copy of the library and whose completed initializers `emit_initial_values` stores ([Initial Values](initial-values.md)) | `Assign` statements in `init` |
| Function local re-initialization ([ADR-0024](../adrs/0024-function-local-reinit-via-bytecode-prologue.md)) | `emit_function_local_prologue` | Statements at the head of the function body |
| Behaviour policy | Lowering, from the options the analysis ran with (`ironplc_lowering::parse_policy`) | `Intrinsic` variant |
| Target of `EXIT` and `CONTINUE` | `loop_labels` stack, with a P9998 as a fallback | `LoopId` |
| String encoding and capacity of a string value | The encoding: the analyzer's string type; the capacity: `string_width.rs` | `StringShape` |
| Temporal literal count and unit ([ADR-0021](../adrs/0021-time-32bit-ltime-64bit.md), [ADR-0025](../adrs/0025-datetime-unsigned-representation.md)) | `compile_time_count` | `Const` |

**REQ-LOW-analyzer-091** In the `Library` that analysis returns, every
literal's `expr_type` names a type rather than a generic category, and every
operand whose type differs from the type its operation computes at is wrapped
in an `ImplicitConversion`.

**REQ-LOW-lowering-094** Lowering decides no literal type and no implicit
conversion. A `Const` has the type the analyzer recorded for its literal, a
`Convert` that stands for an implicit conversion comes from an
`ImplicitConversion` node, and an operand whose type differs from its
operation's without one is reported as P9998.

**REQ-LOW-lowering-090** Lowering reads `CompilerOptions`; a backend does not.

No analyzer rule restates a decision in order to predict its outcome. A check
that depends on a decision reads what the analyzer recorded, and so runs after
the pass that records it.

ADR-0056's order stands: the recording pass runs after the semantic rules, so
a rule sees the program as written. ADR-0056 tried the other order and lost a
diagnostic. In `DINT#300 < s` with `s : SINT`, `rule_constant_range` checks
`DINT#300` against the type of `s`, and once the pass had wrapped `s` in a
conversion to `DINT` the rule saw `DINT` and stopped reporting P2026.

Today `rule_constant_range` is the one rule that depends on a recorded
decision, so it runs after the pass and reads both:

- **The type a literal ends up with** is the type the pass recorded.
  `x := 300` with `x : USINT` is checked against it. `ExprType::Inferred`
  marks a type the analyzer gave, and `ExprType::Concrete` a type the program
  states.
- **The operand types as written** are read through the `ImplicitConversion`
  that wraps an operand. `DINT#300 < s` is checked against `SINT`.

Neither predicts a decision.

**REQ-LOW-analyzer-093** Analysis reports P2026 both for `x := 300` with
`x : USINT` and for `DINT#300 < s` with `s : SINT`.

The user-facing problems codegen raises today fall into two groups:

- **A check analysis already makes**, kept in codegen as a fallback:
  `ArrayIndexOutOfBounds` for a literal subscript. Behind the gate it is a
  P9998. Codegen already reports the other checks analysis makes, such as an
  `EXIT` outside a loop, a recursive call, a string encoding mismatch or a
  constant out of range, as P9998.
- **A limit of what the bytecode backend builds**: `TaskSingleNotSupported`,
  `TaskParameterOutOfRange`, `NoProgramDeclaration`, since a container needs
  a program to run, `ConfigurationAmbiguous` (P4081) and
  `ProgramInstanceTypeNotProgram` (P4080). Codegen checks each against the
  execution model (`codegen/src/execution.rs`), and they stay in that backend
  (REQ-LOW-codegen-113). The task parameters that make a program invalid, a
  negative `INTERVAL` (P4078) and a `SINGLE` that names no `BOOL` global
  (P4007, P4079), are already analyzer rules.

**REQ-LOW-analyzer-095** Analysis reports a constant subscript outside its
dimension's bounds as `ArrayIndexOutOfBounds`.

`rule_array_index_range` meets REQ-LOW-analyzer-095 for a literal subscript,
as it stands after constant folding. Neither it nor codegen checks a subscript
that names a constant.

## 5. Desugaring

A source construct that can be expressed with others is, so that no backend
implements it.

| Source | Lowered to |
|---|---|
| `ELSIF` | Nested `If` |
| `WHILE c DO b` | `Loop` whose body exits when `c` is false, then `b` |
| `REPEAT b UNTIL c` | `Loop` with body `b` and a `continuing` that exits when `c` is true |
| Bit read `x.3`, partial read `x.%B1` | Shift and mask of a `Read` |
| Bit and partial write | `AssignBits` |
| `p^ := v` | `Assign` to a place ending in `Deref` |
| `REF(x)^`, and `ADR(x)^`, which the analyzer makes `REF(x)^` | A `Read` of `x` |
| A subscript of a reference to an array, `r[i]` (a TwinCAT `REFERENCE TO`, or a `REF_TO` the analyzer lets a subscript follow without `^`) | The `Index` of the `Deref`, as `r^[i]` |
| `S=`, `R=` | `If` on the value around an `Assign` of `TRUE` or `FALSE` |
| `REF=` | `Assign` of a `RefTo` (already the analyzer's view) |
| Function block call with inputs and outputs | Assignments to the instance's fields, `FbCall`, assignments from them (REQ-LOW-lowering-069) |
| Method call `inst.m(a)` | `Call` of the method with `Ref(inst)` first (REQ-LOW-lowering-076) |
| Operator function form `ADD(a, b, c)` | Left fold of `Binary` |
| `a ** b` | `Call` of the `EXPT` `Intrinsic`, as `EXPT(a, b)` is |
| Typed time function `ADD_DT_TIME(a, b)`, and an operator or function form on times and dates such as `a + b` (REQ-LOW-lowering-166) | Scalar arithmetic at the signed integer of the result's width, on the milliseconds of a `TIME` or `TIME_OF_DAY` and the seconds of a `DATE` or `DATE_AND_TIME` (ADR-0025): `b` converted to the unit `a` counts in, the operation, then the result converted to the unit its type counts in. A duration scaled by a real is converted to the real's type and back |
| Negated duration `-t` | `Neg` of the signed integer the duration is stored as (ADR-0025), the milliseconds of a `TIME` at 32 bits and of an `LTIME` at 64 |
| `DT_TO_DATE(x)` | `(x / 86400) * 86400`, which reads `x` once (REQ-LOW-lowering-165) |
| `DT_TO_TOD(x)` | `(x MOD 86400) * 1000` |
| Explicit conversion such as `REAL_TO_INT(x)` | A `Convert` where the operation type changes, then a `Truncate` where the storage narrows; from a real to a type that is not a real, the `Convert` of the `Call` of the rounding `Intrinsic` (REQ-LOW-lowering-213); a conversion to `BOOL` is a `Compare` with zero |
| `TRUNC(x)` | A `Convert` to the integer the analyzer recorded for the call, narrowed where it is stored, as an arithmetic result is |
| Enumerated value | `Const` |
| `MOVE(x)`, parenthesised expression | The operand, whatever its type: the operand's `Expr`, `StrExpr` or `Place` (REQ-LOW-lowering-203) |
| `SEL` and `MUX` of `BOOL`s | The selection at the signed 32-bit integer of each `BOOL` converted to it, compared with zero (REQ-LOW-lowering-239) |
| `MIN`, `MAX` and `LIMIT` of `BOOL`s | The inputs joined from the left by `BoolAnd` for `MIN` and `BoolOr` for `MAX`, and `(MN OR IN) AND MX` for `LIMIT`, as `FALSE` is less than `TRUE` (REQ-LOW-lowering-207) |
| `x := SEL(g, a, b)` and `x := MUX(k, a, b, ...)` of strings, arrays or structures | The `If` or `Case` whose arms store the input each selects at `x`, after the stores of the selector and each input in temporaries where the inputs need them (REQ-LOW-lowering-204) |
| `x := MIN(a, b, ...)`, `x := MAX(a, b, ...)` and `x := LIMIT(mn, in, mx)` of strings | The chain of `If`s whose conditions compare the inputs as a comparison of strings does, and whose arms store the input each selects at `x`, after the stores of each input in temporaries where the inputs need them (REQ-LOW-lowering-208) |
| Comparison of strings, such as `s < t` | A `Compare` with zero of the `Call` of the `Intrinsic` that orders two strings of their encoding (REQ-LOW-lowering-169) |
| Conversion from a `STRING`, such as `STRING_TO_DINT(s)` | `Call` of the `Intrinsic` that reads a number of the call's type, a bit string as the unsigned integer of its width, carrying the parse policy (REQ-LOW-lowering-073) |
| Conversion to a `STRING`, such as `DINT_TO_STRING(n)` | A `StrExpr` `Call` of the `Intrinsic` that writes a number of its operation type, of the default capacity (REQ-LOW-lowering-168) |
| Standard string function, such as `LEN(s)` or `CONCAT(s, t)` | `Call` of its `Intrinsic` for the encoding of its strings: an `Expr` for `LEN` and `FIND`, and a `StrExpr` with room for every code unit of its strings for one that yields a string (REQ-LOW-lowering-167) |
| `CONCAT(a, b, c, ...)` | The two-input `CONCAT` `Intrinsic` folded from the left, `concat(concat(a, b), c)` (REQ-LOW-lowering-209) |
| `GT(a, b, c, ...)`, and `GE`, `EQ`, `LE` and `LT` of three or more inputs | The `Compare` of each input with the next, joined from the left by `BoolAnd`, `(a > b) AND (b > c)`, each input evaluated once (REQ-LOW-lowering-218) |
| `LEN(s)` of a string no run can change: a literal, a constant string variable, or `MOVE` or `CONCAT` of such strings | A `Const` of its length in code units (REQ-LOW-lowering-205) |
| Named argument | Positional `Arg` |
| `SIZEOF(x)` | A `Const`: the bytes of `x`'s storage width, or the element bytes times the element count for an array |
| Standard function block (`TON`, `CTU_DINT`, ...) | A function block POU of the lowered program, generated by lowering (REQ-LOW-lowering-077) |

`FOR` is not desugared; it is the `For` node, whose expansion
`ironplc-ir` provides (REQ-LOW-ir-068).

**REQ-LOW-lowering-100** Reading a bit or a partial access of any place lowers
to the same shift and mask over a `Read` of that place, whatever the shape of
the place.

**REQ-LOW-lowering-101** `a + b` and `ADD(a, b)` lower to the same expression.

**REQ-LOW-lowering-102** A bit or partial write lowers to one `AssignBits` that
names its place once.

**REQ-LOW-lowering-103** `SIZEOF` lowers to a `Const` computed from the
language's storage widths, never from a backend's layout, with the sizes
CODESYS, TwinCAT and RuSTy give: a `BOOL` takes a byte, a `STRING[n]` `n + 1`
bytes and a `WSTRING[n]` `2 * (n + 1)`, an enumeration its underlying type's
size (REQ-LOW-lowering-190), and an array its element's size for each element.
For a variable whose size only a layout gives, such as a structure, it is
P9999.
The operand may be the name of a type (`SIZEOF(LREAL)`, `SIZEOF(ST_Rec)`). Its
size is the one the analyzer gives the type, a structure included
([adr-and-pointer-to.md](adr-and-pointer-to.md), REQ-PTR-analyzer-423).

**REQ-LOW-lowering-205** `LEN` of a string whose length no run can change
lowers to a `Const` of that length in code units, at the type `LEN` yields:
of a string literal; of a variable the analyzer records a value for
([Constant Variable Inference](constant-variable-inference.md),
REQ-CVI-analyzer-060), as many code units of the value as the variable's
capacity holds; and of `MOVE` of such a string or `CONCAT` of two or more.
`LEN` of any other string is the `Call` of its `Intrinsic`.

Evaluating such a string has no effect and cannot trap, so `LEN` computes the
same without evaluating it, and no backend computes a string only to measure
it.

**REQ-LOW-lowering-165** A desugaring evaluates each argument of the call it
stands for once: `DT_TO_DATE(x)` is `(x / 86400) * 86400` rather than
`x - x MOD 86400`.

**REQ-LOW-lowering-166** An operator on times and dates, and its function form,
lower to the arithmetic of the typed time function they resolve to, which
follows from the units of the types the analyzer recorded rather than from the
overload's name: `dt + t`, `ADD(dt, t)` and `ADD_DT_TIME(dt, t)` lower to
`dt + t / 1000`.

**REQ-LOW-lowering-213** An explicit conversion from a real to a type that is
not a real lowers to the `Convert` of the `Call` of `RoundEvenF32` or
`RoundEvenF64`, at the real's type: `i := REAL_TO_INT(r)` lowers to
`(truncate 16 (convert i32s (call round_even_f32 f32 r)))`. The intrinsic
rounds to the nearest integer, half to even, and keeps the real type, so the
`Convert`, which truncates toward zero (REQ-LOW-codegen-086), has nothing left
to truncate. `TRUNC` and the time arithmetic that scales a duration by a real
convert without it.

**REQ-LOW-lowering-220** A typed BCD conversion of IEC 61131-3:2003 Table 22,
features 3 and 4, lowers to the BCD `Intrinsic` of `BCD_TO_INT` or
`INT_TO_BCD`, under the same policies, at the types its name fixes:
`WORD_BCD_TO_UINT(w)` decodes the `WORD` and narrows the result to the
`UINT`'s storage as `WORD_TO_UINT` does, and `UINT_TO_BCD_WORD(n)` encodes the
`UINT` read as an unsigned integer with `IntToBcdU16`, the encoding as wide as
the `WORD`, not as its input. `ULINT_TO_BCD_BYTE(u)` so encodes with
`IntToBcdU8`, whose overflow policy decides a value above 99.

**REQ-LOW-lowering-169** A comparison of two strings compares with zero the
order the `Intrinsic` of their encoding gives them: `s < t` lowers to
`(lt (call compare_string i32s s t) (const i32s 0))`.

IEC 61131-3 declares `GT`, `GE`, `EQ`, `LE` and `LT` extensible, each input
compared with the next ([Keyword Function Forms](keyword-function-forms.md)).
An input between two others is in two comparisons but is evaluated once, as a
call evaluates each input once (REQ-LOW-lowering-165).

**REQ-LOW-lowering-218** A call of `GT`, `GE`, `EQ`, `LE` or `LT` with three or
more inputs lowers to the `Compare` of each input with the next, in order,
joined from the left by `BoolAnd`, which evaluates both its operands as the
call evaluates every input. Each input between two others is evaluated once:
a `Const`, or a `Read` of a place with no subscript, is read again; any other
is the `Store` of its value in a temporary in its first comparison and a
`Read` of the temporary in its second. `x := LT(1, a + b, 8)` on `DINT`s lowers
to `(bool_and bool (lt (const i32s 1) (store i32s t (add i32s a b))) (lt (read
i32s t) (const i32s 8)))`. A string between two others is read again when it
is a literal or a variable whose evaluation has no effect and cannot trap, as a
selection's input is (REQ-LOW-lowering-204); any other string there is P9999.

No `Intrinsic` selects between `BOOL`s. A `BOOL` converts to the integer 1 or
0, as `BOOL_TO_DINT` converts it, and back by a comparison with zero, so
lowering selects between the integers, and no backend implements a selection
of `BOOL`s.

**REQ-LOW-lowering-239** `SEL` and `MUX` of `BOOL`s lower to the `Call` of
`SelI32` or `MuxI32` with each `BOOL` they select between converted to the
signed 32-bit integer, its selector as it is, compared with zero: `x := SEL(g,
a, b)` on `BOOL`s lowers to `(ne (call sel_i32 i32s g (convert i32s a)
(convert i32s b)) (const i32s 0))`.

`FALSE` is less than `TRUE`, so the least of `BOOL`s is their `AND` and the
greatest their `OR`, and `LIMIT(MN, IN, MX)`, which is `MIN(MAX(IN, MN), MX)`,
is `(MN OR IN) AND MX`. These need no `Intrinsic`, and the logical operators
of `BOOL`s evaluate both operands, as a call evaluates every input.

**REQ-LOW-lowering-207** `MIN`, `MAX` and `LIMIT` of `BOOL`s lower to their
inputs joined from the left by `BoolAnd` for `MIN` and `BoolOr` for `MAX`, in
the order of their parameters, and `LIMIT(mn, in, mx)` to `BoolAnd` of
`BoolOr` of `mn` and `in`, and `mx`: `x := MIN(a, b, c)` on `BOOL`s lowers to
`(bool_and bool (bool_and bool a b) c)`, and `x := LIMIT(a, b, TRUE)` to
`(bool_and bool (bool_or bool a b) (const bool true))`.

A string is a `StrExpr` and an array, a structure or a function block instance
a `Place`, not an `Expr`, so `MOVE` of one is the operand where the operand is
read: the `StrExpr` a string assignment or argument reads, and the place a
copy copies from.

**REQ-LOW-lowering-203** `MOVE(x)` lowers to what `x` lowers to, whatever its
type and through any number of `MOVE`s: `s := MOVE(t)`, `s := CONCAT(MOVE(t),
t)`, `p := MOVE(q)`, `n := f(MOVE(q))` and `b(v := MOVE(q))` on strings and
structures lower as `s := t`, `s := CONCAT(t, t)`, `p := q`, `n := f(q)` and
`b(v := q)` do.

`SEL` and `MUX` of a string, an array or a structure have no expression to
lower to either, so they lower where their value is stored: an assignment, a
function block input and a starting value. A selection evaluates its
selector and then every input, in the order of its parameters, as a call of
any function does and as the selection of a number does, so an input that is
not selected still runs its calls and still traps on a subscript out of
range. When every input is a literal or a variable reached through fields,
constant subscripts and references that are never null, evaluating an input
has no effect and cannot trap, and its value is the one it had when the
selector was evaluated, so each arm stores its input itself. Otherwise the
selector, unless it is a constant, and then each input but a literal are
stored in temporaries of their own types first, in order.

**REQ-LOW-lowering-204** `x := SEL(g, a, b)` and `x := MUX(k, a, b, ...)` of
strings, arrays or structures lower to the `If` on `g`, or the `Case` on `k`
with the labels `..0`, `1`, ... and an `else` for the last input, whose arms
store the input each selects at `x`. When an input calls, computes a
subscript or goes through a reference that may be null, the `If` or `Case`
follows the store of `g` or `k` in a temporary, unless it is a constant, and
then of each input but a literal in a temporary of its type, in order, and
its arms store the temporaries: `s := SEL(g, names[i], 'none')` stores `g`
and `names[i]` in temporaries, then stores `'none'` or the temporary. Each
temporary is a `VAR_TEMP` of the body (REQ-LOW-lowering-219). A
selection inside an expression, such as an argument of `CONCAT` or of a
function, and an input that is a call of a function whose result is a
structure, are not lowered yet (P9999).

`MIN`, `MAX` and `LIMIT` of strings select one of their inputs too, by the
order of their inputs rather than by a selector, so they lower where their
value is stored as `SEL` and `MUX` of strings do. Their inputs are stored in
temporaries, or not, as a selection's are. Every condition is evaluated
before an arm stores, so the value stored may be an input:
`a := MIN(b, a)` compares `b` with `a` and then stores one of them at `a`.

**REQ-LOW-lowering-208** `x := MIN(a, b, ...)`, `x := MAX(a, b, ...)` and
`x := LIMIT(mn, in, mx)` of strings lower to the chain of `If`s whose
conditions compare the inputs as a comparison of strings does
(REQ-LOW-lowering-169), each of whose arms stores at `x` the input it
selects, and whose last `else` stores the input selected when no condition
holds. `MIN` stores the first input that is at most every later one, and
`MAX` the first that is at least every later one, else the last: `s :=
MAX(a, b, c)` lowers to the `If` on `a >= b AND a >= c` storing `a`, whose
`else` is the `If` on `b >= c` storing `b` or `c`. `LIMIT(mn, in, mx)` stores
`mx` when `mx < in OR mx < mn`, else `mn` when `in < mn`, else `in`, as
`MIN(MAX(in, mn), mx)` selects. When an input calls, computes a subscript or
goes through a reference that may be null, the chain follows the store of
each input but a literal in a temporary of its type, in order, and its
conditions and arms read the temporaries, as REQ-LOW-lowering-204 says of a
selection. One inside an expression, such as an argument of `CONCAT`, is not
lowered yet (P9999).

The bytecode backend gives a compiler-provided temporary no storage of its
own (see [In-place calls](#in-place-calls)), so it compiles a selection whose
inputs need no temporaries, and reports one that needs them as P9999.

Codegen has already folded the cross product of access kind and base shape
into one addressing path (`compile_place.rs`) and one bit write
(`compile_partial_access.rs`). The lowered program keeps it folded: a backend
implements "address a place" once and "store bits" once.

## 6. Diagnostics

Lowering reports two kinds of problem, neither of them a problem with the
program. It accumulates both: it finishes the walk and reports every one it
found, as rules do under ADR-0048.

| Kind | Code | Meaning |
|---|---|---|
| Construct lowering cannot express yet | P9999 | Not implemented; for example a sequential function chart body, a directly represented variable in an expression, arithmetic on a reference, or a `FOR` whose step is not a constant |
| Broken invariant | P9998 | Compiler defect |

**REQ-LOW-lowering-109** Lowering reports no problem code other than P9999 and
P9998.

**REQ-LOW-lowering-110** A program with two independent problems lowering can
detect reports both in one run.

**REQ-LOW-lowering-111** A lowering diagnostic about one POU does not prevent
diagnostics about another.

**REQ-LOW-lowering-112** Lowering returns a lowered program only when it
reported nothing.

Arithmetic on a reference or pointer means something different on each
target: the bytecode VM's reference is a variable-table index
(`container/src/slot.rs`) and `ADR(x)` is `REF(x)` there, while a native target's is
a byte address. Analysis rejects it (P2033) unless `--allow-ref-arithmetic` is
set, and codegen has no support for it either way. Lowering reports it as
P9999 whatever the options allow, until a design gives it one meaning.

**REQ-LOW-lowering-114** Lowering reports arithmetic on a reference or pointer
as P9999.

A backend can then fail in exactly two ways.

**REQ-LOW-codegen-113** The bytecode backend reports a diagnostic only for a
limit of its target (a capability the VM lacks, such as `SINGLE` tasks, or a
resource bound, such as the data region size) or for a compiler defect; it
never reports that the program is invalid.

No diagnostic a user sees moves later. Every problem with the program is
reported by analysis, beside every other problem, in `check` and in the
language server. One thing moves earlier: `check` reports a construct the
compiler cannot generate yet (REQ-LOW-project-004), which today surfaces only
from `compile`. The checks only codegen made are already analyzer rules.

## 7. Backend Contract

A backend receives a lowered program and decides four things: where each
variable is stored, which instructions express each node, how each intrinsic is
implemented, and how debug information is encoded. What each node computes is
not among them; that is [Meaning of operations](#310-meaning-of-operations).

**REQ-LOW-codegen-120** The bytecode backend evaluates the operands of an
expression, the arguments of a call and the subscripts of an `Index` in the
order the lowered program lists them.

**REQ-LOW-codegen-121** The bytecode backend evaluates each place once per
statement that names it once.

**REQ-LOW-codegen-122** The bytecode backend's layout is computed once per
compilation, before any instruction is emitted, and is not modified during
emission.

**REQ-LOW-codegen-123** The bytecode backend's layout is keyed by `VarId`,
`PouId`, `TypeId` and `FieldIdx`; no layout lookup takes a name.

**REQ-LOW-codegen-124** The bytecode backend evaluates the selector of a `Case`
once.

**REQ-LOW-codegen-228** The bytecode backend reserves an operand stack as deep
as the heaviest path of calls from the program's body: the program body's own
depth, then each function block body on the path its own. A function or method
adds nothing to the path, since `CALL` and `METHOD_CALL` already add its depth
to the caller's at the call site, and `FB_CALL` adds nothing there.

The lowered program meets REQ-LOW-codegen-121 and REQ-LOW-codegen-124 by
construction: a `Case` names its selector once, and an `AssignBits` names its
place once. Either is visible only when the expression has a side effect,
such as a call to a function that writes a global. (Earlier releases
evaluated a `CASE` selector again for every label, and the subscripts of a
bit or partial write to an array element twice.)

How the three targets are expected to realise the same node:

| Lowered | Bytecode VM | WebAssembly (expected) | LLVM (expected) |
|---|---|---|---|
| `ScalarType` | I32, I64, F32 and F64 opcode families; a `Bool` is an I32 | `i32`, `i64`, `f32`, `f64`; a `Bool` is an `i32`, or bits of a packed word | `i32`, `i64`, `float`, `double`; a `Bool` is an `i1` |
| `ScalarType::Ref` | A 64-bit variable-table index | A 32-bit address in linear memory | `ptr` |
| `Truncate` | `TRUNC_*` | Sign or zero extension from the narrow width | `trunc`, then `sext` or `zext` |
| Signed `Div` | `DIV_I32`, `DIV_I64`, which wrap the most negative value divided by -1 | `i32.div_s` behind a guard for that case | `sdiv` behind guards for a zero divisor and for that case |
| `Convert` from a real to an integer | `CONV_F32_TO_I32` and siblings, which saturate | `i32.trunc_sat_f32_s` and siblings | `llvm.fptosi.sat` and siblings |
| `ConvertChecked` | A subscript check builtin (`CHECK_SUBSCRIPT_*`), which traps `V4007` outside the range of `DINT` | A comparison and `unreachable`, then the conversion | A comparison and a branch to the trap, then `trunc` |
| `Deref` | Load and store indirect, which trap on null | A load or store, behind an explicit null check for a nullable reference | A `load` or `store`, behind an explicit null check for a nullable reference |
| `Loop`, `Exit`, `Continue` | Labels and jumps | `loop`, `block`, `br` | Basic blocks and `br` |
| `For` | Labels and jumps, with a fused compare and branch | The expansion to `Loop` | Basic blocks, with the bounds left for LLVM's loop passes |
| `Case` | Compare and branch chain | `br_table` or a chain | `switch` |
| `Place` | One of seven load and store opcode families, chosen by layout; a field of the current instance is the slot the VM copied it into, until [issue 2120](https://github.com/ironplc/ironplc/issues/2120) | An address in linear memory, from the instance parameter for a field of the current instance | A `getelementptr` from the variable's `alloca` or global, or from the instance parameter |
| `Callee::User` | `CALL` of the function, which stores the arguments in its parameters' slots | `call` | `call` |
| `Intrinsic` | `BUILTIN func_id` (ADR-0008) | A call to a runtime function, or inline instructions | An LLVM intrinsic such as `llvm.sqrt`, or a call to a runtime function |
| `Callee::Interface` | As pull request 1870 decides; it proposes a table of instances read by `LOAD_INSTANCE`, then a branch to a `METHOD_CALL` per implementer | `br_table` or a branch over the implementers | A `switch` over the implementers, or a call through a table of functions |
| `RoundTime` | The `uptime` of `run_round` | A value the host passes in | A global the runtime writes before each round |

## 8. Existing Structures

Nothing is deleted before its last reader has moved to the lowered program.

### Analyzer

| Structure | Disposition | Change |
|---|---|---|
| `SemanticContext` | Keep | None. It is lowering's input. |
| `TypeEnvironment`, `TypeId` | Keep | Lowering builds the lowered program's type table from it. |
| `SemanticType` (formerly `IntermediateType`) | Keep | Lowering reads it and does not carry `slot_count` into the lowered program. `slot_count` moves to the bytecode backend: it sizes strings with the container's `string_region_size`, which is VM layout. The byte offsets, sizes and alignments it once computed for fields are removed: nothing read them. |
| `xform_insert_implicit_conversions` | Keep | Records every implicit conversion and the type of every untyped literal (ADR-0056), in every context but a directly represented variable, which the backend does not compile yet (P9999). It is the recording pass (see [Names](#names)). |
| `rule_constant_range` | Keep | It runs after the recording pass. It checks a literal against its recorded type, and reads through a conversion to check against the operand types as written (see [Decisions](#4-decisions)). |
| `intermediates/` | Keep | Its signatures carry the `BuiltinFunction` identity. |
| `FunctionEnvironment` | Keep | Signatures of built-in functions name their `BuiltinFunction` (REQ-LOW-analyzer-070). |
| `BuiltinFunction` (`builtin_function.rs`) | Keep | Formerly `Intrinsic`; renamed (see [Names](#names)), so that `Intrinsic` names only the IR's typed enum. |
| `SymbolEnvironment` | Keep | Supplies the declarations `VarId`s are allocated from: lowering asks `resolve_variable` which declaration each name refers to, and allocates one `VarId` for each `DeclRef` it answers with ([Variable Binding](variable-binding.md)). |
| `execution_model` | Moved to lowering | Built the execution model until lowering existed (ADR-0065); moved into `ironplc-lowering` unchanged. |
| `xform_resolve_initial_values` | Keep | Completes every initializer ([Initial Values](initial-values.md)). Lowering runs it on a copy of the library (`ironplc_lowering::lower`). |
| `CleanAnalysis::program_declaration`, `global_declaration` | Removed | Handed codegen declarations by execution model id until the lowered program carried bodies, types and initial values. |
| `Expr::expr_type`, `VarDecl::type_id`, `ExprKind::LateBound` | Keep | Lowering is their last reader. |

### `CompileContext`

`CompileContext` splits by what each field is.

| Fields | What they are | Disposition |
|---|---|---|
| `var_types`, `types`, `block_members`, `operand_names`, `intrinsics`, `compiler_options`, `string_to_num` | Language decisions and their inputs | Move to lowering. No backend holds them. |
| `variables`, `string_vars`, `array_vars`, `struct_vars`, `struct_array_vars`, `fb_instances`, `in_out_params`, `user_functions`, `user_fb_types`, `next_user_fb_type_id` | Storage layout | Keep in the bytecode backend as its layout, keyed by id, immutable during emission. |
| `constants`, `loop_labels`, `current_function_return`, `current_function_id`, `call_graph`, `data_region_offset`, `max_string_capacity`, `has_wide_string`, `debug_*` | Emission state | Keep in a smaller emit context. |

**REQ-LOW-codegen-199** The bytecode backend compiles a program's bodies
against the layout it builds from the lowered declarations. A declaration
lowering does not express yet is not supported yet (P9999), at the POU that
declares it. A structure's and an array of structures' entry names its
lowered type, and the array descriptors the backend adds to the container
and the debug entries of the variables, the strings and the enumeration
types come from the same declarations.

### Other codegen types

| Type | Disposition |
|---|---|
| `OpWidth`, `Signedness`, `OpType` | Move to `ironplc-ir` as `ScalarType`. |
| `VarTypeInfo` | Dissolves. Operation type is on the expression; storage width comes from the place's type. |
| `ArrayVarInfo`, `StructVarInfo`, `StructFieldInfo`, `StructArrayVarInfo`, `FbInstanceInfo`, `UserFunctionInfo`, `UserFbTypeInfo`, `UserMethodInfo`, `StringVarInfo` | Keep in the bytecode backend's layout, without their type fields (`StructFieldInfo::field_type`, `field_op_types`, `element_var_type_info`). |
| `InitialValue` (`initial_value.rs`) | Dissolves. The completed initializer becomes statements in `init`. |
| `Place` (`compile_place.rs`), `ResolvedAccess` | Keep in the bytecode backend. They are that backend's addressing: the result of asking its layout how to reach a lowered `Place`. |
| `ParamPassing` | Dissolves into `Arg`, which adds the by-value aggregate mode `ParamPassing` lacks. |
| `Scope` (formerly `SavedFbScope`) | Absorbed into the bytecode backend's layout, which records each variable's storage by its id, under the scope that declares it (`layout/names.rs`). A lowered statement finds its variables' storage there by id (REQ-LOW-codegen-123). Ids do not collide across scopes, and a function block's variables are fields of its instance. |
| `type_info.rs` | Move into lowering. |
| `string_width.rs` | Deleted: the capacity of a string value is the `StringShape` of its `StrExpr`. |
| `TimeArith`, `StringConversion`, `ShortCircuitOp` | Become desugarings, `Intrinsic` variants and an `ExprKind` respectively. |
| `ClassifiedCmp` | Keep in the bytecode backend. The fused compare and branch is a VM optimization. |
| `for_loop_trunc_can_be_elided`, the fused `FOR` head | Keep in the bytecode backend. They read the bounds of a `For` node. |
| `Emitter`, `optimize/`, `stack_balance.rs`, `call_graph.rs`, `PoolConstant` | Keep, unchanged. |

### Names

The analyzer called its description of a type `IntermediateType`
(`intermediate_type.rs`), with `IntermediateStructField`,
`IntermediateFunctionParameter` and `IntermediateResult`. The name said where
the type sits, between parsing and code generation, rather than what it is. It
also took the word this design needs: the usual name for what lowering
produces is an intermediate representation.

They have been renamed, in mechanical prefactors before the IR exists:

- `IntermediateType` is `SemanticType` (`semantic_type.rs`).
- `IntermediateStructField` and `IntermediateFunctionParameter` are
  `SemanticStructField` and `SemanticFunctionParameter`.
- `IntermediateResult` is `TypeResolution`.

The builders in `intermediates/` keep their module name.

The name is `SemanticType` rather than `TypeRepr`. Compilers distinguish a
type as it is written from a type as analysis understands it: Swift calls the
first a `TypeRepr` and the second a `Type`, and rustc separates `hir::Ty`, as
written, from `ty::Ty`. `SemanticType` is the second kind, so `TypeRepr` would
name the wrong one.

The analyzer's enum of built-in functions, formerly `Intrinsic`
(`intrinsic.rs`), is `BuiltinFunction` (`builtin_function.rs`), so that
`Intrinsic` names only the IR's typed enum (see
[Position in the Pipeline](#1-position-in-the-pipeline)).

One rename remains, a mechanical prefactor:

- ADR-0056 and the doc comment of `xform_insert_implicit_conversions` call
  that transform "a lowering pass". The doc comment is reworded to call it the
  recording pass, as below, and ADR-0058 and a postscript to ADR-0056 record
  the new name (see [Relationship to ADR-0056](#relationship-to-adr-0056)).

With the word free:

- The **IR** is the intermediate representation this design defines, in the
  crate `ironplc-ir`.
- A **lowered program** is a program in the IR: the output of **lowering**,
  the pass in the crate `ironplc-lowering`.
- A **backend** consumes a lowered program and nothing else.
- The analyzer transform that ADR-0056 and the doc comment of
  `xform_insert_implicit_conversions` call "a lowering pass" records
  decisions rather than lowering anything, so it is the **recording pass**.

The [glossary](../steering/glossary.md) gains these terms when this design is
approved. The area code of its requirements stays `LOW`.

## 9. Testing

**The end-to-end suite is the regression net.** `compiler/codegen/tests/it`
compiles source and asserts variable values after a run.

**REQ-LOW-codegen-131** The end-to-end helpers identify a variable by its
source name, not by its slot index.

So the tests say nothing about how the compiler is structured, and they hold
across this change without edits. A step that needs one edited is not
behaviour preserving.

**Lowering is tested on the tree.** A decision in
[Decisions](#4-decisions) is asserted by lowering a small program and
inspecting the node: a literal lowers to a `Const` of the type the analyzer
recorded; the `INT` operand of `i + r` lowers to the `Convert` its
`ImplicitConversion` asks for; an operand that needs a conversion the analyzer
did not record is a P9998; a function block call lowers to its input
assignments, an `FbCall` and its output assignments.

**Recorded decisions are tested in the analyzer.** REQ-LOW-analyzer-091 is
asserted by walking the analyzed `Library` of a corpus of programs: no literal
is left at a generic category, and no operand is left unconverted.

**Constructors are tested directly.** Each invariant a constructor checks
(REQ-LOW-ir-081) has a test that the constructor refuses the violating
operands.

**Operations are tested end to end.** Each requirement in
[Meaning of operations](#310-meaning-of-operations) has a program that
exercises it, such as the most negative `DINT` divided by -1, `REAL_TO_DINT`
of a NaN, and `SHL` by 33, and every backend runs the same programs.

**Structure is tested mechanically.** REQ-LOW-codegen-002 is a test over the
crate manifest, the workspace's backend boundary guard
(`compiler/test/tests/backend_boundary_guard.rs`). REQ-LOW-lowering-082 is enforced by clippy; its conformance
test asserts that each crate root carries the `deny` attribute, since a test cannot observe a
lint that is not configured.

**Standard function blocks are tested against the VM.** REQ-LOW-codegen-078
is asserted by running each standard function block both ways, through the
bytecode VM's intrinsic and through the block lowering generates, over the
same inputs and round times.

**Backends are tested against each other.** Once a second backend exists, the
end-to-end helpers run each program on both and compare variable values by
name. A disagreement is a defect in one backend, because both consumed the
same lowered program. A real value is the exception: real functions use each
target's own primitive (see [Meaning of operations](#310-meaning-of-operations)),
so two real values are compared with a near check, within a tolerance the
helpers state, and every other value must be equal.

**REQ-LOW-codegen-132** When the end-to-end helpers compare two backends, a
real value passes when it lies within the helpers' stated tolerance of the
other backend's value, and every other value passes only when it is equal.


## 10. Optimization

The compiler optimizes in two places, and this design keeps both.

| Level | Input and output | Where | Examples |
|---|---|---|---|
| Target neutral | Lowered program to lowered program | `ironplc-lowering`, after lowering and before any backend | Constant folding across statements, dead branch removal, common subexpression elimination, loop-invariant code motion, vectorization |
| Target specific | The backend's own form | The backend | The bytecode peephole optimizer (`optimize/`, [Bytecode Peephole Optimizer](bytecode-peephole-optimizer.md)), the fused compare and branch of `ClassifiedCmp`, dropping a `FOR` control variable's truncation |

A target-neutral pass runs once and benefits every backend, so an optimization
belongs there unless it depends on the target's instructions. Lowering
itself folds `LEN` of a string no run can change (REQ-LOW-lowering-205),
because which strings those are is a fact the analysis records and the
lowered program does not carry: the value a constant holds. Like `SIZEOF`,
that fold is part of lowering and cannot be turned off. The analyzer's
constant folding (`xform_fold_constant_expressions`) is not an optimization in
this sense: it decides values the language requires to be constant, such as
array bounds, and stays in the analyzer.

A backend with an optimizer of its own, such as LLVM, gains little from the
target-neutral passes, because its own passes do the same work with more
information. It takes the unoptimized program (REQ-LOW-lowering-142). The
target-neutral passes are for the backends without an optimizer, the bytecode
VM first.

**REQ-LOW-lowering-140** A pass over the lowered program builds its output
through the same constructors as lowering, so its output meets every
requirement of [The Lowered Program](#3-the-lowered-program).

**REQ-LOW-lowering-141** A pass over the lowered program preserves the
program's observable behaviour: the values of every variable after each scan,
the run-time traps of [Meaning of operations](#310-meaning-of-operations), and
the span of each statement it keeps.

**REQ-LOW-lowering-142** Every optimization pass over the lowered program can
be turned off, and a backend produces a correct program from the unoptimized
lowered program.

Requirement REQ-LOW-lowering-142 lets the end-to-end suite run with passes off
and on, and lets a debugger present a program as written.

### Vectorized operations

No vector node is proposed now, but nothing here rules one out. A vectorizing
pass would find loops of the canonical form "for each element of these arrays,
compute an element of that array" and replace each with a node that states the
whole operation, for example an `AssignEach { dst: Place, op, srcs: Vec<Place> }`
statement over array places. WebAssembly's 128-bit SIMD and a native backend
could implement it directly.

Two constraints follow for whoever adds one:

- **A vector node must not burden every backend** (Goal 4). It comes with an
  expansion, in `ironplc-ir`, back to the scalar `For` it replaced, so a
  backend without vector instructions (the bytecode VM today) calls the
  expansion and implements nothing new.
- **The loop must stay recognizable.** A `For` keeps its control variable,
  bounds and step explicit (REQ-LOW-lowering-066), so a pass matches the node
  rather than recovering the loop from a `Loop`.

## 11. Sequential and Graphical Languages

The compiler cannot compile any of these languages today:

- **Sequential function charts (SFC)** have an AST (`ironplc_dsl::sfc`), which
  the parser and the PLCopen XML importer produce and analysis accepts.
  Lowering does not express it yet, and reports it as P9999
  (`lowering/src/program.rs`).
- **Ladder diagrams (LD), function block diagrams (FBD) and instruction lists
  (IL)** have no AST. The XML importer rejects their bodies with P9003.

None of them needs a node kind of its own in the lowered program. Each lowers
to the statements and expressions of
[The Lowered Program](#3-the-lowered-program). This section says what each
needs from the lowered program, so that adding them later changes no backend.

Decisions divide as they do in [Decisions](#4-decisions):

- **What makes a chart or a network invalid is an analyzer rule.** Examples are
  a transition to an undeclared step, an action that a step names but no one
  declares, an `L` or `D` qualifier without a duration, a chart that is unsafe
  or has unreachable steps, and an FBD feedback path with no variable to hold
  it. Analysis checks none of these today.
- **What a valid chart or network does each round is decided by lowering,
  once.** Every backend receives the result as ordinary statements.

### Sequential function charts

A chart lowers to statements at the head of its POU's body, which run every
round:

1. Each transition whose source steps are all active and whose condition holds
   is cleared. The conditions are evaluated into temporaries before any step
   changes, so every transition sees the chart as the round found it.
2. The source steps of each cleared transition are deactivated and its target
   steps activated. The priority of a selection divergence decides among
   transitions that share a source step.
3. The control of each action is updated from the qualifiers of the steps that
   name it (`N`, `R`, `S`, `L`, `D`, `P`, `P0`, `P1`, `SD`, `DS`, `SL`).
4. Each action whose control is active runs.

The action control of IEC 61131-3 also allows an action a final run in the
round its control becomes inactive. Whether and when that applies is decided
once, in lowering, when SFC support is designed.

The state a chart keeps is synthesized fields of its instance (see
[Synthesized state](#synthesized-state)): the activity `X` and elapsed time
`T` of each step, the state of each action's control, and the timers its timed
qualifiers need. A step's elapsed time comes from `RoundTime`, and `init`
activates the initial step. An action is a body that runs on the same instance,
so it lowers to a `Method` with no parameter and no result, called with its
instance. A vendor dialect that lets a program call an action as `inst.A()`
then needs nothing more than a method call.

The analyzer resolves `S1.X` and `S1.T` in a program to the step, as it
resolves any other name, and lowering turns each into a `Read` of the
synthesized field.

**REQ-LOW-lowering-150** A sequential function chart lowers to statements of
[Statements](#37-statements) over synthesized fields of its instance; the
lowered program has no node for a step, a transition or an action.

**REQ-LOW-lowering-151** Every step of a chart has synthesized fields for its
activity and its elapsed time, named after the step.

**REQ-LOW-lowering-152** An action of a chart lowers to a `Method` of the
chart's POU with no parameter and no result.

### Ladder and function block diagrams

A rung or a network lowers to the statements its elements stand for, in the
order the network is evaluated:

| Element | Lowered to |
|---|---|
| Contact, normally open or closed | A `Read` of a `BOOL`, or its `BoolNot`, combined by `And` in series and by `Or` in parallel |
| Coil | `Assign` of the rung's value |
| Set and reset coil | `If` on the rung's value around an `Assign` of `TRUE` or `FALSE`, as `S=` and `R=` |
| Rising and falling edge contact or coil | The value combined by `And` with the `BoolNot` of a synthesized field holding its previous value (or the reverse for a falling edge), then an `Assign` of the value to that field |
| Function or block box | `Call` or `FbCall`, with a temporary for each wire that feeds more than one input |
| FBD feedback path | A synthesized field, read before the network and written after it |
| `RETURN` | `Return` |

The order of evaluation within a function block diagram has observable effects
when its blocks have side effects. PLCopen XML gives the order as
`executionOrderId`. Where the source leaves it open, lowering decides it, once.

**REQ-LOW-lowering-155** Every network of a ladder or function block diagram
lowers to statements of [Statements](#37-statements); the lowered program has
no node for a rung, a contact, a coil or a wire.

### Jumps

LD, FBD and IL have jumps to labels, and so does structured text in some
vendor dialects. The lowered program has none. A forward jump lowers to an
`Exit` from a `Loop` that runs its body once. A backward jump lowers to a
`Continue` of a `Loop` around the networks between the label and the jump.

Jumps between the networks of one body can form a loop with two entries, which
nested `Loop`s cannot express. Suppose network 1 jumps to a label at network 3,
and network 4 jumps back to a label at network 2. Then networks 2 to 4 repeat,
and the repetition is entered both at network 2 and at network 3. Lowering
structures such a body with a compiler-provided temporary that names the next
network to run, and a `Loop` around a `Case` on that temporary.

The nodes of [Statements](#37-statements) express this, so it needs no new
node. It is, however, an algorithm lowering must implement: the kind
WebAssembly compilers use to structure arbitrary control flow. It is the cost
of choosing a tree over a control-flow graph (see
[Alternatives Considered](#alternatives-considered)), paid once, in lowering,
rather than by each backend. The structured result still repeats only through
`Loop` and `For`, so REQ-LOW-lowering-059 holds, and a backend checks a
deadline in the same places.

**REQ-LOW-lowering-158** A jump lowers to `Loop`, `Exit` and `Continue`, and,
where the jumps of a body form a loop with more than one entry, to a `Case` on
a compiler-provided temporary; the lowered program has no jump.

### EN and ENO

Every function and block box of a diagram has an enable input `EN` and an
enable output `ENO`, and structured text may name them as arguments. A call
with `EN` lowers to an `If` on `EN` around the call, and an assignment of
`ENO`.

`ENO` follows `EN`, and an error in the call traps as it would without `EN`.
IEC 61131-3 sets `ENO` to `FALSE` when the function meets an error, and a
program can then route around the failed block. Here such an error traps
([Meaning of operations](#310-meaning-of-operations)) and ends the round, so
`ENO` is never `FALSE` because of one. This needs nothing new: every backend
already traps, and a call means the same whether or not it wires `ENO`.
Reporting an error in `ENO` instead would need `Intrinsic` variants that
return an error beside their result, a stated result for each error (what
`DIV` gives for a zero divisor), and a call whose meaning changes with whether
`EN` is wired. It is out of scope (see [Scope](#scope)).

**REQ-LOW-lowering-160** A call with `EN` lowers to an `If` on `EN` around the
call; `ENO` is `TRUE` after the call runs and `FALSE` when `EN` is `FALSE`.

#### A function block's own EN and ENO

A function block may declare `EN` and `ENO` itself (IEC 61131-3 Edition 2,
2.5.2.1a): a `BOOL` input `EN`, a `BOOL` output `ENO`, or both. Under the
`execution-control` alternative of `--policy-en-eno`
([Behavior Policies](behavior-policies.md)), lowering writes their meaning
into the block's body, as it writes the meaning of an edge input
([Edge inputs](#edge-inputs)): when `EN` is `FALSE` the body sets `ENO` to
`FALSE` and returns, and otherwise it sets `ENO` to `TRUE` and runs. Under
`ordinary` they are fields like any other. The statements are written only
for a block that declares them, so a block that does not pays nothing.

**REQ-LOW-lowering-234** Under `execution-control`, the statements of the body
of a function block that declares an `EN` input begin with an `If` on `EN`
whose `otherwise` branch assigns `FALSE` to the block's `ENO` output, when it
declares one, and returns.

**REQ-LOW-lowering-235** Under `execution-control`, the statements of the body
of a function block that declares an `ENO` output go on, after the statement
of REQ-LOW-lowering-234 if there is one, with an `Assign` of `TRUE` to `ENO`.
Both come before the triggers of the block's edge inputs
(REQ-LOW-lowering-223) and its own statements, so a call that `EN` skips runs
no trigger, and a statement of the body may assign `ENO` again.

**REQ-LOW-lowering-236** Under `ordinary`, the statements of a function
block's body begin with no statement for its `EN` or `ENO`.

The caller assigns the inputs it names before the body runs, `EN` among them,
and reads the outputs after; a call that `EN` skips therefore still assigns
the other inputs (which IEC 61131-3 leaves to the implementer), and its
outputs, `ENO` aside, keep the values the last execution left them.

Under `execution-control`, a function block that inherits an `EN` input or an
`ENO` output through `EXTENDS`, and a function or a method that declares one,
are not lowered yet (P9999), and an `EN` or `ENO` that is not `BOOL` is an
error (P4127). A program's `EN` and `ENO` are variables like any other under
both alternatives.

### Debugging

The line map is keyed by spans (REQ-LOW-lowering-063). A span into a PLCopen
XML file identifies an element, so a debugger can show which rung, network or
step a statement came from. The debug section already reserves tables for rung
and network maps (tags 7 and 8 in [Debugger Support](debugger-support.md)).

Animating the power flow of a rung needs the value on each wire. In the
lowered program that value is part of an expression, not a place, so showing
it would need lowering to keep each wire's value in a named temporary while
debugging. That is out of scope (see [Scope](#scope)).

## Delivery Constraints

This section constrains the order of work on lowering and its backends; it
is not a work breakdown.

**Before lowering covers a construct**

- **Renames.** The rename that remains in [Names](#names) lands as one
  mechanical prefactor.
- **Decisions recorded first.** The analyzer records each decision in the
  first table of [Decisions](#4-decisions), and each check only codegen makes
  moves to an analyzer rule, before lowering covers a construct that depends
  on it. The recording pass already covers most contexts: operands,
  assignments, the arguments of functions, methods and function block calls,
  loop bounds, the results of calls and dereferences, conditions, subscripts,
  shift counts, string positions, the outputs a call stores and the types of
  literals. The one context it does not record, a directly represented
  variable, is one the backend does not compile yet (P9999). A statement that
  needs a decision the analyzer does not record yet is not lowered yet
  (P9999).
- **P9998 only once unreachable.** An error path of codegen becomes a P9998 in
  lowering only once it is shown unreachable from a program analysis accepts
  (see [The Clean-Analysis Gate](#2-the-clean-analysis-gate)).
- **The gate is in place.** Lowering's entry point takes a `CleanAnalysis`
  (REQ-LOW-lowering-011), and codegen's takes the lowered program lowering
  gives (REQ-LOW-codegen-003).

**While lowering does not cover every construct**

- **One path.** Before codegen emits anything, lowering lowers the whole
  library in one walk (`ironplc_lowering::lower`), and the backend compiles
  each body from what it lowered to. There is no other path: a construct
  lowering does not express yet, and a lowered statement the bytecode
  backend does not emit yet, are each a P9999.
- **Unsupported is not a defect.** The walk tells a statement lowering does
  not support yet apart from a broken invariant. An unsupported statement is
  a P9999, labelled at the statement. A broken invariant is a P9998, as
  always, and fails the compilation wherever the walk meets it.
- **One field model per body.** Every statement of a body reaches its
  instance's fields the same way. The bytecode backend keeps the VM's copy of
  the fields (see [Instance fields](#instance-fields)) for every statement of
  every body until it switches function block types to fields in place
  ([issue 2120](https://github.com/ironplc/ironplc/issues/2120)). No stop-gap
  is planned for the ways the copy differs from REQ-LOW-codegen-037 and
  REQ-LOW-codegen-038.
- **New work goes into lowering.** A construct the compiler does not support
  yet is added to lowering, and a backend compiles it from the lowered
  program. No backend reads the AST (REQ-LOW-codegen-002).

**Checking the work**

- **The IR is readable.** `ironplc-ir` writes a lowered program as text, and
  lowering's tests compare against that text.
- **Backends are compared by value.** The end-to-end helpers compare every
  backend by the values of its variables, by name (REQ-LOW-codegen-131,
  [End-to-End Test Observation](end-to-end-test-observation.md#backends)).
- **Target neutrality.** Nothing in the lowered program assumes the bytecode
  VM. A minimal WebAssembly path (one `PROGRAM`, integer arithmetic,
  assignment) is to show it; it is not built yet.

## Alternatives Considered

**One tree, indexed by phase.** `Library<P: Phase>` with associated types, so a
checked library has a non-optional `expr_type` and an uninhabited `LateBound`.
GHC ("Trees That Grow") and Scala 3 (`Tree[T]`) do this. It removes the phase
leftovers and none of the name, call or typing work, and it changes every type
in the 9,400-line DSL crate, the derive macro, 45 rules and 18 transforms.
ADR-0013 already weighed churn in the AST against benefit.

**Side tables keyed by node id.** The AST stays syntactic and analysis results
live in maps beside it, as in rustc's `TypeckResults`, `go/types.Info` and
RuSTy's `AnnotationMapImpl`. A lookup in a map is partial, which is the
property this design sets out to remove. RuSTy's code generator makes 44
annotation lookups, 19 of them through a helper that substitutes `VOID` when
the annotation is missing. rustc avoids the same outcome by building a typed
tree (THIR) from its tables before generating code.

**A control-flow graph.** Typed instructions over basic blocks, as in rustc's
MIR. The bytecode VM and WebAssembly are stack machines, and WebAssembly's
control flow is structured, so a tree maps to each directly while a graph would
have to be restructured for WebAssembly. LLVM takes a graph, but building one
from a tree is mechanical; restructuring a graph is the hard direction. The
cost of the tree falls on source languages with jumps, which lowering must
structure ([Jumps](#jumps)). A graph also needs everything this design provides
first.

**A tree in the bytecode VM's terms.** Places as slots and data-region offsets,
callees as `func_id`s. Simpler for one backend. It would leave every decision
in [Decisions](#4-decisions) to be made again by the second.

**Decisions written into the AST, with no lowered program.** The analyzer
already inserts implicit dereferences, makes named arguments positional and,
since ADR-0056, records implicit conversions this way, and this design keeps
doing so for every decision that can make a program invalid. On its own it is
not enough. The AST still refers by name, still holds broken programs and
still carries source-only forms such as `ELSIF` and `REF=`, so the name, call,
layout and desugaring work stays in every backend, along with an error path for
each state the AST can hold.

**Lowering decides as well as translates.** Lowering would choose literal
types and conversions, and report the checks that depend on them. Lowering
runs only behind the clean-analysis gate, so those problems would appear only
once every other problem was fixed. `x := 300` on a `USINT`, which analysis
reports today beside every other problem, would disappear from `check` and the
language server whenever another error existed anywhere in the project. The
language server could also show a conversion only by running lowering, and
ADR-0056 would be superseded rather than extended.

**A validator in front of codegen.** One pass that asserts the invariants, with
accessors that unwrap. It centralises the checks and leaves every state
representable.

## Relationship to ADR-0056

ADR-0056 records implicit conversions in the analyzer. It began with the
operands of a comparison, and its postscripts have since extended the pass to
most other contexts and to the types of literals. Its drivers were one recorded
answer per expression, a language server that can show the answer without
running codegen, and backends that lower rather than decide. This design shares
all three and builds on ADR-0056:

- ADR-0056 stands, and its pass is extended until it records every implicit
  conversion and the type of every untyped literal (REQ-LOW-analyzer-091).
- Lowering translates each `ImplicitConversion` into a `Convert` and decides no
  conversion itself (REQ-LOW-lowering-094).
- The `ImplicitConversion` nodes and the recorded literal types stay in the
  analyzed tree, so the language server shows them from there, as ADR-0056
  intends.
- ADR-0056's order is kept: the recording pass runs after the semantic rules.
  `rule_constant_range` alone runs after the pass, and reads the operand types
  as written through each conversion (see [Decisions](#4-decisions)).
- ADR-0056 calls the pass "a lowering pass"; it is renamed the recording pass
  (see [Names](#names)).

[ADR-0058](../adrs/0058-the-analyzer-decides-and-lowering-translates.md)
records this, and a postscript to ADR-0056 says so; it does not supersede
ADR-0056.

## Recorded Decisions

The choice among the alternatives above is a decision, and is recorded in
these ADRs:

| ADR | Decision |
|---|---|
| [ADR-0057](../adrs/0057-backends-consume-a-target-neutral-lowered-program.md) | Code generation consumes a separate, target-neutral lowered program. |
| [ADR-0058](../adrs/0058-the-analyzer-decides-and-lowering-translates.md) | The analyzer makes and records every decision whose outcome can make a program invalid, extending ADR-0056. Lowering makes the rest, reports no problem with the program, and is part of `check`. |
| [ADR-0059](../adrs/0059-backends-depend-only-on-the-ir-crate.md) | A backend depends only on `ironplc-ir`, and the analyzer does not depend on the IR. The analyzer's `BuiltinFunction` and the IR's `Intrinsic` are separate enums, and lowering maps one to the other ([Position in the Pipeline](#1-position-in-the-pipeline)). |
| [ADR-0060](../adrs/0060-lowering-generates-the-standard-function-blocks.md) | Lowering generates each standard function block as an ordinary function block of the lowered program, so no backend implements one ([Standard function blocks](#standard-function-blocks)). |
| [ADR-0061](../adrs/0061-one-name-per-built-in-operation-and-operand-type.md) | `Intrinsic` has one variant per operation and operand type. |
| [ADR-0062](../adrs/0062-a-body-works-on-its-instances-fields-in-place.md) | A body works on its instance's fields in place; the bytecode VM's copy is removed by a change of its own ([Instance fields](#instance-fields)). |
| [ADR-0063](../adrs/0063-a-call-through-an-interface-lists-its-implementers.md) | A call through an interface lists its implementers, and each backend chooses how to dispatch ([Calls through an interface](#calls-through-an-interface)). |
| [ADR-0064](../adrs/0064-every-string-has-an-explicit-capacity.md) | Every string in the IR has an explicit capacity ([String capacity](#string-capacity)). |
| [ADR-0065](../adrs/0065-the-analyzer-builds-the-execution-model-until-lowering-exists.md) | Until lowering exists, the analyzer builds the execution model in `ironplc-ir`, departing from ADR-0058 and ADR-0059 ([Position in the Pipeline](#1-position-in-the-pipeline)). |

Two parts of this design are described but not yet decided, so neither has an
ADR:

- **How sequential function charts and the graphical languages lower**
  ([Sequential and Graphical Languages](#11-sequential-and-graphical-languages)).
  The compiler supports none of them yet. The section records what the IR
  must allow, and the decision is made when one of them is supported.
- **How `EN` and `ENO` behave** ([EN and ENO](#en-and-eno)). The section
  records the current proposal, which may change.

## Open Questions

None.

## References

- [rustc dev guide: THIR](https://rustc-dev-guide.rust-lang.org/thir.html)
- [Real World OCaml: the compiler backend](https://dev.realworldocaml.org/compiler-backend.html)
- [Trees That Grow](https://arxiv.org/abs/1610.04799)
- [RuSTy](https://github.com/PLC-lang/rusty), `src/resolver.rs` and
  `compiler/plc_lowering`, at commit `10ead7b`
- [`go/types`](https://pkg.go.dev/go/types)
- [WebAssembly 2.0 numeric instructions](https://webassembly.github.io/spec/core/exec/numerics.html)
- [LLVM Language Reference Manual](https://llvm.org/docs/LangRef.html): the
  undefined behaviour of `sdiv`, `fptosi`, shifts and `mustprogress`
- Norman Ramsey, *Beyond Relooper: Recursive Translation of Unstructured
  Control Flow to Structured Control Flow*, ICFP 2022
