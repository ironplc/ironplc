# Design: Initial Values Completed by the Analyzer

status: implemented
date: 2026-10-11

## Overview

What value a variable starts with is a language rule. This design moves the
rule out of code generation and into the analyzer: an analyzer pass resolves
the starting value of every declaration and completes the declaration's
initializer with it, in place. After the pass an initializer is no longer
only what the program wrote: it is the whole starting value, every field and
element listed, every scalar a literal of the type it is stored as. A back
end can then read the value from the initializer and decide nothing, so that
every back end starts every variable at the same value by construction
(ADR-0056 states the principle).

A declaration holds one answer to what it starts with. The value is not kept
beside the initializer, where the two could disagree; the initializer *is*
the value, and a later lowering works from it.

Code generation runs the pass, on a copy of the analyzed library, as the
first step of lowering. `stages::analyze` does not run it, so the analyzed
library that `check`, the language server, `echo` and the MCP tools read stays
the program as written, and none of them has to tell a value the program
wrote from one the compiler supplied.

The design builds on:

- **[ADR-0045](../adrs/0045-variable-initialization-in-bytecode.md)**:
  initialization runs once, in the init function, before the first scan.
- **[ADR-0024](../adrs/0024-function-local-reinit-via-bytecode-prologue.md)**:
  a function's locals are set again by a bytecode prologue on every call.
- **[Enumeration Code Generation](enumeration-codegen.md)**: an enumeration's
  default comes from the analyzer by `TypeId`, the model this design extends
  to every type.
- **[Subrange Code Generation](subrange-codegen.md)** and
  **[Structure Code Generation](structure-codegen-memory-layout.md)**: the
  storage of the values this design resolves.

## The rule

The starting value of a variable of type `T` is, in order:

1. the declaration's own initializer;
2. else the default `T` declares, through every alias and subrange layer
   (`TYPE MYINT : INT := 7`, `TYPE R : DINT(10..100) := 50`);
3. else `T`'s implicit default: an enumeration's default member, a
   subrange's lower bound, an empty string, `NULL`, or zero;

recursively for every field and element. The default of a structure is the
value of each of its fields by this rule. The default of an array is its
element default in every element. A function block instance starts with the
value its block declares for each input, output and internal variable, with
the instance's own initializer applied over them.

An initializer may state less than the whole value:

- a partial structure initializer (`(z := 4)`) leaves the fields it does not
  name at their defaults;
- an array initializer is expanded: a repetition `2(5)` is two elements, and
  `n()` is `n` elements at the element default;
- an element of an array of arrays that the initializer gives an array
  initializer (`[[1, 2], [3]]`) starts at the value a variable of the
  element's type with that initializer starts at;
- an array initializer with fewer values than elements leaves the rest at
  the element default; one with more cannot be completed, and is left as
  written.

The rule is the same for program variables, globals, function and method
locals (`VAR` and `VAR_TEMP`), the result of a function or method, function
block fields, structure fields and array elements.

```
TYPE
    MYINT : INT := 7;
    R2 : DINT(10..100);
    P : STRUCT x : R2; y : INT := 3; END_STRUCT;
END_TYPE
VAR
    m : MYINT;                               (* 7 *)
    r : R2;                                  (* 10 *)
    p : P := (y := 4);                       (* (x := 10, y := 4) *)
    a : ARRAY[1..4] OF MYINT := [1, 2(5)];   (* [1, 5, 5, 7] *)
END_VAR
```

## 1. The completed initializer

The analyzer completes the value slot of each declaration's initializer, and
keeps the kind of initializer and the type it names:

| Type | Completed initializer |
|---|---|
| elementary, or an alias of one | `Simple` with its constant: `TRUE`/`FALSE` for a `BOOL`, an integer literal for an integer or bit string, a real literal for a `REAL` or `LREAL`, a duration, date or time-of-day literal for those types |
| enumeration | `EnumeratedType` or `EnumeratedValues` with its member |
| subrange | `Subrange` with its value |
| string | `String` with its literal, of the string's width and never longer than it |
| reference | `Reference` with `NULL` or `REF(x)` |
| array | `Array` with every element, listed flat in storage order (the last subscript varies fastest), whatever the array's shape |
| structure | `Structure` with every field, in declaration order |
| function block | `FunctionBlock` with every input, output and internal variable, in declaration order |

An element or field holds a value of the same form: a literal, a member, an
`Expression` (`NULL`, or a member expression, which is evaluated when the
variable is initialized; `--allow-struct-initializer-expressions`), a list of
elements, or a list of fields. `ArrayInitialElementKind::Structure` holds an
element that is a structure. An element the program gave as an array
initializer (`ArrayInitialElementKind::Array`) is listed flat with the
others, so no completed initializer holds one. A literal that initializes a
type of another form is rewritten as one of that type (`r : REAL := 2` holds
`2.0`), at the span it was written at.

Every part the program did not write at the declaration -- the type's
default, a field a partial initializer leaves out, the elements an array
initializer does not reach -- has a synthesized span
(`SourceSpan::synthesized`), so that a part the compiler supplied can be told
from one the program wrote.

```
p : P := (y := 4);       (* completed: (x := ~10, y := 4), ~ synthesized *)
a : ARRAY[1..4] OF MYINT := [1, 2(5)];   (* [1, 5, 5, ~7] *)
```

A function's or method's result, which the program declares only by its
return type, gets a `VarDecl` of its own (`FunctionDeclaration::result`,
`MethodDeclaration::result`) whose initializer is completed the same way.

A value is range-checked before it is written: a constant outside its type
is reported by a rule, and the declaration's initializer is left as written.

## 2. Analyzer

The defaults of declared types are resolved once per `TypeId`
(`TypeDefaults`) right after declaration types are resolved, while each
`TYPE` declaration still names the types it was written with. They are kept
on the `SemanticContext`; they are analyzer-internal, and no back end reads
them. Each declaration's initializer is completed by
`xform_resolve_initial_values::apply`, which is to run after implicit
conversions are recorded and after the range rule checks the literals the
program wrote, so that an expression member carries its conversions.
`analyze` does not run it: code generation runs it on a copy of the
analyzed library (section 3), and its tests run it on the library `analyze`
returns. The value is built from the same leaves an initializer holds
and written back as the initializer; it is not kept anywhere else.

### Completed initializers

**REQ-IV-analyzer-001** The analyzer completes the initializer of every declaration that holds a value so that its value slot holds the declaration's starting value, and leaves the initializer of a `VAR_IN_OUT` or `VAR_EXTERNAL`, which names another variable, as written.

**REQ-IV-analyzer-002** Every part of a completed initializer the program did not write at the declaration -- a default, a field the initializer leaves out, an element it does not reach -- has a synthesized span, and every part it wrote keeps its own.

**REQ-IV-analyzer-003** A scalar value is a literal of the kind its type stores, at the span the program wrote it: an integer literal that initializes a `REAL` is rewritten as a real literal, and one that initializes a `BOOL` as `TRUE` or `FALSE`.

**REQ-IV-analyzer-004** A function's or method's result, which the program declares only by its return type, gets a `VarDecl` of its own (`FunctionDeclaration::result`, `MethodDeclaration::result`) whose initializer holds the default of the return type.

**REQ-IV-analyzer-005** A function local and a global of the same name get the value their own declarations give: values are recorded on declaration nodes, never looked up by scope and name.

**REQ-IV-analyzer-006** A declaration whose initializer states no value and is of a kind that cannot hold its type's value (a top-level `VAR_GLOBAL` of a structure type, which the type resolver does not classify) is completed in the kind its type takes.

### Structures

**REQ-IV-analyzer-010** A structure field declared with an initializer (`a : INT := 5`) starts at it in every variable of the structure type.

**REQ-IV-analyzer-011** A structure field of an alias type (`b : MYINT` with `MYINT : INT := 7`) starts at the alias's declared default.

**REQ-IV-analyzer-012** A structure field of a subrange type with a declared default (`r : RNG` with `RNG : INT(1..10) := 5`) starts at that default.

**REQ-IV-analyzer-013** A `STRING` field starts at its declared default, and a structure initializer's value for it replaces the default.

**REQ-IV-analyzer-014** An `ARRAY` field starts at its declared default, and a structure initializer's value for it replaces the default.

**REQ-IV-analyzer-015** A partial structure initializer leaves the fields it does not name at their defaults.

**REQ-IV-analyzer-016** Structures nested in structures, and structures in arrays in structures, start at the defaults of their innermost fields.

**REQ-IV-analyzer-017** A structure field of an inline subrange type that states a value (`level : INT (0..15) := 3`) starts at it, and one that states none at the lower bound.

### Scalars

**REQ-IV-analyzer-020** A program variable of an alias type with a declared default (`m : MYINT`) starts at the default.

**REQ-IV-analyzer-021** A variable of a subrange type with a declared default (`R : DINT(10..100) := 50`) starts at the default.

**REQ-IV-analyzer-022** A program variable, a function local and a function block output of a subrange type without a declared default start at its lower bound.

**REQ-IV-analyzer-023** A function's `VAR_TEMP` declared with an initializer starts at it and is flagged to start again on every call.

**REQ-IV-analyzer-024** The result of a function returning an enumeration with a declared default starts at that default.

**REQ-IV-analyzer-025** The result of a function returning a subrange starts at its lower bound.

### Arrays

**REQ-IV-analyzer-030** An array initializer's repetitions are expanded, and an empty repetition `n()` gives `n` elements at the element default.

**REQ-IV-analyzer-031** An array initializer with fewer values than elements leaves the rest at the element default, which is the element type's declared default when it has one.

**REQ-IV-analyzer-032** Every element of an array of structures starts at the structure's default.

**REQ-IV-analyzer-033** An array initializer with more values than the array has elements is left as written.

**REQ-IV-analyzer-034** An array's value lists every element flat, in storage order, whatever the array's shape: an array of arrays lists the elements of its innermost arrays, as an initializer may.

**REQ-IV-analyzer-035** An element of an array of structures that the initializer gives a structure initializer (`(y := 4)`) starts with those fields applied over the structure's default, and a repetition of one (`2((x := 20))`) gives each element it covers the same fields.

**REQ-IV-analyzer-036** An element of an array of arrays that the initializer gives an array initializer (`[[1, 2], [3]]`) starts at the value a variable of the element's type with that initializer starts at, a repetition of one (`2([4, 5])`) gives each element it covers the same values, and an empty repetition `n()` in such an initializer gives `n` elements at their default.

### Function block instances and references

**REQ-IV-analyzer-040** An instance of a standard function block starts with its member initializer applied over the block's defaults.

**REQ-IV-analyzer-041** An instance of a user-defined function block starts with its member initializer applied over the values the block declares for its variables.

**REQ-IV-analyzer-043** An instance of a user-defined function block that `EXTENDS` another also starts with a value for each variable it inherits, the value the block that declares it declares, listed before its own from the root of its chain down, and its member initializer may name an inherited variable.

**REQ-IV-analyzer-042** A reference starts at `NULL` unless its initializer names a variable (`REF(x)`), which it then refers to.

### Omitted inputs of standard functions

An input a call of a standard function omits takes the default of the type
it has in the call, the value a variable of that type starts with when its
declaration states none (see [Call Binding](call-binding.md)). The pass
writes that value in its place, so lowering reads it as it reads any
constant. No expression writes the value of an array, a structure or a
function block instance, so for an input of one of those types the pass
keeps the omitted input and records in it the input as a declaration of its
type, whose initializer it completes with the value, as it does a function's
result: lowering reads the value from that declaration, as it reads any
declaration's.

**REQ-IV-analyzer-045** An input a call of a standard function omits is replaced by the default of the type the analyzer gave it: `MN` of `LIMIT(IN := i, MX := 5)` on an `INT` by `0`, `IN2` of `ADD(IN1 := t)` on a `TIME` by a zero duration, and `IN2` of `CONCAT(IN1 := s)` by `''`; one of a type with a declared default by that default; and one of a structure or an array type holds a declaration of its type completed with that default: `IN0` of `SEL(G := TRUE, IN1 := p)` on a `Point` with field defaults `x := 1` and `y := 2` holds `IN0 : Point := (x := 1, y := 2)`.

### Re-initialization

**REQ-IV-analyzer-050** The `VAR`, `VAR_TEMP` and `VAR_OUTPUT` declarations of a function or method, and its result, and the `VAR_TEMP` declarations of a program or function block, are flagged (`reset_on_call`) to start again on every call, a program's once each scan; a program's and a function block's other variables, its outputs included, and a function's inputs, are not.

## 3. Code generation

`ironplc_codegen::compile` first runs `xform_resolve_initial_values::apply`
on a copy of the analyzed library, then reads each value from the completed
initializer (`codegen/src/initial_value.rs`), against the declared type, and
decides only where each value is stored and which stores to emit.
The variable table and the data region start cleared, so the init function
omits a store that would leave storage as it starts: an elementary scalar of
value zero, an array element or a field of an array element that is zero.
An enumeration, a subrange and every field of a structure variable are
stored whatever their value, as the init function has always stored them.
The prologue of a function or method stores every flagged value whatever it
is, since it overwrites what the last call left.

**REQ-IV-codegen-001** A declaration whose initializer reaches code generation without a complete value is reported as an internal error rather than given a default.

**REQ-IV-codegen-010** A structure variable's fields start at the defaults the structure declares.

**REQ-IV-codegen-011** A structure field of an alias type starts at the alias's declared default.

**REQ-IV-codegen-012** A structure field of a subrange type starts at the subrange's declared default.

**REQ-IV-codegen-013** A `STRING` field starts at its declared default, or at the value a structure initializer gives it.

**REQ-IV-codegen-014** An `ARRAY` field's elements start at its declared default, or at the values a structure initializer gives them.

**REQ-IV-codegen-015** A structure field of an inline subrange type starts at the value its declaration states, and at the lower bound when it states none.

**REQ-IV-codegen-020** A program variable of an alias type starts at the alias's declared default.

**REQ-IV-codegen-021** A variable of a subrange type with a declared default starts at the default.

**REQ-IV-codegen-022** A program variable, a function local and a function block output of a subrange type start at its lower bound.

**REQ-IV-codegen-023** A function's `VAR_TEMP` is reset to its initial value on every call.

**REQ-IV-codegen-024** A function returning an enumeration that assigns no result returns the enumeration's declared default.

**REQ-IV-codegen-025** A function returning a subrange that assigns no result returns its lower bound.

**REQ-IV-codegen-026** A function block's `VAR_TEMP` is reset to its initial value on every call of every instance, whatever the last call of that or another instance left in it.

**REQ-IV-codegen-030** An array of strings initialized with an empty repetition holds empty strings in the elements it covers.

**REQ-IV-codegen-031** An array initializer with fewer values than elements leaves the rest at the element type's default.

**REQ-IV-codegen-032** Every element of an array of structures starts at the structure's default.

**REQ-IV-codegen-033** A program whose array initializer has more values than elements does not reach code generation: analysis reports P4077.

**REQ-IV-codegen-034** An element of an array of structures that the initializer gives a structure initializer starts at the fields it names, and at the structure's defaults for the rest.

**REQ-IV-codegen-035** A program whose structure or function block instance initializer names a field its type does not have does not reach code generation: analysis reports P4109.

**REQ-IV-codegen-036** A program whose array initializer gives an element a value of the wrong form -- a constant for a structure element, a structure initializer for any other -- does not reach code generation, whether the initializer is a variable's, a type's default or a structure field's: analysis reports P4022.

**REQ-IV-codegen-037** An element of an array of arrays that the initializer gives an array initializer starts at the values it lists, and at the default of the inner array's element type for the rest; an element the initializer does not reach starts at the inner array type's default.

**REQ-IV-codegen-038** A program whose array initializer gives an array initializer to an element that is not an array, or gives the elements of an array of arrays both array initializers and values of their innermost elements, does not reach code generation: analysis reports P4022.

**REQ-IV-codegen-040** A function block instance starts with the values its block declares for its variables, with the instance's member initializer applied over them.

**REQ-IV-codegen-041** A function block member initialized by an expression (an extension) is evaluated when the instance is initialized.

**REQ-IV-codegen-042** A structure or array field of a function block instance -- its `VAR`, `VAR CONSTANT`, `VAR_INPUT` or `VAR_OUTPUT` -- starts with the value its block declares, with the instance's member initializer applied over it, in a run of its own for each instance.

**REQ-IV-codegen-043** A function block instance that a field of another instance holds starts with the values its block declares, to any depth, each instance with its own.

## 4. What changes for an existing program

A program whose variables started at the right values keeps the same
container bytes, with three exceptions:

- An initializer that states the value storage already starts at (`:= 0`,
  `:= FALSE`, `:= ''`, a zero array element) is no longer stored, because
  codegen sees the value and not whether the program wrote it.
- Function block fields and array elements of a reference type are now
  stored `NULL`, where they started at variable-table index 0, a reference
  to an unrelated variable.
- A function's `VAR_TEMP` is reset on every call, as its `VAR` is; it kept
  the value the last call left.

A program that states a subrange value its subrange cannot hold -- a
subrange type's declared default (`TYPE R : DINT(10..100) := 500`) or a
structure field's value (`x : INT (0..15) := 20`) -- is now reported as a
constant overflow. Both values were ignored, the variable starting at the
lower bound.

## Out of scope

- Where storage lives: slot and data-region layout, and descriptors.
- `RETAIN` and `PERSISTENT` semantics.
- The call-style function block initializer `name : FB(args)`, which stays
  refused by `rule_function_block_call_unsupported`.
- An expression initializer for a structure field, which codegen refuses as
  not implemented, and a non-empty initial value for a `STRING` nested inside
  an array element, whose header codegen does not write.
- Function block fields of a structure or array type that holds a string,
  which have no storage of their own in an instance; a non-empty starting
  value for one is refused as not implemented. A string field has storage of
  its own, and its starting value is stored as any other field's
  (REQ-LOW-codegen-228 in [Lowered Program](lowered-program.md)).
