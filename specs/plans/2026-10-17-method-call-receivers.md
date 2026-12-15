# Plan: Method Calls on Any Variable Reference

Checked against `main` at `4d432c8`; line numbers are as of that commit.
The reproductions below were run with `ironplcc check --dialect twincat`.
This revision updates the plan first proposed in
[#2369](https://github.com/ironplc/ironplc/pull/2369) (checked against
`be6c29bf1`). It records the answers to that plan's open questions, takes in
the method-call work that landed since (#2780, #2797, #2799, #2811, #2813,
#2814, #2821, #2825), and adds TcUnit as a motivating program.

Fixes [#1422](https://github.com/ironplc/ironplc/issues/1422) (method-call
receivers are limited to a bare identifier or `THIS^`/`SUPER^`).

## Goal

A method call takes its receiver from a one-token grammar rule. Any receiver
that is itself a variable reference is a syntax error (P0002), although
TwinCAT and CODESYS accept it and ordinary variable references already parse
these chains.

After this work, the receiver of a method call is any symbolic variable
reference that names a function block instance:

```st
axis.drive.Start();        (* nested field *)
pMotor^.Start();           (* POINTER TO FB_Motor *)
motors[i].Start();         (* array element *)
pMotors[i]^.Start();       (* element of an ARRAY OF POINTER TO FB_Motor *)
THIS^.axis.Start();        (* nested under a self reference *)
r := pMotor^.Rate();       (* the same receivers in an expression *)
```

The method is resolved statically, on the declared type of the receiver:
`pMotor : POINTER TO FB_Motor` resolves `Start` on `FB_Motor` and its
`EXTENDS` chain, as `motor.Start()` does. TwinCAT dispatches a call through a
pointer or a reference on the instance's run-time type (XAE 4024.66, see
Analysis), so the static call is the same only when no derived block overrides
the method. Dynamic dispatch is out of scope and stays with the dispatch
design. A call that would need it is rejected (see Analysis), so the compiler
never picks a method the program might not mean.

The work delivers the parse and the analysis of every form above, so
`ironplcc check` accepts them. Code generation compiles a receiver whose
instance is known statically. A receiver reached through a dereference is
reported as P9999 until function block fields are addressed in place
([#2120](https://github.com/ironplc/ironplc/issues/2120)); see Code
generation.

Not in scope:

- A call result as a receiver, such as `axis.drive.At(1).Start();`. That
  receiver is an expression, not a variable reference, so it needs a
  different receiver type. I have not checked that TwinCAT accepts it. It
  becomes an issue (see Cleanup), and the receiver type below does not rule
  it out.
- Calling a function block instance itself through a dereference,
  `p^();`, and through a subscript, `t[i]();` (#2702).
- A call on the right of `REF=`, such as `r REF= p^.Add();` for a method
  returning `REFERENCE TO`. `REF=` takes only a variable on its right today.
- Reaching a variable through the name of its global variable list in a
  statement, `GVL.p^.M()` (#2710). The grammar change parses it, as it parses
  any chain; the analysis reports it as it reports `GVL.nVar` today.

### Motivating programs

The corpus check in `~/code/brotlib` (218 TwinCAT files, one `ironplcc check`
per file) gives 91 files that fail first with P0002. About 15 of them fail
on a call such as `pPendant^.SetState(pPendant^.fbPendantErrorState);`, a
state-machine pattern where each state block holds a `POINTER TO` its owner.
That count comes from a regular-expression classification of the first
error per file, so it is approximate, and fixing the first error in a file
can expose the next one. The issue's own count from an earlier run is 19 of
85: 17 through a pointer, 1 array element, 1 nested field. On `main` at
`d9a95d20c` (0.257.0) the corpus has grown to 493 files, checked once per
project, and 24 of the 73 files that fail first with P0002 fail on such a
call: 20 through a pointer, 3 on an array element, 1 on a nested field.

TcUnit 1.3.1 (`TcUnit/TcUnit`, MIT), which the AstroBROT tests use, makes 30
such calls in 9 files, all through a pointer to `FB_TestSuite` held in the
global list `GVL_TcUnit`: `TestSuiteAddresses[i]^.M()` on an
`ARRAY[...] OF POINTER TO FB_TestSuite`, and `CurrentTestSuiteBeingCalled^.M()`.
On `main` at `4d432c8` the library reports 47 P0002, one per file. With every
such call rewritten to a form that parses today, it reports 45:

| File and line | After this work |
|---|---|
| `Functions/IS_TEST_FINISHED.TcPOU:18` | parses |
| `Functions/TEST_FINISHED.TcPOU:25` | parses |
| `FB_TcUnitRunner.TcPOU:61` | parses; the file then fails at line 66, `CurrentTestSuiteBeingCalled^();` (out of scope) |
| `Functions/TEST_ORDERED.TcPOU:48` | still P0002: `Test REF= ...^.AddTest(...)` is a call on the right of `REF=` (out of scope) |

The sites that parse still need #2710, and the declarations of
`GVL_TcUnit` still need their own fixes, before the library passes `check`.

## Current behaviour

| # | Program (in `main`) | Today |
|---|---|---|
| 1 | `m.Start();` | accepted |
| 2 | `THIS^.Start();`, `SUPER^.Start();` | accepted |
| 3 | `axis.drive.Start();` | P0002 |
| 4 | `p := ADR(m); p^.Start();` | P0002 |
| 5 | `motors[i].Start();` | P0002 |
| 6 | `p := ADR(m); r := p^.Rate();`, also as an `IF` condition and a `FOR` bound | P0002 |
| 7 | `ps[1] := ADR(m); ps[i]^.Start(); r := ps[i]^.Rate() + 1;` | P0002 |
| 8 | `rf REF= m; r := rf.Rate();` | P4012 |
| 9 | `p := ADR(m); r := p^.n;` (a field, not a method) | accepted by `check`; P9999 from `compile` |

The rows use a block `FB_Motor` with a field `n`, methods `Start` and
`Rate : INT`, a block `FB_Axis` with `drive : FB_Motor`, and a program that
declares `axis : FB_Axis`, `motors : ARRAY[1..2] OF FB_Motor`, `m : FB_Motor`,
`p : POINTER TO FB_Motor`, `ps : ARRAY[1..2] OF POINTER TO FB_Motor` and
`rf : REFERENCE TO FB_Motor`.

### Where the receiver is a single name

| Site | What it does with the receiver |
|---|---|
| `parser/src/parser.rs:2512` `method_receiver` | `self_ref()` or one `identifier()` |
| `dsl/src/textual.rs:399` `MethodReceiver` | `Instance(Id)` or `SelfRef(SelfRefVariable)` |
| `analyzer/src/callee_resolution.rs:177` `receiver_block` | the declared type of the named instance, or `SymbolEnvironment::self_type` |
| `analyzer/src/rule_method_call_declared.rs:229` | the name for `Instance`, the self reference for `SelfRef` |
| `analyzer/src/xform_resolve_expr_types.rs:260, 335` | types a call, and its output arguments |
| `analyzer/src/xform_resolve_late_bound_expr_kind.rs:212` | `Lib.F(args)` with an undeclared `Lib` becomes a library function call (#2799) |
| `analyzer/src/xform_resolve_self_method_calls.rs:86` | a bare-name call of an own method becomes a `THIS^` call (#2814) |
| `analyzer/src/rule_call_input_type.rs:224` | the block of the named instance, none for `SelfRef` |
| `analyzer/src/rule_unsupported_extension.rs:113` | reports a `SelfRef` receiver without the flag |
| `analyzer/src/write_collector.rs:452` | marks the named instance as invoked |
| `analyzer/src/rule_pou_hierarchy.rs:193` | reports a function that invokes the named instance |
| `lowering/src/function.rs:340` `method_call` | resolves the named instance, or the body's instance for `SelfRef` |
| `codegen/src/body/method.rs:93` `method_site` | the receiver as a variable the layout keeps, or the body's instance |
| `plc2plc/src/renderer.rs:2044` | renders the name or `THIS^`/`SUPER^` |

The AST code generation route the first version of this plan left alone
(`codegen/src/compile_method.rs`) no longer compiles bodies: every body is
compiled from the lowered program.

### What already exists

- `symbolic_variable` (`parser.rs:1207`) composes `.field`, `[i]` and `^`
  into any chain, with free-format whitespace, and `SymbolicVariableKind` has
  a `SelfRef` head, so `THIS^` needs no special case in a chain.
- `variable_type::type_id` (`analyzer/src/variable_type.rs:80`) walks a
  reference to the id of its type through fields, subscripts and
  dereferences, so it gives the function block type of every receiver form
  above.
- `Lowering::symbolic_place` (`lowering/src/place.rs:18`) already builds the
  place of a name, field, element or dereference. `call_args` passes the
  receiver as `Arg::Ref(place)`.
- In the VM, `ADR` of a function block instance is the index of the slot
  that holds the instance's data-region offset, so `LOAD_INDIRECT` of the
  pointer gives the offset `METHOD_CALL` takes, and traps with
  `NullDereference` on a null pointer.

## Architecture

### The receiver is a restricted variable path

`MethodReceiver` stays, and becomes a head plus steps instead of an enum of two
spellings of one:

```rust
pub struct MethodReceiver {
    pub head: ReceiverHead,        // Named(Id) or SelfRef(SelfRefVariable)
    pub steps: Vec<ReceiverStep>,  // Field(Id), Subscript(..), Deref
}
```

A bare name is a head with no steps, and `THIS^` is a `SelfRef` head with no
steps, so no meaning has two representations. Whether the steps can reuse the
element type of `SymbolicVariableKind` is settled in the prefactor.

A receiver converts to a `SymbolicVariableKind` without failing, because every
receiver is a valid variable reference. `variable_type::type_id` and
`Lowering::symbolic_place` take that form. The reverse conversion can fail
and is done only by the parser.

Rejected: replacing `MethodReceiver` with `SymbolicVariableKind` on
`MethodCall`. `SymbolicVariableKind` has `BitAccess` and `PartialAccess`,
which cannot be receivers, so every consumer would have to reject states the
type should not allow.

Rejected: keeping the two-variant `MethodReceiver` and adding a third variant
`Variable(SymbolicVariableKind)`. Every consumer would then handle
`Instance(a)` and `Variable(Named(a))` as the same thing.

### Grammar

Parse the whole chain, then split off the last element, as the issue
suggests; it keeps one code path.

```
rule method_call() -> MethodCall =
  v:symbolic_variable() _ tok(LeftParen) _ params ... end:tok(RightParen) {?
    // v must end in a field name: split `a.b.C` into receiver `a.b`, method `C`
  }
```

A chain that does not end in `Element::Struct` (a bare name, `a[i]`, `a.3`)
is not a method call, so the action returns an error and the PEG falls
through to the function-call and function-block-call alternatives as today.
`primary_expression` already tries `method_call` before `variable` (the
comment above the `method_call` alternative explains why), so the expression
form needs no reordering, and a call can be an operand anywhere an
expression can: `IF p^.Done() THEN`, `FOR i := 1 TO p^.Count() BY 1 DO`,
`r := ps[i]^.Rate() + 1`. The span of the receiver is the span of the chain.

The library-prefix call `Lib.F(args)` (#2799) keeps its bare-name receiver
shape, so `xform_resolve_late_bound_expr_kind` matches a head with no steps.
A chain of prefixes, `A.B.F()` (#2764), parses as a method call on the
receiver `A.B` and is reported by the analysis (P4012) instead of P0002.

### Analysis

`receiver_block` (in `callee_resolution.rs`) resolves a receiver with
`variable_type::type_id`, and it succeeds only when that type is a function
block: it returns the block's name. Every pass that calls `receiver_block`
therefore gets the new forms:

- `rule_method_call_declared`: resolves the method on the block as today. A
  receiver that does not resolve to a function block is reported with the
  existing P4012 (`FunctionBlockNotInScope`), at the receiver: a pointer to
  a type that is not a function block (`POINTER TO INT`), a field that is not
  an instance, and a chain the analysis cannot type. No new problem code for
  these. A pointer to an undeclared type is already reported at its
  declaration (P2008).
- `xform_resolve_expr_types`: types a method call and its output arguments
  from the receiver's block id.
- `rule_call_input_type`: checks inputs against the method of the receiver's
  block.
- `write_collector`: marks the root variable of the receiver as invoked, the
  way `a.b := x` marks `a`.
- `rule_pou_hierarchy`: reports a function that invokes a function block
  instance through the root variable of the receiver, but not a call whose
  receiver goes through a dereference. XAE 4024.66 accepts `p^.M()` inside a
  `FUNCTION` with `p : POINTER TO FB_Base` as a parameter, with no error or
  warning. TcUnit relies on this: its `TEST_FINISHED` and `IS_TEST_FINISHED`
  are functions.
- `call_binding` and `MethodOwners` take the block name and are unchanged.

The declared type of the receiver is always known. What is not known is the
type of the instance at run time: a `POINTER TO FB_Base` can hold an
`FB_Derived`. XAE 4024.66 (compile and run, 2026-12-06) shows what TwinCAT
does with such a call:

| Call | `M` returns | TwinCAT runs |
|---|---|---|
| `p^.M()`, `p : POINTER TO FB_Base` holding an `FB_Derived` that overrides `M` | 2 | the override |
| `rf.M()`, `rf : REFERENCE TO FB_Base` bound to the same instance | 2 | the override |
| `p^.M()` inside a `FUNCTION`, `p` a pointer parameter | 2 | the override |
| `p^.M()`, `p` holding an unrelated `FB_Other` (put there with `ADR`, no warning) | 3 | `FB_Other`'s `M`, no fault |

So the call is dynamic, and a static call runs `FB_Base`'s method where
TwinCAT runs the override. A call whose static target may be wrong is
rejected, in the analyzer, with a new problem code (documented in `P####.rst`;
the number is taken in core change PR 1). The rule applies to a receiver whose
instance may be of a derived type: one that goes through a dereference, and a
`REFERENCE TO` variable. The call is rejected when some function block in the
program extends the receiver's block (directly or not) and declares a method
of the called name. When no function block overrides the method, the static
call runs what TwinCAT runs, and is accepted. This relies on the compiler
seeing every function block type in the program, the same assumption as the
dispatch design. An interface-typed receiver is always dynamic, so it gets the
same rejection; a call on an interface variable is P9999 today.

TcUnit is the expected case: `TestSuiteAddresses` holds the instances of
blocks that extend `FB_TestSuite`, and those blocks declare test bodies, not
overrides of `AddTest` or `SetTestFinished`, so the calls are accepted. The
rule is expected to reject few real programs.

Two limits:

- **An unrelated instance behind the pointer.** `ADR` gives an untyped
  address, so a `POINTER TO FB_Base` can hold any block. TwinCAT then calls
  through that block's own method table (the last row above, where both `M`
  happened to share a slot). The static call runs `FB_Base`'s method instead.
  The compiler cannot see this case, and the plan does not try to.
- **`REFERENCE TO` receivers.** `rf.M()` with `rf : REFERENCE TO FB_Base` is
  P4012 today (row 8), and `rf REF= d` with `d : FB_Derived` is P2032
  (#2705), although XAE accepts both. For a bare name, `type_id` gives the
  `REFERENCE TO` type, not the block, so `receiver_block` has to see through
  the reference (as `type_id` already does for a subscript) for `rf.M()` to
  resolve. Core change PR 1 does that. Binding a derived instance stays P2032
  and is not in this plan's scope. Whether a `VAR_IN_OUT` of a function
  block type can hold a derived instance in TwinCAT (and so needs the same
  rule) is not checked.

### Code generation

- **Lowering**: `method_call` takes the receiver's place from
  `symbolic_place` and the block from the receiver's type, for every
  receiver form, so the lowered program says what every call means. A
  dereference place already carries the reference's nullability.
- **Bytecode backend**: `method_site` reaches a receiver whose instance the
  layout knows statically: a variable, the body's own instance, and an
  instance a field holds (#2780). A receiver whose place goes through a
  dereference (`p^`, `ps[i]^`, `rf`) is reported as P9999 at the call.

The P9999 is deliberate. The VM copies a function block's fields into one
set of slots per block type for the time its body runs, and copies them back
when it returns ("One field model per body" in
`specs/design/lowered-program.md`). A call through a pointer can reach an
instance whose body is running: TcUnit's `TEST()` is called from a test
suite's body and calls `CurrentTestSuiteBeingCalled^.AddTest(...)` on that
same suite. `METHOD_CALL` would copy the instance's stale fields in, and the
suite's body would copy its own fields back over the method's writes when it
returns, so tests the method registers would be lost. A statically known
receiver cannot be the running instance, since a block cannot contain an
instance of itself. Compiling a dereferenced receiver waits for #2120, which
addresses fields in place; the lowering above is already what that backend
needs. Loading the pointer and `LOAD_INDIRECT` give `METHOD_CALL` its
instance then, and a null pointer traps.

### Gating

No new `--allow-*` flag. The call form `instance.M()` is already accepted
without a flag of its own, and the `METHOD` declarations a call resolves to
are gated by `allow_fb_inheritance`, so without that flag every such call is
P4046 or P4012. A receiver through a dereference also needs a pointer or
reference type, gated by `allow_pointer_to`, `allow_reference_to` or
`allow_ref_to`. The new receivers add no syntax of their own, since the
chains already parse as variables.

## Decisions

Answered by the maintainer on 2026-12-15, after review of #2369 and this
revision.

1. **Gating.** Is a new `--allow-*` flag needed? **No**: the receivers
   combine syntax that existing flags already gate (see Gating).
2. **A call an override could change.** Should a call through a pointer, a
   `REFERENCE TO` or an interface be rejected, with a new problem code, when
   a block that extends the receiver's block overrides the method, and be
   called statically otherwise? **Yes.** Static dispatch is expected to be
   rarely, if ever, what a real program needs, so the rule should reject few
   programs; TcUnit is one it accepts.
3. **Run time through a dereference.** Should the bytecode backend compile a
   receiver reached through a dereference before #2120, with the copy model's
   divergence from TwinCAT, or report it as P9999? **P9999**, for
   incremental progress; it compiles once #2120 lands.
4. **Scope.** Are `p^()`, a call on the right of `REF=`, and `GVL.p^.M()`
   resolution in this work? **No** (see Goal).

## Prefactoring

One prefactor, behaviour-preserving: **widen `MethodReceiver` from two
spellings to a restricted path**, with the grammar still producing only a bare
name or `THIS^`/`SUPER^`. After it, the core change touches the grammar and
the analysis, and no consumer's shape.

`SymbolicVariableKind` is the wrong type for the field, because it also
allows `BitAccess` and `PartialAccess`, which cannot be a receiver. The
restricted type keeps them unrepresentable.

The risk is that consumers match `Instance` and `SelfRef` today: the fourteen
sites in the table above. Each moves to the head of the path, and a bare name
is a head with no steps. Every visitor and fold that walks the receiver must
be audited, and where one would change behavior the prefactor keeps it as it
was. The prefactor PR states the audit. The existing tests must pass
unchanged apart from constructing the new type.

## Design doc reference

`specs/adrs/0041-staged-method-and-interface-dispatch.md` (static dispatch,
Phase 1), and the draft dispatch design in #1870, which is not on `main`.
`specs/design/lowered-program.md` ("One field model per body", "Instance
fields") for the run-time limit. This plan adds no dispatch behavior.

## File map

| File | Change |
|---|---|
| `compiler/dsl/src/textual.rs` | prefactor: `MethodReceiver` as a head plus steps; conversion to `SymbolicVariableKind` |
| `compiler/dsl/src/fold.rs`, `visitor.rs` | prefactor: dispatch on the new `MethodReceiver` |
| `compiler/parser/src/parser.rs` | prefactor: build the receiver; core 1: parse a chain and split it |
| `compiler/parser/src/tests/method_call_expression.rs`, `this_super.rs` | prefactor: adjust; core 1: new receiver forms |
| `compiler/analyzer/src/callee_resolution.rs` | `receiver_block` through `variable_type::type_id` |
| `compiler/analyzer/src/rule_method_call_declared.rs` | use `receiver_block` for every receiver; reject a call an override could change |
| `compiler/analyzer/src/xform_resolve_expr_types.rs`, `rule_call_input_type.rs` | type and check calls and outputs from the receiver's block |
| `compiler/analyzer/src/xform_resolve_late_bound_expr_kind.rs`, `xform_resolve_self_method_calls.rs`, `rule_unsupported_extension.rs` | prefactor: match the head |
| `compiler/analyzer/src/write_collector.rs`, `rule_pou_hierarchy.rs` | root variable of the receiver |
| `compiler/problems/resources/problem-codes.csv`, `docs/reference/compiler/problems/P####.rst` | core 1: the override problem code |
| `compiler/plc2plc/src/renderer.rs` and its tests | render the receiver as a variable; round-trip tests |
| `compiler/lowering/src/function.rs` | core 2: `symbolic_place` for the receiver |
| `compiler/codegen/src/body/method.rs` | core 2: P9999 for a receiver through a dereference |
| `compiler/codegen/tests/it/` method end-to-end tests | core 2: end-to-end tests |
| `docs/reference/language/object-orientation/method.rst` | core 1: receivers; core 2: what compiles |

## Tasks

### Prefactor PR: the receiver is a variable reference

- [ ] Change `MethodReceiver` to a head plus steps, with a conversion to
      `SymbolicVariableKind`; update its `Display`, `Located`, fold and
      visitor dispatch.
- [ ] Update every site in the table above.
- [ ] Audit every visitor and fold that overrides a variable method; keep each
      pass's behavior; list the audit in the PR description.
- [ ] No test changes beyond constructing the new type. Run `cd compiler && just`.

### Core change PR 1: parse and analyze any receiver

- [ ] Parse `symbolic_variable() ( args )` and split the last field off as the
      method; keep `THIS^.M()`, `SUPER^.M()` and `Lib.F()` as they parse.
- [ ] Parser tests: each form in the Goal, in statement position and in
      expression position (assignment, `IF` condition, `FOR` bound, operand
      of a binary operator), with whitespace and comments between elements;
      a chain that does not end in a field (`a[i](...)`, `p^(...)`) is still
      not a method call.
- [ ] `receiver_block` through `variable_type::type_id`, seeing through a
      `REFERENCE TO`; method resolution, typing, input checks, write marking
      and the function-invocation rule for the new forms.
- [ ] Analyzer tests: rows 3 to 8; a pointer to a type that is not a
      function block (P4012); a method that is not declared on the receiver's
      block (P4046); a method without a result used in an expression (P4057);
      a `THIS^.axis.M()` inside a method; an inherited method through a field
      and through a pointer; `p^.M()` inside a function (accepted).
- [ ] Reject a call through `POINTER TO FB_Base`, `REFERENCE TO FB_Base` (or
      an interface) when a derived block overrides the method; new problem
      code with its `P####.rst`; tests for the overridden and the
      not-overridden case, including a pointer to a base block holding a
      derived instance that does not override (accepted).
- [ ] `plc2plc` round-trip tests for each form, re-parsed.
- [ ] Docs: `method.rst`.
- [ ] Report the TcUnit 1.3.1 P0002 count in the PR (expected 47 to 45).

### Core change PR 2: compile the receivers the backend reaches

- [ ] Lowering: `method_call` and `call_args` take the receiver's place from
      `symbolic_place` and the block from the receiver's type, for every form;
      lowering tests for each.
- [ ] Bytecode backend: `method_site` reaches a field-held or otherwise
      statically known instance, and reports P9999 at a call whose receiver
      goes through a dereference.
- [ ] End-to-end tests: nested field, `THIS^.axis.M()`, an inherited method
      and a method with outputs through a field; a pointer receiver in
      statement and expression position, and an element of an array of
      pointers, each P9999. An array element of instances where #2211
      allows it.
- [ ] Docs: say which receivers compile, and that a receiver through a
      pointer or reference waits for #2120.

### Cleanup

- [ ] Close #1422 when core 2 lands, noting that dereferenced receivers
      compile with #2120. Open an issue for anything this plan names and does
      not deliver and that has none yet: dispatch through a pointer or
      reference to a base type, a call result as a receiver
      (`a.At(1).Start()`), calling an instance through a dereference
      (`p^()`), and a call on the right of `REF=`. Add to #2120 that
      dereferenced method receivers compile once it lands.
- [ ] Update `specs/plans/twincat-status.md` on `twincat-dev` with the corpus
      change.

## Open questions

1. **Prefactor risk.** The audit of the passes that walk the receiver is the
   one step I cannot size without doing it. If it turns up behavior that
   cannot be preserved, the fallback is the rejected third-variant option.
2. **Class hierarchy risk.** The override rule assumes that the whole set of
   function block types is known when a call is analyzed. If that fails (for
   example, with separately compiled libraries), the rule has to move to
   lowering or become stricter. This is the place where the POU hierarchy
   assumption is most likely to break.
