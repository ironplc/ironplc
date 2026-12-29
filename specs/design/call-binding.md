# Design: Call Binding

status: implemented
date: 2026-10-12

## Overview

A call is a language decision in four parts: what it reaches (which
function, which function block, which method body), how each argument binds
to a parameter, what an omitted input does, and the order the arguments are
evaluated in. The analyzer decides all four, and code generation, and the
lowering that replaces it ([Lowered Program](lowered-program.md)), lower its
answer rather than deciding again. This follows
[ADR-0056](../adrs/0056-analyzer-records-implicit-conversions-in-the-ast.md)
and [ADR-0058](../adrs/0058-the-analyzer-decides-and-lowering-translates.md):
a decision that can make a program invalid is the analyzer's.

A function is found by its name in the function environment, which no stage
after the analyzer can match differently: a user-defined function cannot
share a standard function's name. So [What a call reaches](#what-a-call-reaches)
is about function blocks and methods, and the rest of this design is about
every kind of call.

## What a call reaches

### Function blocks

A function block instance is the type its declaration resolved to
(`VarDecl::type_id`). A standard function block is a property of that type,
not of its spelling: the type environment records which standard block each
of its standard types is (`TypeAttributes::standard_block`), and a type
without that record is a user-defined block, whatever its name. Code
generation asks the type which VM block runs it.

**REQ-CB-analyzer-001** Every standard function block type in the type
environment records which standard block it is, and a counter records the
integer type it counts in.

**REQ-CB-analyzer-002** A user-defined function block named like a standard
one, such as `CTU_UINT`, records no standard block.

**REQ-CB-codegen-001** An instance of a user-defined function block named
like a standard one runs the user-defined block's body.

**REQ-CB-codegen-002** An instance of a standard function block runs the VM
block for its recorded identity.

An instance of a block that `EXTENDS` another has the inputs, in-outs and
outputs each block up its chain declares as well as its own, and a call binds
them alike. The type environment lists an instance's fields from the root of
the chain down (`TypeEnvironment::instance_fields`), so normal form writes
the inherited arguments first. Code generation lays out the fields a derived
block inherits before its own, so a call binds them as it does the block's own.

**REQ-CB-analyzer-053** A call to a block that `EXTENDS` another binds an argument to an input or output the block inherits as it does one the block declares, and writes the inherited arguments first: with `count` and `seen` declared by the base and `speed` and `twice` by the derived block, `d(twice => r, speed := x, seen => s, count := 3)` binds as `d(count := 3, speed := x, seen => s, twice => r)`, and `d(1, 2)` as `d(count := 1, speed := 2)`.

### Methods

A method call resolves statically
([ADR-0041](../adrs/0041-staged-method-and-interface-dispatch.md), case 1):
the receiver's block's own method of that name, or else the nearest one in its
`EXTENDS` chain. The receiver's block is the instance's declared block, the
enclosing block for `THIS^`, and the block that one `EXTENDS` for `SUPER^`.

The analyzer answers with one walk of the chain,
`callee_resolution::FunctionBlocks::resolve_method`. `MethodOwners` keeps its
answers without borrowing the library, for the recording pass, which consumes
the library as it folds it, and for code generation, which calls a method by
the block that declares it.

**REQ-CB-analyzer-003** A method call on an instance resolves to the method
the instance's block declares, or else to the one the nearest block in its
`EXTENDS` chain declares.

**REQ-CB-analyzer-004** A method the instance's block declares is resolved
before a method of the same name that a block it extends declares.

**REQ-CB-analyzer-005** A call through `THIS^` starts the search at the
enclosing function block, and a call through `SUPER^` at the block that one
`EXTENDS`.

**REQ-CB-analyzer-006** `THIS^` outside a function block, and `SUPER^` in a
block that extends nothing, start the search at no block.

**REQ-CB-analyzer-068** A call through `THIS^` of a method that a block
extending the enclosing block, directly or through others, declares again is
reported as not implemented (P9999): on an instance of that block it would
run the override, which takes dynamic dispatch. A call through `SUPER^` runs
the base's method whatever block extends the enclosing one, so it is not.

Inside a function block, its body and its methods may call a method the block
declares or inherits by its name alone, `Check(a, b);` or `r := Sq(x);`: the
internal method call of IEC 61131-3 Edition 3, which CODESYS and TwinCAT
accept too. `xform_resolve_self_method_calls` writes it as the call through
`THIS^` it is, so every later pass checks, binds and lowers it as one.

**REQ-CB-analyzer-069** In a function block's body or one of its methods, a
call by a bare name, as a statement or in an expression, of a method the block
declares or inherits is a call of that method through `THIS^`.

**REQ-CB-analyzer-070** A bare name in such a call names, in order: a variable
the scope may use, so a function block instance of the name is invoked; then a
method the block declares or inherits; then a function. A method hides a
function of its name, a standard function included. The variable of a global
variable list is found after the method
([Variable Binding](variable-binding.md), REQ-VB-analyzer-077). A call written with a
library prefix names a function. A program's own methods are reached by their
bare name too, which is not supported yet (P9999).

A statement may also call a function by its bare name and discard the result,
`F_T('x');`: a TwinCAT and CODESYS extension that IEC 61131-3 Edition 2 does
not have, gated by `--allow-function-call-statement`. The parser reads it as
the invocation of a function block instance, as it reads `Check(a, b);`.
`xform_resolve_late_bound_expr_kind` decides what it is once the symbol
environment exists, and `xform_resolve_self_method_calls` then makes it a
call of the block's own method where REQ-CB-analyzer-070 says the name is one.

**REQ-CB-analyzer-071** A call statement `F(args);` whose name is not a
variable the scope may use, nor the enclosing block's method, but is a
function, a standard function included, is a call of that function whose
result is discarded. Its arguments are checked and bound as those of a call
in an expression are. Any other call statement is the invocation of a
function block instance, and one whose name is not a variable in scope is
P4012.

**REQ-CB-analyzer-072** Without `--allow-function-call-statement`, a call
statement of a function is P4113. The `codesys` and `twincat` dialects set the
flag.

TwinCAT and CODESYS also declare a function without a return type,
`FUNCTION F` followed directly by its variables, which IEC 61131-3 Edition 2
does not have. Such a function has no result, so a statement is the only way
to call it.

**REQ-CB-analyzer-073** A function declared without a return type has no
result: its name is not a variable in its body. Without
`--allow-function-without-return-type`, the declaration is P4114. The
`codesys` and `twincat` dialects set the flag.

**REQ-CB-analyzer-074** A call of a function declared without a return type
in an expression is P4115. A call statement of it (REQ-CB-analyzer-071) is
not.

**REQ-CB-analyzer-007** The arguments of a call to an inherited method are
converted to the declared types of that method's parameters.

**REQ-CB-codegen-003** A method a base block declares runs when it is called
on an instance of a derived block, when the base block declares no fields.

**REQ-CB-codegen-004** A method a derived block declares runs in place of a
method of the same name its base declares, and the base's method still runs
on an instance of the base.

**REQ-CB-codegen-005** A call on an instance of a derived block to a method
of a base block that declares fields runs the base's method on the fields the
derived instance inherits (REQ-LOW-codegen-178).

A call through `THIS^` or `SUPER^` runs the method on the instance the
calling body runs on (REQ-LOW-lowering-221, REQ-LOW-codegen-222).
`rule_method_call_declared` reports a call through `THIS^` of a method a
block extending the calling block overrides as not implemented (P9999): on
an instance of that block it would run the override, which takes dynamic
dispatch (ADR-0041 Phase 2).

## How arguments bind

### Normal form

The analyzer records how a call's arguments bind in the call itself, in the
language's own terms: it writes the arguments in **normal form**. A pass,
`xform_bind_call_arguments`, runs before the semantic rules and rewrites each
function, function block and method call whose arguments bind:

- one named input for each `VAR_INPUT` or `VAR_IN_OUT` the call supplies, in
  the order the callee declares them, a positional argument named after the
  input it binds to;
- for a call of a standard function, also one named input for each
  `VAR_INPUT` the call omits, at its place in that order, whose value is an
  omitted input (`ExprKind::OmittedInput`);
- then one output assignment for each `VAR_OUTPUT` the call reads, in
  declaration order, keeping its negation.

Every stage after the binding pass reads a standard function's inputs by
position: the type resolver, the rules, the recording pass and lowering all
take the first input as the first parameter. A standard function's normal
form therefore lists every input the function declares, so that an input the
call omits cannot shift the ones after it. An omitted input is not source
syntax and appears nowhere else. Its name and value have synthesized spans,
so a renderer that shows the program as written leaves it out.

An output assignment also records the value the call stores in its target
(`Output::value`): the output the call leaves, `ExprKind::CallOutput(q)`,
and `NOT` of it for a negated output, written where the output is named. A
call output is not source syntax and appears nowhere else. It is read where
the call leaves its outputs: for a function block, the instance's field, so
it is the value `v := inst.q` after the call would assign; for a function or
a method, the output variable of the callee, which no other call can have
changed before it is read, since a function or method does not recurse.
Lowering reads it from the temporary the call passes for the output
([Lowered Program](lowered-program.md), REQ-LOW-lowering-092). It has the
type the output is declared with, `inst.q`'s for a function block.
The rules check it against the target, and the recording pass converts it
to the target's type, as they do an assigned value's
([Implicit Conversions](implicit-conversions.md)). A negated output that is
not a `BOOL` is P4083, and nothing else is reported for it: the `NOT` is the
analyzer's, not an operation the program wrote.

The callee of a method call is the method its receiver's block declares or
inherits ([Methods](#methods)), so a call to an inherited method is written
in the order the base block's method declares its parameters, and a call
through `THIS^` or `SUPER^` in the order of the method that receiver reaches.

A positional argument of a function binds to its `VAR_INPUT` and
`VAR_IN_OUT` parameters in declaration order, where a function block's or
method's binds to its `VAR_INPUT` parameters alone. An extensible function,
such as `ADD` or `MUX`, takes inputs beyond the ones it declares, named by
counting on from its last declared input: `IN3` after `IN1` and `IN2`.

IEC 61131-3 has two call forms, the formal call and the non-formal call
(IEC 61131-3:2003 2.5.1.1, table 19 a), and a call that mixes named and
positional inputs is neither. CODESYS and TwinCAT also take a call that passes
its first inputs by position and the rest by name, as in
`co_refract_forward(old_alt, P := P, T := T, clamped => c)`. With
`allow_positional_prefix_call`, which their dialects enable, positional inputs
may come before the named ones. They bind as a positional call's do, to the
first inputs in declaration order, and the named ones bind by name. An input
neither supplies is omitted as it is from a formal call ([Omitted
inputs](#omitted-inputs)). A named input that names an input a positional one
binds to names it twice. Output assignments may come anywhere, as in any
call.

TwinCAT also takes a call that names its first inputs and passes the rest by
position, as TcUnit 1.3.1 does in `FIND(STR1 := TestSuiteName, '.')` and
`File.Write(BufferPointer := ADR(Buffer), Xml.Length)`. With
`allow_positional_after_named_call`, which the TwinCAT dialect enables, named
inputs may come before positional ones when they name the first inputs a
positional call binds to, in that order. The positional inputs bind to the
inputs after them, in declaration order, and an input neither supplies is
omitted as from a formal call. Without the flag that call is P4145, so the
problem names the flag that takes it. Any other positional input after a named
one is still a mix (P4001), as in `F(b := 1, 2)` for a function with inputs
`a`, `b` and `c`: whether `2` binds to `a`, to `c` or to `b` a second time
depends on a binding rule no source records, and on TcUnit's calls every
reading agrees.

Both vendors' manuals say a call may not mix the two forms, and their one
example passes a positional input after a named one. TcUnit 1.3.1, a released
library saved by TwinCAT 3.1.4022, is the evidence that TwinCAT builds named
first inputs before positional ones; it is the only evidence, so the shape it
writes is the one accepted. TwinCAT builds the
prefix form: AstroBROT's `FB_CO_REFRACT`, built by TwinCAT 3.1.4024 in the
library's own CI, calls `co_refract_forward` this way. STruC++, checking its
rules against CODESYS 3.5.22.20, found that CODESYS rejects a positional input
after a named one, and accepts it before.

A parameter is named as its callee declares it, so with the callee's scope it
is the declaration's `DeclRef` ([Variable Binding](variable-binding.md)). A
call whose arguments do not bind keeps them as written, and the problem is
reported: by `rule_function_block_invocation` or `rule_method_call_declared`
for a function block or method call; for a function call, a parameter named
twice or a name that is no parameter by the pass itself, and mixed arguments
or the argument count by `rule_function_call_declared`.
`call_binding::bind` is the one binder: the pass, the rules' diagnostics and
the normal form all come from it.

A pass after the binding pass that builds a call builds it in normal form:
the implicit conversion pass writes `ADD(a, b, c)` as `ADD(IN1 := ADD(IN1 :=
a, IN2 := b), IN2 := c)` when each step computes at its own type.

**REQ-CB-analyzer-020** A function block call whose arguments bind is written
with one named input for each input or `VAR_IN_OUT` it supplies, in the
block's declaration order, followed by its output assignments in declaration
order.

**REQ-CB-analyzer-021** A positional input binds to the `VAR_INPUT` at its
position among the block's `VAR_INPUT` declarations, and a positional call
supplies one for each (P4003).

**REQ-CB-analyzer-022** A named input binds to the `VAR_INPUT` or
`VAR_IN_OUT` of that name, and an output assignment to the `VAR_OUTPUT` of
that name. Any other name is P4002 or P4004.

**REQ-CB-analyzer-023** A call that mixes named and positional inputs is
P4001, and nothing else is reported for it, unless every positional input comes
before the named ones and `allow_positional_prefix_call` is set
(REQ-CB-analyzer-063), or the named inputs name the first inputs, in order,
before the positional ones (REQ-CB-analyzer-075, REQ-CB-analyzer-076).

**REQ-CB-analyzer-024** A function, function block or method call that names
a parameter twice is P4024.

**REQ-CB-analyzer-025** A call of a standard function block is bound and
checked by the same rules as a call of a user-defined one.

**REQ-CB-analyzer-026** A negated output assignment (`NOT q => v`) whose
output is not a `BOOL` is P4083, and nothing else, of a function block, a
function and a method call alike.

**REQ-CB-analyzer-027** A negated output assignment keeps its negation.

**REQ-CB-analyzer-028** A method call whose arguments bind is written with one
named input for each input or `VAR_IN_OUT` it supplies, in the order the
method it resolves to declares them, inherited or not.

**REQ-CB-analyzer-029** A positional argument of a method call binds to the
`VAR_INPUT` at its position among the method's `VAR_INPUT` declarations, never
to a `VAR_IN_OUT`.

**REQ-CB-analyzer-030** A method call through `THIS^` or `SUPER^` is written in
the order of the method that receiver reaches.

**REQ-CB-analyzer-031** A function call whose arguments bind is written with
one named input for each input or `VAR_IN_OUT` it supplies, in the function's
declaration order.

**REQ-CB-analyzer-032** A positional argument of a function call binds to the
`VAR_INPUT` or `VAR_IN_OUT` at its position among the function's `VAR_INPUT`
and `VAR_IN_OUT` declarations.

**REQ-CB-analyzer-033** A further input of an extensible function is named by
counting on from its last declared input, and binds in number order after the
declared ones; one numbered past the inputs the call supplies is P4023.

**REQ-CB-analyzer-063** With `allow_positional_prefix_call`, a function,
function block or method call whose positional inputs all come before its
named inputs binds: the positional inputs to the first inputs a positional call
binds to, in declaration order, and the named ones by name. With inputs `a`,
`b` and `c` and an output `q`, `F(1, c := 3, q => t)` binds as `F(a := 1,
c := 3, q => t)`.

**REQ-CB-analyzer-064** With `allow_positional_prefix_call`, a call with a
positional input after a named one is P4001, and nothing else is reported for
it, unless the named inputs name the first inputs, in order, before the
positional ones (REQ-CB-analyzer-075, REQ-CB-analyzer-076).

**REQ-CB-analyzer-065** With `allow_positional_prefix_call`, a named input that
names an input a positional input before it binds to is P4024.

**REQ-CB-analyzer-066** With `allow_positional_prefix_call`, a call whose
positional inputs before its named ones are more than the inputs they bind to
is P4018 for a function call and P4003 for a function block or method call.

**REQ-CB-analyzer-067** The help of P4001 says how to write the call in the
dialect: with `allow_positional_prefix_call`, that positional inputs come
before named ones; without it, to name every input or none, and that CODESYS
and TwinCAT take positional inputs before named ones
(`--allow-positional-prefix-call`).

**REQ-CB-analyzer-075** With `allow_positional_after_named_call`, a function,
function block or method call whose inputs are named inputs, then positional
ones, binds when the named inputs name the first inputs a positional call
binds to, in that order: the named ones by name, and the positional ones to
the inputs after them, in declaration order. With inputs `a`, `b` and `c` and
an output `q`, `F(a := 1, 2, q => t)` binds as `F(a := 1, b := 2, q => t)`.

**REQ-CB-analyzer-076** Without `allow_positional_after_named_call`, the call
of REQ-CB-analyzer-075 is P4145, and nothing else is reported for it. Its help
names `--allow-positional-after-named-call`.

**REQ-CB-analyzer-077** With `allow_positional_after_named_call`, a call with
a positional input after a named one that is not the call of
REQ-CB-analyzer-075, such as `F(b := 1, 2)` or `F(a := 1, 2, c := 3)`, is
P4001, and nothing else is reported for it.

**REQ-CB-analyzer-078** With `allow_positional_after_named_call`, a call of
REQ-CB-analyzer-075 whose named and positional inputs together are more than
the inputs a positional call binds to is P4018 for a function call and P4003
for a function block or method call.

**REQ-CB-analyzer-054** `MIN` and `MAX` are extensible, as IEC 61131-3 table
31 declares them and as `ADD`, `MUL` and `MUX` are here: their declared inputs
`IN1` and `IN2` continue as `IN3`, `IN4`, ... with no upper bound, so
`MAX(a, b, c)` binds and is not P4018.

**REQ-CB-analyzer-055** `CONCAT` is extensible, as IEC 61131-3 declares it in
its table of character string functions: its declared inputs `IN1` and `IN2`
continue as `IN3`, `IN4`, ... with no upper bound, so `CONCAT(a, b, c)` binds
and is not P4018.

**REQ-CB-analyzer-056** With a base set that does not declare `CONCAT`
extensible, as the `codesys` base set, `CONCAT` takes exactly `IN1` and `IN2`,
as CODESYS and TwinCAT declare it, so `CONCAT(a, b, c)` is P4018. The
`iec61131-3-ed2` and `iec61131-3-ed3` base sets declare it extensible.

**REQ-CB-analyzer-034** A named input of a function call that names no
parameter of the function is P4023.

**REQ-CB-analyzer-035** A call the implicit conversion pass builds is in
normal form.

**REQ-CB-analyzer-060** A formal call of a standard function whose arguments bind is written with one named input for each input the function declares, in declaration order, an input the call omits as an omitted input: `LIMIT(MX := 5, IN := t)` binds as `LIMIT(MN := <omitted>, IN := t, MX := 5)`, `SEL(IN1 := t)` as `SEL(G := <omitted>, IN0 := <omitted>, IN1 := t)`, and `ADD(IN1 := t)` as `ADD(IN1 := t, IN2 := <omitted>)`. Binding the normal form again leaves it unchanged.

**REQ-CB-analyzer-036** Each output assignment of a function block call whose
arguments bind records the value the call stores in its target, written
where the output is named: the call output `q`, of the type `inst.q` has, for
`q => v`, and `NOT` of the call output `done` for `NOT done => d`, for a
user-defined and a standard block.

**REQ-CB-analyzer-037** Each output assignment of a function or method call
whose arguments bind records the call output it stores, of the type the
function or method declares the output with: `CallOutput(q)` of an `LINT`
for `q => l` on a function, and `CallOutput(mq)` of a `REAL` for `mq => lr`
on a method.

**REQ-CB-analyzer-038** An output assignment is checked against its target as
the assignment of the value it stores is: a structure output `p` stored in a
target of the identical type, `f(p => q)`, is accepted as `q := f.p` is, and
one stored in a target of another type is P2037.

**REQ-CB-codegen-020** A function block call with positional inputs stores
them in the block's `VAR_INPUT` parameters in declaration order.

**REQ-CB-codegen-021** A positional call of a standard function block stores
its inputs.

**REQ-CB-codegen-022** A negated output assignment stores the inverse of the
output.

**REQ-CB-codegen-023** A method call with positional inputs passes them to the
method's `VAR_INPUT` parameters in declaration order.

**REQ-CB-codegen-024** A method call that binds a `VAR_IN_OUT` is reported as
not implemented (P9999), not passed by value. Lowering passes it by
reference.

**REQ-CB-codegen-025** A function call with named inputs computes what the
positional call with the same inputs in declaration order computes.

**REQ-CB-codegen-026** A positional argument of a call to a user-defined
function that reaches code generation is not compiled: the analyzer names
every argument of a call it binds, and lowering does not lower an unnamed
one, so its statement is reported as not implemented (P9999).

### Evaluation order

A call evaluates its arguments in the order of its normal form: inputs in the
order the callee declares them, then, after the call, outputs in declaration
order. Functions and methods already evaluate their arguments in parameter
order; a function block call used to evaluate its inputs in the order it
wrote them.

**REQ-CB-codegen-040** A function block call evaluates its inputs in the order
the block declares them, whatever order the call writes them in.

**REQ-CB-codegen-041** A method call evaluates its inputs in the order the
method declares them, whatever order the call writes them in.

**REQ-CB-codegen-042** A function call evaluates its inputs in the order the
function declares them, whatever order the call writes them in.

### Omitted inputs

A function block instance keeps its variables between calls, so an input a
call does not supply keeps the value it had: from the previous call, or its
initial value on the first. The normal form records that by leaving the input
out. A method has no such state: its inputs are fresh on every call, and an
initial value on one is not a default, so a method call supplies every input
and `VAR_IN_OUT` (P4018).

A formal call of a user-defined function may omit a `VAR_INPUT`, which then
starts from its initial value: the one its declaration gives, or its type's.
IEC 61131-3:2003 2.5.1.1 says, of feature 1 of table 19 a), that "any
variable not assigned a value in the list shall have the default value, if
any, assigned in the function specification, or the default value for the
associated data type", and ed.3 6.6.1.7.1 keeps the rule, so it needs no
edition or dialect flag. A call with no inputs is a formal call that omits
them all, as the table allows a formal call any number of variables. The normal form records an omitted input by leaving it out, as
for a function block, and lowering passes the value the input's completed
initializer gives ([Lowered Program](lowered-program.md),
REQ-LOW-lowering-210).

A `VAR_IN_OUT` names the caller's variable, so it has no initial value to
take: a call that omits one is P4018. 2.5.1.1 rule 16 makes it an error for a
`VAR_IN_OUT` of a function invocation not to be "properly mapped" to a
variable.
A positional call supplies every input and `VAR_IN_OUT` (P4018): table 19 a)
gives it "exactly the same number of arguments" as the function declares.

The rule is the same for a standard function: the table's own example,
`LIMIT(EN := COND, IN := B, MX := 5, ENO => TEMPL)`, gives the omitted `MN` its
default of 0. A standard function declares no initial values, so an input a
formal call of one omits takes the default of the type it has in the call, as
a variable of that type starts with ([Initial Values](initial-values.md)): 0,
`FALSE`, `''`, `T#0s`. The normal form lists the omitted input ([Normal
form](#normal-form)), and the analyzer gives it its type, then its value:

1. An input of a named type has that type: `SEL`'s `G` is a `BOOL`.
2. An input of a generic category has the type the inputs the call supplies
   with it have, the type every one of them widens to, as the call computes
   at. They are the inputs of a function of several inputs of one type, all
   the inputs of the function form of an operator, and otherwise the inputs
   of the same category: `LIMIT(IN := i, MX := 5)` on an `INT` gives `MN` the
   type `INT`, `ADD(IN1 := t)` on a `TIME` gives `IN2` the type `TIME`, and
   `FIND(IN1 := s)` gives `IN2` the type of `s`.
3. With no such input supplied, an input of a numeric category that the
   call's own type is not computed from is an untyped literal of its
   category, which takes the type its context gives a `0` written there:
   `MUX`'s selector `K`, `SHL`'s `N`, `LEFT`'s `L`, `TRUNC`'s `IN`.
4. Any other input has no type, and the call is P4018: no input it supplies
   says which type the default is of. `MAX()`, `LIMIT()`, `SEL(G := TRUE)`,
   `SHL(N := 2)` and `LEN()` are P4018.

An extensible function's declared inputs are inputs like any other, so
`ADD(IN1 := a)` is `a + 0`; a further input numbered past a gap still names
no parameter (REQ-CB-analyzer-033). The type resolver types each omitted
input before it types the call, from the inputs the call supplies, so the
call computes at the type it would with those inputs alone. The initial value
pass, run on lowering's copy of the library, replaces each omitted input with
its type's default, and lowering lowers it as the constant it is. An omitted
input of an array, a structure or a function block type, which only `SEL` and
`MUX` take, has no expression for its default, so the pass records it as a
declaration of the input whose initializer holds it, and the arm that selects
the input stores it ([Lowered Program](lowered-program.md),
REQ-LOW-lowering-211).

**REQ-CB-analyzer-050** An input a function block call omits is absent from
its normal form.

**REQ-CB-analyzer-051** An input or `VAR_IN_OUT` a method call omits is P4018,
one for each, and nothing is reported for a call whose arguments do not bind.

**REQ-CB-analyzer-057** A formal call of a user-defined function that omits a `VAR_INPUT` binds, with the input absent from its normal form, and is not P4018: with inputs `x`, `k` and `off`, `SCALE(off := 1, x := 4)` binds as `SCALE(x := 4, off := 1)`, and `SCALE()` binds with no inputs.

**REQ-CB-analyzer-058** A formal call of a user-defined function that omits a
`VAR_IN_OUT` is P4018, one for each.

**REQ-CB-analyzer-059** A positional call of a function that supplies fewer
inputs than the function declares is P4018.

**REQ-CB-analyzer-061** An input a formal call of a standard function omits has the type its parameter has in the call: `G` of `SEL(IN1 := i)` a `BOOL`; `MN` of `LIMIT(IN := i, MX := 5)` on an `INT` an `INT`, and the call an `INT`; `IN2` of `ADD(IN1 := t)` on a `TIME` a `TIME`; `IN2` of `FIND(IN1 := s)` a `STRING`; `K` of `MUX(IN0 := i, IN1 := j)` an untyped integer literal; `IN2` of `MAX()` none.

**REQ-CB-analyzer-062** A formal call of a standard function that omits an input is P4018, once for each, when the input has no type, and is not P4018 otherwise: `LIMIT(IN := b, MX := 5)`, `ADD(IN1 := a)` and `MUX(IN0 := i, IN1 := j)` are not P4018, `MAX()` and `SEL(G := TRUE)` are twice, and `LIMIT()` three times.

**REQ-CB-codegen-063** A call with positional inputs before named ones
computes what its normal form does, and an input it omits is omitted as from
a formal call: with `a : INT; b : INT := 1; c : INT := 2` and `F := a * 100 +
b * 10 + c`, `F(4, c := 7)` is 417 and `F(4, 5, c := 7)` 457; and the function block call
`fb(4, c := 7)` leaves `b` with the value the previous call gave it.

**REQ-CB-codegen-064** A call with named first inputs before positional ones
computes what its normal form does: with the `F` of REQ-CB-codegen-063,
`F(a := 4, 5)` is 452 and `F(a := 4, b := 5, 6)` 456; the function block call
`fb(a := 4, 5)` leaves `c` with the value the previous call gave it; and the
method call `inst.W(p := 3, 4)` passes 3 to `p` and 4 to `size`.

**REQ-CB-codegen-050** An input a function block call omits keeps the value
the previous call gave it.

**REQ-CB-codegen-051** An input a function call omits starts from its initial value: with `x : INT; k : INT := 3; off : INT := -1`, `SCALE := x * k + off` is 11 for `SCALE(x := 4)`, -1 for `SCALE(k := 5)`, whose `x` starts from `INT`'s 0, and -1 for `SCALE()`.

**REQ-CB-codegen-052** An input a call of a standard function omits takes the default of its type: with `b` 9 and `c` -3, `LIMIT(IN := b, MX := 5)` is 5 and `LIMIT(MX := 5, IN := c)` 0; `SEL(IN1 := 7)` is 0 and `SEL(G := TRUE, IN1 := 7)` 7; `MUX(IN0 := 4, IN1 := 6)` is 4; `ADD(IN1 := 3)` is 3, `MUL(IN1 := 3)` 0 and `MAX(IN1 := -2)` 0; `SHL(IN := w)` is `w`; and `LEN(CONCAT(IN1 := s))` is the length of `s` and `LEN(LEFT(IN := s))` 0.

**REQ-CB-codegen-053** An input of a structure or an array type that `SEL` or `MUX` omits is its type's default, which the call stores when it selects that input: `SEL(G := FALSE, IN1 := p)` and `MUX(K := 1, IN0 := p)` store `Point`'s field defaults, and `SEL(G := FALSE, IN1 := a)` an array of zeros.

### Outputs

A call stores each output it assigns in its target after the callee
returns, in the order of its normal form, as the assignment of the value the
analyzer recorded for it (see [Normal form](#normal-form)). A function block
leaves its outputs in its instance's fields, which keep their values between
calls. A function or a method leaves them in its own output variables, in
its region of the variable table, and the caller reads them from there. Like
a local, an output of a function or method starts again from its initial
value on every call (REQ-IV-analyzer-050), so a call that does not assign it
leaves its initial value.

**REQ-CB-codegen-060** A function call stores each output in its target after
the call, converted to the target's type: `r := F(x := 3, q => lr, u => lu)`
with a `REAL` output of 1.5 and a `UDINT` output of 4000000000 stores 1.5 in
an `LREAL` and 4000000000 in an `LINT`, `NOT done => nd` stores the inverse
of a `BOOL` output, and the return value is the function's.

**REQ-CB-codegen-061** A method call stores each output in its target after
the call, in a statement and in an expression: `mr := k.M(x := 5, mq => mlr)`
with a `REAL` output of 2.5 stores 2.5 in an `LREAL`, and `k.M(x := 6, mn =>
a[2])` stores the output in an element of an array.

**REQ-CB-codegen-062** An output of a function or method starts again from its
initial value on every call: two calls of a function that adds its input to
its output store each input alone.
