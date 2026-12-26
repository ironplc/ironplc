# Design: Constant Variable Inference

## Overview

A variable the program never writes holds its initial value for the whole
run. It is a constant in fact, whether or not the source says `CONSTANT`.
The analyzer makes that fact explicit: the transform
`xform_mark_unwritten_constants` gives the `CONSTANT` qualifier to every
declaration it can prove is never written, so that every later stage --
the semantic rules, and above all code generation -- sees one notion of
"constant variable" instead of two.

The motivation is constant folding
([#1612](https://github.com/ironplc/ironplc/issues/1612)). `LEN('Hello')`
and `LEN(msg)` for a `msg : STRING := 'Hello'` that nothing assigns should
both fold to `5` at compile time. Code generation can fold the first from
the literal alone. For the second it needs to know the variable cannot
change, and the cleanest place to establish that is a single analyzer pass
rather than a write search inside each folding site in the code generator.
With this transform in place, code generation only has to understand two
cases -- a literal, and a `CONSTANT`-qualified variable -- and every
future folding opportunity benefits, not only `LEN`.

## Contract for later stages

After `stages::resolve_types` returns, a `VarDecl` whose qualifier is
`DeclarationQualifier::Constant`, in any section but `VAR_INPUT` and
`VAR_IN_OUT` (`VarDecl::is_compile_time_constant`), holds its initial value
for the whole run, whether the qualifier came from the source or from this transform.
Code generation may read the initializer instead of the variable's storage
and may skip the storage altogether when nothing else needs it.

Two consequences follow, and both are deliberate:

- The transform is an optimization, and a build may leave it out. A build
  that lets the operator change a variable while the program runs (the
  debugger's `setVariable`, which the current server refuses) should
  compile without the transform, as a non-optimized build would, so that a
  read never disagrees with the stored value. A build that runs it must
  refuse to change an inferred constant just as it refuses a declared one.
  The compiler option `--no-constant-inference`, specified in
  [Writing and Forcing Variables](variable-forcing.md) §3.1, leaves out the
  marking, but not the value the transform records for each declared constant
  (REQ-CVI-analyzer-060).
- The transform runs on the whole library as one unit. A variable is only
  constant with respect to the program that was analyzed with it; the
  qualifier is a property of the analyzed library, not of the declaration
  in isolation, and is never written back to source.

### The value a constant holds

**REQ-CVI-analyzer-060** After the transform runs, the symbol environment
records, for a variable that is `CONSTANT` (declared or inferred) and whose
initializer is one literal, of an elementary type or a string, that literal as
the value the variable holds for the whole run (`SymbolInfo::constant_value`),
and `SymbolEnvironment::constant_value` answers it for a name reached from a
scope, through a `VAR_EXTERNAL` to its global; a variable that may change
and a constant whose initializer is not one literal have no value there.

A string holds the first code units of its literal that its capacity has
room for, as the store of any longer value keeps them, so a reader of a
string's value caps the literal at the capacity of the string's type.

The rules accept a declared constant that some constructs write
(REQ-CVI-analyzer-052): a configuration's `VAR_CONFIG` that sets it gives it
another value. Such a constant does not hold its
initial value for the whole run. An instance initializer that sets it, and
taking its address, are rejected (REQ-CVI-analyzer-050, REQ-CVI-analyzer-054).

**REQ-CVI-analyzer-061** A `CONSTANT` variable that a write of
REQ-CVI-analyzer-010 to 019 reaches has no value in the symbol environment.

A rule that judges a value the program fixes before it runs reads it there,
as the rules read every other fact about a declaration, rather than finding
the declaration itself. `rule_for_step_nonzero` (P4093) is the first: a
`FOR` step that names a zero constant is as wrong as one written `BY 0`.
Lowering reads it too, to fold `LEN` of a constant string
([Lowered Program](lowered-program.md#5-desugaring), REQ-LOW-lowering-205).

### Which variables are constant

**REQ-CVI-analyzer-062** After the transform runs, the symbol environment
records which variables it marked (`SymbolInfo::inferred_constant`), and
`SymbolInfo::is_constant_after_inference` answers whether a variable is
`CONSTANT`, declared or inferred; a `VAR_INPUT CONSTANT`, which the caller
sets, is not ([Constant inputs](#constant-inputs)). `SymbolInfo::qualifier`
keeps the qualifier the declaration was written with.

Lowering reads it to carry `CONSTANT` into the lowered program
([Lowered Program](lowered-program.md), REQ-LOW-lowering-214), so that a build
that runs the transform can refuse to change an inferred constant, as the
[contract](#contract-for-later-stages) requires.

## What counts as a write

The transform is **conservative**: it may fail to mark a variable that is
in fact never written, but it never marks a variable that is. Every
construct through which a program can change a variable is a write, and a
write to any part of a variable is a write to the whole variable.

| Requirement | Construct | Written variable |
|-------------|-----------|------------------|
| **REQ-CVI-analyzer-010** | Assignment `v := e`, including to an array element, structure field, bit or partial access of `v` | The root variable `v` of the access chain |
| **REQ-CVI-analyzer-011** | `FOR i := ...` | The control variable `i` |
| **REQ-CVI-analyzer-012** | Output binding `Q => v` on a function, function block or method call | `v` |
| **REQ-CVI-analyzer-013** | A variable argument bound to a `VAR_IN_OUT` parameter of a function, function block or method: by name, or by position for a function (a positional function-block argument occupies a `VAR_INPUT` only) | The argument |
| **REQ-CVI-analyzer-014** | `REF(v)` or `ADR(v)`, including the `REF=` binding | `v` (its address is taken, so it may be written through the reference) |
| **REQ-CVI-analyzer-015** | A variable argument to a callee whose parameter directions cannot be determined (an undeclared function, an instance of an unknown type, an argument the callee declares no parameter for) | The argument |
| **REQ-CVI-analyzer-016** | A function-block instance initializer or configuration `VAR_CONFIG` that sets a member value: `inst : FB := (count := 5)` | The member `count` |
| **REQ-CVI-analyzer-017** | A configuration program connection sink `prog(Q => g)` | The global `g` |
| **REQ-CVI-analyzer-018** | A `VAR_ACCESS` path with direction `READ_WRITE` or no direction | The variable at the end of the path |
| **REQ-CVI-analyzer-019** | An SFC action association `A(N, ind)` | The action name `A` (which may be a Boolean variable) and each indicator `ind` |

A variable argument bound to a `VAR_INPUT` parameter is **not** a write
(part of REQ-CVI-analyzer-013): `LEN(msg)` and `timer(PT := delay)` leave
`msg` and `delay` constant. A standard-library function block declares no
`VAR_IN_OUT`, so every argument to one is a read.

**REQ-CVI-analyzer-022** A variable argument bound to a `VAR_IN_OUT CONSTANT`
parameter (`--allow-in-out-constant`) of a function, function block or method
is not a write: the callee may only read the parameter.

The callee is found the way the invocation rules find it: the instance's
declared type from the declarations of the unit being walked, the block or
method from the library (`callee_resolution`), and the argument-to-parameter
binding from `call_assignment_check`.

**REQ-CVI-analyzer-020** An assignment to a member of a function-block
instance from outside the block, `inst.count := 5`, writes the member
`count` of the instance's block (or of the ancestor that declares it) as
well as the instance `inst`, so that declaration of `count` is not marked.

### A write reaches one declaration

**REQ-CVI-analyzer-021** A write is resolved to the declaration the name
reaches where the write occurs, and blocks that declaration alone: the
innermost enclosing unit that declares the name (a method's declaration
over its block's), then the block in the `EXTENDS` chain that declares an
inherited field, then the global. A write through a `VAR_EXTERNAL`
declaration reaches the global. A same-named declaration in another unit
is not affected.

The resolution is the analyzer's own, not the transform's: the symbol
environment answers which scope a name reaches from a given scope,
`callee_resolution` answers which block in an `EXTENDS` chain declares a
field and what type an instance has, and the type environment answers
whether a type is a function block. The transform holds no table of its
own.

Where a write's target cannot be resolved to one declaration -- a member
reached through an array element or a nested field, a configuration path
(`VAR_CONFIG`, a configuration-level `VAR_ACCESS`), a constructor argument
-- every declaration of that name is blocked instead. That is the one
place the transform is coarse, and it is coarse in the safe direction.

## Which declarations are marked

**REQ-CVI-analyzer-001** A `VAR` or `VAR_TEMP` declaration is marked
`CONSTANT` when it has no qualifier, a symbolic identifier, an initializer,
and its name is never written.

The following are never marked, each for a reason the semantic rules or
the runtime already enforce:

| Requirement | Declaration | Reason |
|-------------|-------------|--------|
| **REQ-CVI-analyzer-002** | No initializer (`x : INT;`) | P4008 requires a `CONSTANT` to have an initializer; the default value is constant but the rule would reject the declaration |
| **REQ-CVI-analyzer-003** | Located (`x AT %IX0.0 : BOOL := TRUE`) | Hardware writes it |
| **REQ-CVI-analyzer-004** | `VAR_INPUT`, `VAR_OUTPUT`, `VAR_IN_OUT` | The caller writes an input or in-out; the body writes an output the caller reads |
| **REQ-CVI-analyzer-005** | Already `CONSTANT`, `RETAIN` or `NON_RETAIN` | The qualifier is one field; replacing `RETAIN` would lose it, and a declared `CONSTANT` needs nothing |
| **REQ-CVI-analyzer-006** | A function-block instance | P4010 forbids a `CONSTANT` function block, and calling the instance writes its state |

The initializers accepted are exactly the ones `rule_var_decl_const_initialized`
accepts without further checking: a simple, string or enumerated initial
value that is present, or an array initializer with at least one element.
A structure initializer is not marked, because the rule additionally
requires every field without a type default to be initialized, and a
variable that is never written may legitimately leave such a field at
zero.

### Globals and externals

**REQ-CVI-analyzer-030** A `VAR_GLOBAL` declaration is marked when every
global declaration of that name qualifies under REQ-CVI-analyzer-001 and
the name is never written; every `VAR_EXTERNAL` declaration of that name
is marked with it.

**REQ-CVI-analyzer-031** When the global is not marked -- because it is
written, has no initializer, or carries another qualifier -- its
`VAR_EXTERNAL` declarations are left unchanged.

The pair is required by P4009 (`VariableMustBeConst`): a constant global
must be declared constant in every unit that references it. Marking one
side without the other would introduce that diagnostic into a program
that had none.

## Writes to a declared constant

The same resolution rejects a program that writes a variable declared
`CONSTANT`: `rule_constant_not_written` reports P4064 at the write, with the
declaration as a secondary label. Statements that change the variable count,
and so does an instance initializer that sets it: every instance of a block
holds the value the block declares for its constant, which lets a backend
keep one copy of it for them all. Taking a constant's address is reported as
P4119, because a write through the address cannot be ruled out. An argument
the collector cannot bind is not reported.

**REQ-CVI-analyzer-050** An assignment, `FOR` control variable, output
binding, `VAR_IN_OUT` argument or instance initializer member
(REQ-CVI-analyzer-010 to 013, REQ-CVI-analyzer-016) that resolves to a
declaration qualified `CONSTANT` is P4064, except an instance initializer
member that is a `VAR_INPUT CONSTANT` (REQ-CVI-analyzer-056).

**REQ-CVI-analyzer-051** A write through a `VAR_EXTERNAL` declaration is
checked against the qualifier of that declaration, not of its global: through
a `VAR_EXTERNAL CONSTANT` it is P4064, and through a plain `VAR_EXTERNAL` it is
not, whatever other units declare for the same global. For
REQ-CVI-analyzer-021 the write still reaches the global.

**REQ-CVI-analyzer-052** Passing a constant where the parameter cannot be
determined (REQ-CVI-analyzer-015), a `VAR_CONFIG` member value (the
configuration part of REQ-CVI-analyzer-016), and the writes of
REQ-CVI-analyzer-017 to 019, are not P4064.

**REQ-CVI-analyzer-053** A write that does not resolve to one declaration
(REQ-CVI-analyzer-021) is not P4064.

**REQ-CVI-analyzer-054** Taking the address of a variable (REQ-CVI-analyzer-014)
that resolves to a declaration qualified `CONSTANT` is P4119.

**REQ-CVI-analyzer-055** A call of a function-block instance that passes it
an argument, `inst(IN := x)`, writes `inst`, and is P4064 when `inst`
resolves to a declaration qualified `CONSTANT`. Only a `VAR_IN_OUT CONSTANT`
parameter can hold such an instance (P4009 rejects any other). A call that
passes no argument, `inst()`, is not P4064.

### Constant inputs

`VAR_INPUT CONSTANT` is a TwinCAT and CODESYS extension, accepted under
`--allow-input-constant`, which those two dialects enable. IEC 61131-3 Edition
2 lets a `VAR_INPUT` be qualified `RETAIN` or `NON_RETAIN` only, and without
the flag the block is P4126. CODESYS documents it as its own extension to
Edition 3, so the `iec61131-3-ed3` dialect does not enable the flag.

Such an input is `CONSTANT` only to the POU that declares it. The caller
supplies its value, as it does for any `VAR_INPUT`, and the declared initial
value is only the default. So the input needs no initial value (P4008 does not
apply), its default is never folded into the body, and it is not `CONSTANT` in
the lowered program (REQ-LOW-lowering-214).

The caller's access follows the vendors' documentation. Both state that a
constant variable, `VAR_INPUT` named among the sections, can be read but not
written through the instance path. CODESYS sets such an input in the
instance's declaration, `inst : FB := (k := 3)`.

**REQ-CVI-analyzer-056** An instance initializer that sets a
`VAR_INPUT CONSTANT` of the block, or of one it extends, is not P4064.

**REQ-CVI-analyzer-057** An assignment to a `VAR_INPUT CONSTANT` is P4064,
in the POU that declares it and through an instance from outside it,
`inst.k := 3`.

**REQ-CVI-analyzer-058** The initial value of a `VAR_INPUT CONSTANT` is not
the value of a constant: `SymbolEnvironment::constant_value` has none for the
input, and an array bound cannot name it.

## Pipeline position

**REQ-CVI-analyzer-040** The transform runs inside `stages::resolve_types`,
after every other transform, so the library that `analyze` returns and
that code generation receives carries the inferred qualifiers.

**REQ-CVI-analyzer-041** The transform introduces no diagnostics: a
program that analyzes cleanly before marking analyzes cleanly after it.

It runs last because it needs bare identifiers already resolved to
variables (`xform_resolve_late_bound_expr_kind`), `ADR` already rewritten
to `ExprKind::Ref` (`xform_resolve_adr`), user functions already in the
function environment and every call's arguments already in normal form
(`xform_resolve_symbol_and_function_environment`,
`xform_bind_call_arguments`). It runs before the semantic rules so
that the rules see the same library code generation will, and so that
REQ-CVI-analyzer-041 is checked by the rules themselves rather than
assumed. The transform is infallible; there is no fallback to revert to.

## Out of scope

- Folding reads of constant variables. This document establishes the
  qualifier and the value a constant holds; the `LEN` fold of #1612 is
  lowering's (REQ-LOW-lowering-205).
- Resolving a member reached through an array element or a nested field
  to its declaration (see REQ-CVI-analyzer-021); such a write blocks every
  declaration of the name.
- Structure-typed variables (see the initializer note above).
- Reference-typed variables (`REF_TO`, `POINTER TO`, `REFERENCE TO`): the
  constancy of a reference says nothing about its target, and no folding
  opportunity depends on it.
