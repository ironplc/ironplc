# Design: Implicit Conversions

status: implemented
date: 2026-10-01

## Overview

IEC 61131-3 converts a value without the program spelling it: an operand of
one type compared with an operand of another, or an untyped literal used where
a type is expected (ADR-0028). The analyzer records each such conversion in the
AST (ADR-0056), so that the language server can show how an expression will be
interpreted, and every backend compiles the same conversions rather than
deciding them.

## The node

```rust
// compiler/dsl/src/textual.rs
pub enum ExprKind {
    // ...
    ImplicitConversion(Box<ImplicitConversion>),
}

pub struct ImplicitConversion {
    pub value: Expr,
}
```

The converted expression, `value`, keeps its own type. The type of the
enclosing `Expr` (`expr_type`) is the type the value is converted to. The parser never produces
the node; it is written (`Display`, plc2plc) as the expression it converts.

## The pass

`xform_insert_implicit_conversions` runs in `stages::analyze` after the
semantic rules, so a rule checks the operands the program wrote.
`rule_constant_range` runs after the pass instead, on the library it returns:
it checks each literal against the type the pass records for it, and reads an
operand's type through the conversion that wraps it, so it checks the operands
as written too. A backend compiles the library `analyze` returns;
the library `resolve_types` returns has no conversions yet.

The pass covers the comparisons `=`, `<>`, `<`, `<=`, `>` and `>=`, and their
function forms `EQ` to `GE`. A comparison compares at the type one operand
widens to, whichever side it is on (see
[Comparison Operand Type](comparison-operand-type.md)); a pair neither of
which widens to the other, which the analyzer reports (REQ-CMP-analyzer-007),
compares at the type of its concrete left operand, else of its concrete right
one. Every scalar operand
of another type is converted to the operand type, so a narrower operand is
widened by its own signedness rather than the wider one truncated.

**REQ-IC-analyzer-001** A variable of a numeric or bit-string type other than the operand type is wrapped in an `ImplicitConversion` to the operand type, and an operand of the operand type is left as it is: in `l > d` on an `LINT` and a `DINT` the `DINT` is converted to `LINT`.

**REQ-IC-analyzer-010** The operand type of a comparison is the type one operand widens to, whichever side it is on: in `d < l` on a `DINT` and an `LINT` the `DINT` is converted to `LINT`.

**REQ-IC-analyzer-011** A comparison of two types neither of which widens to the other, which the analyzer reports (REQ-CMP-analyzer-007), converts the right operand to the type of the concrete left operand: in `d < u` on a `DINT` and a `UDINT` the `UDINT` is converted to `DINT`.

**REQ-IC-analyzer-012** Any scalar operand of another type is converted, not only a variable: the `ABS(d)` of `ABS(d) < l` and the `TIME` variable of `t < lt` are converted to `LINT` and `LTIME`.

**REQ-IC-analyzer-013** The inputs of a call to `EQ`, `NE`, `LT`, `LE`, `GT` or `GE` are converted as the operands of the operator expression are.

**REQ-IC-analyzer-003** An untyped literal operand is given the operand type: the `1` of `l > 1` and of `1 < l` is an `LINT`.

**REQ-IC-analyzer-004** An operand whose type is the operand type under another name, such as an alias of it, is not converted.

**REQ-IC-analyzer-007** A comparison of strings is left as it is.

**REQ-IC-analyzer-008** An implicit conversion is written where its operand was written: it has the operand's span, and it renders as the operand.

**REQ-IC-analyzer-009** A rule checks the operands as written, reading an operand through the conversion that wraps it: `DINT#300 < s` on a `SINT` reports P2026 although `s` is converted to `DINT`.

### Arithmetic

An arithmetic operation computes at the type of its result (ADR-0001): `INT + REAL` converts the `INT` to `REAL` and adds as `REAL`. The pass covers the operator expression (`+`, `-`, `*`, `/`, `MOD`, `**`) and the function forms `ADD`, `SUB`, `MUL`, `DIV` and `MOD`. A pair with a typed overload on the time and date types (`t1 + t2`, `dt + t`) computes through its routine, whose operands are converted as Time and date operations below says, and an operation whose result is not an elementary numeric type is left as it is.

An operand is converted where its operation type differs from the result's: its operation width, or the signedness of an integer (see Assignments). The bytecode VM holds a `USINT` and a `DINT` in the same 32-bit word, but the lowered program types every operand of an operation (REQ-LOW-lowering-094). The pass used to convert only an operand of another width, so lowering reported P9998 on `us + d`.

**REQ-IC-analyzer-020** An operand whose operation type differs from the result's is wrapped in an `ImplicitConversion` to the result type: in `i + r` on an `INT` and a `REAL` the `INT` is converted to `REAL`, in `us + d` and `d - us` on a `USINT` and a `DINT` the `USINT` is converted to `DINT`, and so is the `UINT` of `MUL(ui, d)`.

**REQ-IC-analyzer-021** An untyped literal operand is given the result type: the `1` of `l + 1` is an `LINT`.

**REQ-IC-analyzer-022** An operand of the result's operation type is not converted: in `i + s` on an `INT` and a `SINT` neither is wrapped, and neither are the `USINT` and the `UINT` of `us + ui`.

**REQ-IC-analyzer-023** A pair with a typed overload whose operands have the width its routine computes at is left as it is: the two `TIME` operands of `t1 + t2` are not converted.

**REQ-IC-analyzer-024** The inputs of a call to the function form of an operator are converted as the operands of the operator expression are.

**REQ-IC-analyzer-025** A function form of three or more inputs whose every step is the numeric overload is written as the calls it folds to, each step computing at its own result type: `ADD(d, e, l)` on two `DINT`s and an `LINT` is `ADD(ADD(d, e), l)`, with the `DINT` result of the inner call converted to `LINT`.

**REQ-IC-analyzer-026** An operand that is itself arithmetic is converted by its result type: in `(i + j) * r` the `INT` result of `i + j` is converted to `REAL`.

The conversion of an arithmetic result to the type of its context is recorded where the context is: see Assignments and Arguments below.

### Time and date operations

A typed time or date function (IEC 61131-3 Table 30: `ADD_TIME`, `SUB_DT_DT`, `MUL_TIME`, ...), and an operator expression or function form that resolves to one, computes at the width of its form: 32 bits for a short form and 64 for a long one (`ADD_LTIME`, `SUB_LDATE_LDATE`). The pass converts each operand to that width, in a call to the typed function itself as in the operator and the function form. An operand of a temporal parameter is converted to the parameter's type. The number `MUL` and `DIV` scale a duration by is converted to the type the routine scales at: a 64-bit integer for a long form, and `LREAL` for a real of a long form or a 64-bit integer of a short one, which cannot be narrowed to the duration's 32 bits. The code generator used to widen these operands itself.

**REQ-IC-analyzer-096** A temporal operand of a long form whose width differs from its parameter's is converted to the parameter's type, in the operator expression, the function form and a call to the typed function: the `TIME` of `lt + t`, `t + lt`, `ADD(t, lt)`, `ADD_LTIME(lt, t)` and `ldt + t` is converted to `LTIME`, and the `DATE` of `lda - da` and `SUB_LDATE_LDATE(lda, da)` to `LDATE`.

**REQ-IC-analyzer-097** The number a duration is scaled by is converted to the type its routine scales at: the `DINT` of `lt * d` and the `UDINT` of `MUL_LTIME(lt, ud)` to `LINT`, the `REAL` of `lt * r` to `LREAL`, the literal of `lt / 2` is an `LINT`, and the `LINT` of `t * l` and of `MUL_TIME(t, l)` is converted to `LREAL`. A `SINT` or `REAL` a `TIME` is scaled by is not converted.

**REQ-IC-analyzer-098** A function form of three or more inputs whose every step is a typed overload is written as the calls it folds to, each step's operands converted to its routine's width: `ADD(t, t, lt)` is `ADD(ADD(t, t), lt)`, with the `TIME` result of the inner call converted to `LTIME`.

### Standard functions

A function of several inputs of one type -- `MIN`, `MAX`, `LIMIT`, `SEL`, `MUX`, `EXPT` and `ATAN2` -- computes at the type of its result, as an arithmetic operation does. The result is the type every input of the function's type widens to, by the relation a comparison chooses its operand type by (see [Comparison Operand Type](comparison-operand-type.md)), so it is never narrower than an input: `MAX(i, l)` on an `INT` and an `LINT` is an `LINT`, and assigning it to an `INT` is a type mismatch. `EXPT` is typed by its base: its result has the type of `IN1`, and the exponent is converted to it. `SEL`'s selector `G` is a `BOOL` and `MUX`'s `K` an integer, whatever the type of the inputs they select between.

A set of inputs none of whose types every other one widens to, such as a `DINT` and a `UDINT`, has no type to compute at. The resolver gives such a call the type of its first concrete input, as a comparison of such a pair compares at its concrete left operand's, so the later passes see a type; `rule_function_inputs_common_type` reports the call as P4049, the code the comparison (REQ-CMP-analyzer-007) and an arithmetic operator (see [Arithmetic Operator Overloads](arithmetic-operator-overloads.md)) report for the pair.

The pass records, for each call, the conversion of every input of the function's type to the result type, and the conversion of the result to the type of its context where that context is recorded (Assignments and Arguments below, and a comparison or arithmetic operand above).

**REQ-IC-analyzer-070** The result of `MIN`, `MAX`, `LIMIT`, `SEL`, `MUX` and `ATAN2` has the type every input of the function's type widens to, whichever input that is, or the `REAL` an untyped real literal among them defaults to when every input widens to it: `MAX(i, l)` and `MAX(l, i)` on an `INT` and an `LINT` are `LINT`s, `MIN(i, 1.5)` on an `INT` is a `REAL`, and the `G` of `SEL` and the `K` of `MUX` do not take part.

**REQ-IC-analyzer-071** A set of inputs none of whose types every other one widens to has the type of its first concrete input: `MAX(d, u)` on a `DINT` and a `UDINT` is a `DINT`, and `MAX(5, d)` on a `DINT` is a `DINT`.

**REQ-IC-analyzer-072** The result of `EXPT` has the type of its first input: `EXPT(r, l)` on a `REAL` and an `LINT` is a `REAL`.

**REQ-IC-analyzer-073** An input of the function's type whose operation type differs from the result's is wrapped in an `ImplicitConversion` to the result type: the `INT` of `MAX(i, l)` is converted to `LINT`, the `USINT` of `MAX(us, d)` on a `DINT` to `DINT`, and the `LINT` exponent of `EXPT(r, l)` to `REAL`.

**REQ-IC-analyzer-074** An input of the result's operation type is not converted: in `MAX(s, i)` on a `SINT` and an `INT` neither is wrapped, and neither are the `USINT` and the `UINT` of `MAX(us, ui)`.

**REQ-IC-analyzer-075** The `K` of `MUX` is converted to `DINT` when its operation type differs: the `LINT` `K` of `MUX(k, d, e)` and the `USINT` `K` of `MUX(us, d, e)` are converted to `DINT`. The `G` of `SEL` is left the `BOOL` it is.

**REQ-IC-analyzer-076** A call whose result is an untyped literal's category takes the type of its context, as an untyped literal does (ADR-0028), and its inputs are converted to that type: `l := MAX(1, 2)` on an `LINT` is an `LINT`, and in `lr := EXPT(2, r)` on an `LREAL` and a `REAL` the `REAL` is converted to `LREAL`.

**REQ-IC-analyzer-077** The result is converted to the type of a context of another operation width: in `l := MAX(d, e)` on an `LINT` and two `DINT`s the `DINT` result is converted to `LINT`.

**REQ-IC-analyzer-078** A result assigned to a narrower target is a type mismatch: `i := MAX(i, l)` on an `INT` and an `LINT` reports P4027.

**REQ-IC-analyzer-125** A call to `MIN`, `MAX`, `LIMIT`, `SEL`, `MUX` or `ATAN2` whose inputs of the function's type have no type every one of them widens to reports P4049, once, naming the function as the operator and the type of each of those inputs by its parameter: `MAX(d, u)` on a `DINT` and a `UDINT`, `SEL(g, d, u)`, `MUX(k, d, u, r)` with a `REAL`, `MAX(m, u)` on a subrange of `DINT` and `MAX(d, 1.5)` on a `DINT` are reported, and `LIMIT(d, u, l)` with an `LINT` and `MAX(d, 1)` are not, as every input widens to the `LINT` and the literal takes the `DINT`. `MIN(i, 1.5)` on an `INT` is not reported either: the literal is a `REAL`, the type it defaults to (ADR-0028), the `INT` widens to it, and the call computes at `REAL`, as `i + 1.5` does (REQ-AO-analyzer-016).

`MOVE`, `SEL` and `MUX` take an input of any type (`ANY`), as IEC 61131-3 declares them and CODESYS and TwinCAT accept them. `MIN`, `MAX` and `LIMIT` take an input of any elementary type (`ANY_ELEMENTARY`), as IEC 61131-3 declares them: a time or date, a bit string, a `BOOL` and a string are ordered as a number is, so the least, the greatest and the limited of them is one of the inputs. The inputs these functions select between widen to one type by the same relation whatever their type, so a short time, date or bit string beside the long one is converted to it, and a `TIME` beside a `DINT` has no type to compute at. The declarations used to take `ANY_NUM`, which rejected a `BOOL`, a bit string, a time or date, an enumeration, a string, a structure and an array with P4026, so `MAX(elapsed, T#0s)` was reported although `elapsed > T#0s` was not.

**REQ-IC-analyzer-129** `MOVE`, `SEL` and `MUX` accept an input of every type a parameter of `ANY` accepts, every type but a reference: `MOVE(x)`, `SEL(g, x, y)` and `MUX(k, x, y)` of a `BOOL`, a bit string, a time or date, an enumeration, a string, a structure or an array report nothing. The inputs `SEL` and `MUX` select between are converted to the type every one of them widens to, as a number's are: the `DATE` of `SEL(g, da, lda)` on an `LDATE` is converted to `LDATE`, the `TIME` of `MUX(n, lt, t)` to `LTIME` and the `WORD` of `SEL(g, w, lw)` to `LWORD`; and `SEL(g, t, d)` on a `TIME` and a `DINT` and `MUX(k, d, d, d, s)` with a `STRING` report P4049.

**REQ-IC-analyzer-137** `MIN`, `MAX` and `LIMIT` accept an input of every elementary type and of no derived type: `MIN(b, b)`, `MAX(w, w)`, `LIMIT(t, t, t)`, `MIN(d, d)`, `MAX(tod1, tod1, tod1)`, `LIMIT(dt1, dt1, dt1)`, `MIN(s, s)` and `MAX(ws, ws)` of a `BOOL`, a `WORD`, a `TIME`, a `DATE`, a `TOD`, a `DT`, a `STRING` and a `WSTRING` report nothing, and `MIN(c, c)`, `MAX(p, p)` and `LIMIT(a, a, a)` of an enumeration, a structure and an array report P4026 for each input. Inputs of two kinds have no type to compute at, which REQ-IC-analyzer-125 reports: `MAX(d, s)` on a `DINT` and a `STRING`, `MIN(t, d)` on a `TIME` and a `DINT`, and `LIMIT(g, w, w)` on a `BOOL` and two `WORD`s report P4049.

**REQ-IC-codegen-024** `MOVE`, `SEL` and `MUX` give the value of the input they copy or select, of every type they compile at: a `BOOL`, a bit string, a time or date, an enumeration and a subrange, with a selector of `MUX` out of range clamped as it is for a number, and a short input selected beside a long one widened by its signedness, so that `SEL(g, ld, d)` with `d = D#2100-01-01` gives `LDATE#2100-01-01` and `SEL(g, lt, t)` with `t = T#-5s` gives `LTIME#-5s`. `MOVE` of a string, a structure or an array copies it where it is assigned and passed to a string function.

**REQ-IC-codegen-025** `SEL` and `MUX` of strings, structures and arrays whose inputs are literals or variables reached through fields and constant subscripts store the input they select, with a selector of `MUX` out of range clamped and a string truncated to its target's capacity. One whose inputs need temporaries (REQ-LOW-lowering-204), an input with a call, a computed subscript or another selection, stores the input it selects as well, the temporaries `VAR_TEMP`s of the body (REQ-LOW-lowering-219): with `g` `FALSE`, `i` 1, `s` `'a'`, `t` `'b'` and `names` `['n1', 'n2']`, `SEL(g, CONCAT(s, t), t)` gives `'ab'`, `SEL(TRUE, t, names[i + 1])` gives `'n2'` and `SEL(TRUE, s, MUX(i, s, t))` gives `'b'`, in a program, a function, a function block and a method. Such a selection evaluates its selector and then every input, in order, whether it selects that input or not, so a call in an input it does not select runs and a subscript out of range in one traps.

**REQ-IC-codegen-026** `MIN`, `MAX` and `LIMIT` of a time or date, a bit string, a `BOOL` and a string give the input that is least, greatest or within the limits, as they do of a number: with `a = T#2s` and `b = T#500ms`, `MIN(a, b)` gives `T#500ms` and `LIMIT(T#100ms, a, T#5s)` gives `T#2s`; `MAX(FALSE, TRUE)` gives `TRUE`; and `MIN('b', 'ab', 'c')` gives `'ab'`. `LIMIT(mn, in, mx)` with `mn` above `mx` gives `mx`, of every type, as `MIN(MAX(in, mn), mx)` does. Of strings, the function is lowered where it is stored, as a selection is (REQ-LOW-lowering-208), and one whose inputs need temporaries gives the same, as REQ-IC-codegen-025 says of a selection: with `s` `'a'` and `t` `'b'`, `MIN(CONCAT(s, t), t)` gives `'ab'`.

**REQ-IC-analyzer-130** The inputs `SEL` and `MUX` select between that are of an array, structure or function block type have one type to select at when every one has the shape of the first, as an assignment of one to another requires (P2037): `SEL(g, p, o)` on two structures of the same fields reports nothing, and `SEL(g, p, w)` on structures of other fields, `SEL(g, a, b)` on arrays of other bounds and `SEL(g, p, d)` on a structure and a `DINT` report P4049. `MAX` and the other functions of several inputs of one type accept no aggregate (P4026) and are not judged so.

**REQ-IC-analyzer-126** An input that is not of the function's type, or whose type is not known or not one its parameter accepts, takes no part in that check: the `LINT` `K` of `MUX(l, d, d)` and the `BOOL` `G` of `SEL(g, d, d)` are not judged, `MAX(d, c)` on an enumeration and `ATAN2(d, r)` on a `DINT` are left to the argument type check (P4026), `EXPT(d, u)` is typed by its base, and `AND(g, w)` on a `BOOL` and a `WORD` is the operator rule's.

`TRUNC`, `BCD_TO_INT` and `SIZEOF` return an integer, and nothing about their inputs says which. Such a call is an integer of whichever type its context stores it at, as an untyped integer literal is (ADR-0028), and the pass records that type on it. Unlike a literal it stays an integer: in a context that is not an integer type it takes `DINT`, the type an untyped integer literal defaults to, and is converted to the context's type. The code generator used to compile `TRUNC` at its context's type, so `r := TRUNC(x)` with a `REAL` target did not truncate. `INT_TO_BCD` encodes its input digit by digit in the bit string as wide as it, and computes at that type as an operation on one value does.

**REQ-IC-analyzer-088** A call to `TRUNC`, `BCD_TO_INT` or `SIZEOF` in an integer context takes the context's type: the `TRUNC(lr)` of `l := TRUNC(lr)` on an `LINT` is an `LINT`, and of `i := TRUNC(r)` on an `INT` an `INT`.

**REQ-IC-analyzer-089** A call to `TRUNC`, `BCD_TO_INT` or `SIZEOF` in a context that is not an integer type takes `DINT` and is converted to the context's type, wherever the context is: in `x := TRUNC(r)` on a `REAL`, in `TRUNC(r) < r`, in `TRUNC(r) * r` and as an argument to a `REAL` parameter, the `DINT` is converted to `REAL`.

`BCD_TO_INT` decodes the bit string it is given, at that bit string's width. An untyped integer literal stands for a bit string (ADR-0067), and is then the bit string as wide as `DINT`, the type it defaults to (ADR-0028). That is the width the code generator decoded such a literal at before the pass recorded it.

**REQ-IC-analyzer-118** An untyped integer literal given to `BCD_TO_INT` takes `DWORD`: `BCD_TO_INT(16#12)` and `BCD_TO_INT(18)` decode the `DWORD` 16#12.

**REQ-IC-analyzer-090** `INT_TO_BCD` has the type of the bit string as wide as its input, and its result is converted to a wider target: `INT_TO_BCD(i)` on an `INT` is a `WORD`, `INT_TO_BCD(l)` on an `LINT` an `LWORD`, `INT_TO_BCD(42)` a `DWORD`, and `lw := INT_TO_BCD(i)` converts the `WORD` to `LWORD`.

**REQ-IC-analyzer-091** `TRUNC` assigned to a bit string, and `INT_TO_BCD` assigned to an integer or to a narrower bit string, report P4027: `w := TRUNC(r)`, `j := INT_TO_BCD(i)` and `w := INT_TO_BCD(l)` on a `WORD`, an `INT` and an `LINT`.

### Bitwise operators

`AND`, `OR` and `XOR` are boolean on `BOOL`s and bitwise on bit strings. Each computes at the type every operand widens to, by the relation a comparison chooses its operand type by, as a function of several inputs of one type does: `w OR lw` on a `WORD` and an `LWORD` is an `LWORD`. Their function forms are functions of several inputs of one type (see Standard functions). The pass converts an operand of another operation type to the operation's type, as it converts an input of a function of several inputs of one type; an operand is a bit string or a `BOOL`, so only its width can differ. It records the conversion of the result to the type of its context, as it does an arithmetic result's. The analyzer used to type the operator by its left operand, so `w OR lw` truncated the `LWORD` to 32 bits, and a `DWORD` result stored in an `LWORD` was sign-extended.

**REQ-IC-analyzer-081** `AND`, `OR` and `XOR`, in the operator and the function form, have the type every operand widens to, whichever side it is on: `w OR lw` and `lw OR w` on a `WORD` and an `LWORD` are `LWORD`s, `OR(b, lw, w)` is an `LWORD`, and `g AND h` on `BOOL`s is a `BOOL`.

**REQ-IC-analyzer-082** An operand of `AND`, `OR` or `XOR` whose operation type differs from the operation's is wrapped in an `ImplicitConversion` to the operation's type, in the operator and the function form: the `WORD` of `w OR lw` is converted to `LWORD`, and in `w AND d` on a `WORD` and a `DWORD` neither is wrapped.

**REQ-IC-analyzer-083** The result of `AND`, `OR` or `XOR` is converted to the type of a target of another operation width: in `lw := d OR e` on an `LWORD` and two `DWORD`s the `DWORD` result is converted to `LWORD`.

**REQ-IC-analyzer-084** `AND`, `OR` or `XOR` assigned to a target narrower than its widest operand is a type mismatch: `w := w OR lw` on a `WORD` and an `LWORD` reports P4035, and `w := AND(w, lw)` reports P4027.

**REQ-IC-analyzer-119** `AND_THEN` and `OR_ELSE`, the short-circuit forms of `AND` and `OR` that some dialects enable, are typed and converted as `AND` and `OR` are (REQ-IC-analyzer-081 to REQ-IC-analyzer-084), and their operands are held to the same `ANY_BIT` row: `w AND_THEN lw` on a `WORD` and an `LWORD` is an `LWORD` with the `WORD` converted, and `d AND_THEN e` on two `DINT`s reports P4049 for each operand. They short-circuit on `BOOL`s only (see [the TwinCAT dialect design](beckhoff-twincat-dialect.md)).

**REQ-IC-analyzer-122** `AND`, `OR` and `XOR`, in the operator and the function form, and `AND_THEN` and `OR_ELSE`, whose operands have no type every operand widens to report P4049, in every dialect. A `BOOL` widens to no bit string, so `b AND w`, `w OR b`, `XOR(w, b)`, `OR(y, lw, b)` and `b AND_THEN w` on a `BOOL`, a `BYTE`, a `WORD` and an `LWORD` report P4049, and `b AND c` on two `BOOL`s and `AND(y, w, lw)` do not.

### Assignments

An assignment stores its value at the type of its target. The pass records the conversion of the value to the type the target is stored as: its own elementary type, or its base type for a subrange. A value converts to its context when it has a type of its own -- a variable, an operation that computes at its own result type, a call to a user-defined function or a method, a dereference, or a parenthesized one of those -- and its operation type differs from the target's: its operation width, or the signedness of an integer. A signed integer and a duration are operated on as signed, and an unsigned integer, a bit string, a date, a time of day and a date and time as unsigned. An operation computes at its own type when it is arithmetic (operator or function form), an operation on one value (see Codegen), or a function of several inputs of one type (see Standard functions). A call returns the type its function or method declares, and a dereference reads the referenced variable at its own type. Any other value is compiled at the target's width rather than converted to it, so there is nothing to record: a literal takes the target's type (ADR-0028), and `TRUNC` of a `REAL` assigned to an `LINT` truncates to the target's width.

**REQ-IC-analyzer-030** A variable assigned to a target of another operation width is wrapped in an `ImplicitConversion` to the target's type: in `l := d` on an `LINT` and a `DINT` the `DINT` is converted to `LINT`.

**REQ-IC-analyzer-031** An arithmetic value is converted from its result type: in `l := d + e` on an `LINT` and two `DINT`s the `DINT` sum is converted to `LINT`.

**REQ-IC-analyzer-032** A value of the target's operation type is not converted: in `i := s` on an `INT` and a `SINT` the `SINT` is not wrapped, and neither are the `UINT` of `ud := u` on a `UDINT` and the `BYTE` of `dw := b` on a `DWORD`.

An unsigned value stored at a signed type of its width is converted although the bits do not change: the bytecode VM holds a `USINT` and a `DINT` in the same 32-bit word, but the lowered program types every value it stores (REQ-LOW-lowering-094). The pass used to record a conversion only where the width differed, so lowering reported P9998 on `d := u`.

**REQ-IC-analyzer-105** A value of the target's operation width and another signedness is converted to the target's type: in `d := u` on a `DINT` and a `USINT` the `USINT` is converted to `DINT`, and so are a `UINT` and the `UINT` sum of `u + v` assigned to a `DINT`, a `USINT` assigned to an `INT`, and a `BYTE` assigned to a `DINT` under `--allow-cross-family-widening`.

**REQ-IC-analyzer-037** An operation on one value is converted from its own type: in `l := -d` on an `LINT` and a `DINT` the negation is converted to `LINT`, and so are `NOT`, `ABS` and the other numeric functions of one input, `MOVE`, and a shift or rotate.

**REQ-IC-analyzer-085** The result of a call to a user-defined function or a method, and a dereference, are converted to the type of a target of another operation width: in `l := big(u)` with `big` returning a `UDINT` the result is converted to `LINT`, in `lr := half(r)` with `half` returning a `REAL` to `LREAL`, and so are `l := k.Big()` and `l := p^` on a `REF_TO UDINT`. The code generator used to store the result unconverted, which sign-extended an unsigned result and read a `REAL`'s bits as an `LREAL` ([#2126](https://github.com/ironplc/ironplc/issues/2126)).

A standard function whose signature fixes its result type -- a type conversion (`INT_TO_REAL` is a `REAL`), a typed time or date function, `DT_TO_DATE` and `DT_TO_TOD`, and a string function (`LEN` is an `INT`) -- converts to its context as a user-defined function does. The pass used to treat it as computing at its context's type, so nothing converted its result: `lr := INT_TO_REAL(i)` on an `LREAL` stored the `REAL`'s bits as an `LREAL`, and `l := DINT_TO_UDINT(d)` on an `LINT` sign-extended the `UDINT`.

**REQ-IC-analyzer-102** The result of a standard function whose signature fixes its type is converted to the type of a target of another width: in `lr := INT_TO_REAL(i)` the `REAL` is converted to `LREAL`, in `l := DINT_TO_UDINT(d)` and `l := LEN(s)` the `UDINT` and the `INT` to `LINT`, and in `ldt := SUB_DT_TIME(dt, t)` and `ld := DT_TO_DATE(dt)` the short date types to their long ones.

**REQ-IC-analyzer-034** An array element or structure field target converts the value to the element's or field's type.

**REQ-IC-analyzer-035** A function's result assignment converts the value to the function's return type, looking the result variable up in the function's scope.

**REQ-IC-analyzer-036** A subrange target converts the value to the subrange's base type.

A value assigned to a function block field is converted to the field's declared type, and one assigned through a dereference to the type the reference refers to. The pass reads a field's declared type from the type environment (`TypeEnvironment::field_type`), which records it for every field a block declares or inherits: a subrange field is operated at its base type, like a subrange variable.

**REQ-IC-analyzer-038** A value assigned to a function block field is converted to the field's declared type: in `b.x := d` on an `LINT` field and a `DINT` the `DINT` is converted to `LINT`, and so is a `DINT` assigned to a field of a subrange of `LINT`.

**REQ-IC-analyzer-039** A value assigned through a dereference is converted to the type the reference refers to: in `r^ := d` on a `REF_TO LINT` and a `DINT` the `DINT` is converted to `LINT`.

A time or date is converted as a number is, between the short and the long type of its family. The pass used to record only the conversions of numbers and bit strings, so the code generator read a short time or date at its long target's 64 bits, which sign-extended the unsigned seconds of a date after 2038.

**REQ-IC-analyzer-099** A time or date stored in a target of the other width of its family is converted to the target's type, as an assigned value, a function block input, a method argument and a `FOR` bound are: in `ld := d`, `lt := t`, `ltod := tod` and `ldt := dt` the short value is converted to the long type, and `b(x := d)` on an `LDATE` input converts the `DATE`.

A time or date literal and a bit string literal have the type their prefix names (`DT#2020-01-01-00:00:00` is a `DATE_AND_TIME`, `T#5s` a `TIME`, `DWORD#16#FF` a `DWORD`), unlike a number literal, which takes the type of its context (see Literals below), so they are converted as a variable of their type is. The function form of an arithmetic operator on a pair with a typed overload computes as the typed function the pair resolves to (`ADD(dt, t)` is `ADD_DT_TIME`), at that routine's result type, so its result is converted as the operator's and the typed call's are. The pass used to treat such a literal as one it had typed and the function form as computing at its context's type, so neither was converted, and lowering reported P9998 on `ldt := DT#2020-01-01-00:00:00`, `lw := DWORD#16#FF` and `ldt := ADD(dt, t)` ([#1877](https://github.com/ironplc/ironplc/issues/1877)).

**REQ-IC-analyzer-127** A time or date literal stored in a target of the other width of its family, and a bit string literal stored in a target of another operation width, are converted to the target's type: in `ldt := DT#2020-01-01-00:00:00`, `ld := D#2020-01-01`, `lt := T#-5s` and `ltod := TOD#12:00:00` the short literal is converted to the long type, and in `lw := DWORD#16#FF` the `DWORD` to `LWORD`; `t := T#5s`, `ldt := LDT#2020-01-01-00:00:00` and `dw := WORD#16#FF` are not converted.

**REQ-IC-analyzer-128** The function form of an arithmetic operator on a pair with a typed overload is converted from the result type of the typed function it computes as, as the operator expression and a call to the typed function are: in `ldt := ADD(dt, t)` and `ldt := SUB(dt, t)` the `DATE_AND_TIME` is converted to `LDATE_AND_TIME`, and in `lt := ADD(t, t)`, `lt := SUB(d, d)` on two `DATE`s, `lt := MUL(t, 2)` and `lt := ADD(t, t, t)` the `TIME` to `LTIME`; `t := ADD(t, t)` is not converted.

A reference refers only to a variable of the type it names (P2032), so the conversion stores a value of that variable's own type. A value the referenced type cannot hold without narrowing is rejected, as it is when assigned to the variable itself.

**REQ-IC-analyzer-080** An assignment through a dereference is checked as an assignment to the variable the reference refers to: `p^ := d` on a `REF_TO SINT` and a `DINT` reports P4035, and `p^ := f(d)` with `f` returning a `DINT` reports P4027, as `s := d` and `s := f(d)` on a `SINT` do.

A target the program names by a field or a subscript has the type the variable walk gives it (`variable_type::type_id`), the type its declaration records, so a value stored in it is checked as a value stored in a variable of that type is. The checks used to judge only a target that was a variable's name, so a `STRING` stored in an `INT` field, or a `REAL` in an `INT` element, was accepted: the program stored a wrong value without a diagnostic, or stopped in lowering or at run time ([#2284](https://github.com/ironplc/ironplc/issues/2284)).

**REQ-IC-analyzer-135** A value stored in a field, an array element, a field of an element or a member of `THIS^` is checked as a value stored in a variable of its type is: on an `INT` field or element and a `STRING`, `t.f := s`, `t.inner.f := s`, `a[1] := s`, `items[1].f := s` and `THIS^.n := s` report P4035 as `n := s` does, and so does the output assignment `fb(q => t.f)` of a `REAL` output; `t.f := INT_TO_REAL(i)` reports P4027; and `t.r := i` on a `REAL` field and an `INT` reports nothing.

A call stores each output it assigns (`fb(q => x)`, `f(q => x)`, `k.M(q => x)`) in its target after the call. The binding pass records the value it stores on the output assignment: the output the call leaves (`ExprKind::CallOutput`), of the type the output is declared with (for a function block, the type `fb.q` has), and `NOT` of it for a negated output (see [Call Binding](call-binding.md)). The rules check that value against the target, and the pass converts it to the target's type, as they check and convert the value of `x := fb.q`. Codegen used to store the output at the field's operation type without a conversion, which read a `REAL` output's bits as an `LREAL` and sign-extended an unsigned one, and an output that does not fit its target was stored without a diagnostic ([#2125](https://github.com/ironplc/ironplc/issues/2125)).

**REQ-IC-analyzer-106** An output assignment is checked as the assignment of the output to its target is: `f(ql => i)` on an `LINT` output and an `INT` reports P4035 as `i := f.ql` does, and so do a `BOOL` and a `REAL` output stored in a `DINT`, the `TIME` output `ET` of a `TON` stored in a `DINT`, and an `LINT` output of a function or a method stored in an `INT`; `f(qs => i)` on a `SINT` output and `t(ET => lt)` on an `LTIME` report nothing.

**REQ-IC-analyzer-108** A `STRING` stored in a `WSTRING`, or a `WSTRING` in a `STRING`, is P4034 and nothing else whatever names the value: `w := s` on a `STRING` variable, `w := f.s` on a `STRING` output of a function block instance, and the output assignments `f(s => w)` and `r := F(s => w)` that store a block's and a function's `STRING` output.

**REQ-IC-analyzer-107** The value an output assignment stores is converted to the type of its target as an assigned value is, for a function block, a function and a method call alike: the `REAL` of `f(q => lr)` on an `LREAL` is converted to `LREAL`, the `UDINT` of `f(qu => lu)` on an `LINT` to `LINT`, the `TIME` of `t(ET => lt)` on a `TON` to `LTIME`, a `DINT` stored in a subrange of `LINT` to `LINT`, and a function's `REAL` output and a method's `UDINT` output stored in an `LREAL` and an `LINT` to their types; the `SINT` of `f(qs => i)` on an `INT` is not converted.

A directly represented variable (`%QW0 := w`) is not recorded yet.

### References

A reference holds the index of the variable it refers to. The analyzer knows its value by `REF_TO` and the name of the type it references (`REF_TO INT`), never as a value of that type: the name the type relations, the conversion pass and the code generator read for it. It used to be known by the referenced type's own name, so a `REF_TO REAL` passed for a `REAL` everywhere an operand's name was asked for: the code generator read the index it holds as float bits, and a `REF_TO INT` assigned to an `INT` was accepted and stored the index. A `REF_TO` parameter records the type it references, and its argument is checked as a reference to that type.

**REQ-IC-analyzer-086** A reference is known by `REF_TO` and the type it references: a `REF_TO DINT` passed to a `REF_TO INT` parameter reports P4026, and a `REF_TO INT` passed to a parameter referencing an alias of `INT` does not.

A reference given to an input of a function block call or a method call whose variable is a reference is checked as a function's reference parameter is. Such an input's type, an inline `REF_TO INT`, has no name, and the input check looked the name up before anything else, so every reference input used to be left unchecked: `h(r := REF(d))` and `h(r := rd)` compiled and the block followed a `DINT` as an `INT`, and `h(r := REF(ri))` stored a reference to a reference where a reference to an `INT` was expected, which a store through it then followed as a variable index ([#2285](https://github.com/ironplc/ironplc/issues/2285)). Type punning (`--allow-ref-type-punning`) lets an assignment store a reference to another type that is held the same way (P2032, REQ-IC-analyzer-153), not an argument, for a function and a function block alike. A value that is not a reference, given to a reference input, is left alone: on a TwinCAT `REFERENCE TO` input, `b(r := x)` may bind the reference to `x`, which IronPLC does not implement (lowering reports P9999), and the input's type does not say whether `REFERENCE TO` or `REF_TO` declared it.

**REQ-IC-analyzer-135** A reference given to a reference input of a function block call or a method call is checked as a function's reference parameter is: on a `REF_TO INT` input `r`, `h(r := REF(d))` and `h(r := rd)` on a `DINT` `d` and a `REF_TO DINT` `rd`, and `h(r := REF(ri))` on a `REF_TO INT` `ri`, report P4026, with type punning allowed too, as `f(REF(d))` does for a function's `REF_TO INT` parameter; `h(r := REF(i))` on an `INT`, `h(r := ri)` and `h(r := NULL)` do not, nor does `ri` given to an input referencing an alias of `INT`, and `h(r := d)` and `h(r := 0)`, which do not give a reference, are not checked.

**REQ-IC-analyzer-087** A reference variable assigned to a variable that is not a reference reports P2032, and so does one assigned to a reference to another type, unless type punning is allowed (`--allow-ref-type-punning`) and the two types are held the same way (REQ-IC-analyzer-153): `i := ri` and `ri := rd` on a `REF_TO INT` and a `REF_TO DINT` report P2032, with type punning allowed too, and `ri2 := ri` does not, nor with type punning allowed does `ru := rd` on a `REF_TO UDINT`.

A field has the type its declaration records, so a `REF_TO` field of a function block instance or a structure is a reference wherever the rules ask whether a variable is one: dereferenced, assigned `NULL`, `REF()`, a reference or a value, or compared. A field used to have no type in these checks, so `h.rr^` reported P2031 and `h.rr := NULL` P2034 on a `REF_TO INT` input `rr`, and `h.rr := 0` reported nothing.

**REQ-IC-analyzer-131** A `REF_TO` field is a reference, and a field of another type is not: on an instance `h` of a block with a `REF_TO INT` input `rr` and an `INT` input `i`, `h.rr := NULL`, `h.rr := REF(x)` on an `INT` and `h.rr := ri` on a `REF_TO INT` report nothing, `h.rr := 0`, `h.rr := REF(r)` on a `REAL` and `h.rr := rd` on a `REF_TO DINT` report P2032, `h.rr + 1` reports P2033 and `h.rr = 0` P4049; `h.i^` reports P2031, `h.i := NULL` P2034, and `h.i := REF(x)` and `h.i := ri` P2032. A field a block inherits through `EXTENDS`, a field of an element of an array of instances, a member of `THIS^` and a structure field of a named reference type (`rp : IntRef`) are references as a block's own field is.

**REQ-IC-analyzer-120** A value that is not a reference assigned to a reference reports P2032, in every dialect: `ri := 0`, `ri := TRUE`, `ri := i` and `ri := i + 1` on a `REF_TO INT` and an `INT` report P2032, as does `pp := 0` on a CODESYS `POINTER TO INT`, and `ri := REF(i)`, `ri := NULL`, `ri2 := ri` and `ri^ := 5` do not. Where reference arithmetic is allowed (`--allow-ref-arithmetic`), a sum or difference with a reference operand is a reference: `pp := pp + 2` does not report.

**REQ-IC-analyzer-121** A reference compared with a value that is not a reference reports P4049, in every dialect: `ri = 0`, `0 <> ri`, `ri = i`, `ri < 0`, `i = NULL` and CODESYS's `pp <> 0` report P4049, and `ri = NULL`, `ri <> ri2` and `ri^ = 0` do not.

A dereference follows the value it is applied to as a variable index, so a value that is not a reference must not be dereferenced, whatever expression names it; a variable operand is judged by the environment's walk of it, any other expression by the type the analyzer resolved for it, and one whose type is unresolved is not reported ([#2285](https://github.com/ironplc/ironplc/issues/2285)).

**REQ-IC-analyzer-132** A dereference of a value that is not a reference reports P2031 whatever expression names the value: `r^^`, `(r^)^`, `5^`, `f()^`, `(i + 1)^` and `rr^^^` on a `REF_TO INT`, an `INT` and a `REF_TO REF_TO INT` report P2031, and `r^`, `(r)^`, `REF(i)^`, `ra[0]^` on an `ARRAY OF REF_TO INT`, `h.rr^` on a block instance's `REF_TO INT` field, `rr^^`, `(rr^)^` and `rn^^` on a `REF_TO IntRef` do not.

A reference to a reference (`REF_TO REF_TO INT`, spelled in place or through a named reference type, and CODESYS's `POINTER TO POINTER TO INT`) holds the index of a reference variable. Each level is checked as a reference to a value is: the place an assignment stores to is the target's type, or what it refers to for a store through a dereference, and a reference type is one type however it is spelled or named, the same as another when what they refer to is. A reference to a reference and a reference to a value are never the same type, so `r := REF(r)`, which stored a reference to a reference where a reference to an `INT` was expected and let `r^ := 5; y := r^` follow 5 as a variable index ([#2285](https://github.com/ironplc/ironplc/issues/2285)), is a mismatch.

**REQ-IC-analyzer-133** A reference to a reference is used at its own level, and reports P2032 at another, with type punning allowed (`--allow-ref-type-punning`) too, since a reference is held as nothing else is (REQ-IC-analyzer-156): on a `REF_TO INT` `r`, a `REF_TO DINT` `rd`, a `REF_TO REF_TO INT` `rr`, a `REF_TO IntRef` `rn` and an `INT` `i`, `rr := REF(r)`, `rn := REF(r)`, `rr2 := rr`, `rr^ := REF(d)`, `rr^ := r`, `rr^^ := 5`, `i := rr^^`, `r2 := rr^`, `rr^ := NULL`, `rr = NULL`, `rr^ = NULL`, `rr^ = r` and `rr^^ = 0` report nothing; `r := REF(r)`, `rr := REF(i)`, `rr := r`, `i := rr^`, `rr^ := 5`, `rr^ := rd` and `r := rr` report P2032; and `rr^^ := NULL` and `r^ := NULL`, which store `NULL` into the `INT`, report P2034.

A reference initialized with `REF(x)` in its declaration (`r : REF_TO INT := REF(x)`) stores the reference as `r := REF(x)` does, and the operand and the type are checked as for that assignment, under the same flags. The initial value used to be checked for neither, so `r : REF_TO INT := REF(r2)` on a `REF_TO INT` compiled and stored a reference to a reference in a reference to an `INT`, as `r := REF(r)` did ([#2285](https://github.com/ironplc/ironplc/issues/2285)).

**REQ-IC-analyzer-136** A reference's initial value `REF(x)` reports what assigning `REF(x)` to the reference reports, under the same flags: `x : REF_TO INT := REF(d)` on a `DINT`, `x : REF_TO INT := REF(r)` on a `REF_TO INT` and `x : REF_TO REF_TO INT := REF(i)` on an `INT` report P2032, with type punning allowed (`--allow-ref-type-punning`) too, when `x : REF_TO UDINT := REF(d)` reports nothing (REQ-IC-analyzer-153), `REF(arr[1])` reports P2030, `REF(s.a)` reports P2028, and `REF(t)` of a `VAR_TEMP` or of a function's input reports P2029 unless stack variables are allowed (`--allow-ref-stack-variables`); `x : REF_TO INT := REF(i)` on an `INT`, `x : REF_TO REF_TO INT := REF(r)` and `x : REF_TO INT := NULL` report nothing, and nor does a reference to an `ARRAY[1..3] OF DINT` spelled in place initialized with `REF()` of an `ARRAY[1..4] OF DINT`, while a reference to an `ARRAY[1..4] OF DINT` initialized with `REF()` of an `ARRAY[1..3] OF DINT` reports P2032 (REQ-IC-analyzer-154).

An access through a reference reads and writes the variable the reference is bound to as the type the reference refers to. Where the two types are held differently, the access gives a value the variable does not hold, or writes outside the variable. A `POINTER TO BYTE` bound to a `STRING[10]` read the string's header as its value, and a store through it overwrote the header, after which the string was no string. A `POINTER TO ARRAY[0..3] OF DINT` bound to an `ARRAY[0..1] OF DINT` stored into the variable after the array. Type punning allowed the first, and nothing compared the second, since an array spelled out in place has no name to be another type by. So a reference is bound only to a variable that is held as the type it refers to is, in every dialect. Type punning (`--allow-ref-type-punning`) lets a reference view a variable as another type that is held the same way, and as no other.

How a value is held decides it:

- **A slot.** An elementary type that is not a string, an enumeration and a subrange are held in a slot of 64 bits. A value of 32 bits or fewer fills the low 32 bits and is extended from them by their sign (REQ-VA-container-016), and within those 32 bits a value of 8 or 16 bits is extended by its own type's sign. So `DINT`, `UDINT`, `DWORD`, `REAL`, `TIME`, `DATE`, `TIME_OF_DAY` and `DATE_AND_TIME` are held one way, and so are the 64-bit types, `UINT` and `WORD`, and `USINT` and `BYTE`. `INT` and `SINT` are each held as no other type is: an `INT` holding -1 and a `WORD` holding `16#FFFF` are different slots. A `BOOL` is held as no other type is either, since a slot holding anything but 0 or 1 is no `BOOL`. An enumeration is held as a `DINT` is (REQ-EN-codegen-003) and a subrange as its base type is; neither is checked against its members or its range when a value is stored, so a store through a reference checks no less than an assignment does.
- **An array.** The elements lie one after another, so an array is held as an array of no more elements whose elements are held the same way. The bounds may differ: an index through a reference is checked against the bounds the reference's type declares. An element lies where the elements before it end, so an element that is an array or a string is held as itself only.
- **A string.** A string is held as a string of the same encoding is, of any length. The VM reads a string's capacity and length from its own header, and a store through a reference stops at the capacity the header declares (REQ-RT-vm-002), which the reference's type may overstate.
- **A structure, a function block and a reference.** A structure is held as a structure with the same fields is, a function block as itself only and not as a block it extends, and a reference as a reference to a type of the same shape, at every level.

**REQ-IC-analyzer-153** With type punning allowed (`--allow-ref-type-punning`), a reference bound to a variable of another type reports P2032 unless the two types are held the same way: a pointer to `DWORD` bound to a `REAL`, to `REAL` to a `DWORD`, to `DINT` to a `UDINT`, to `DWORD` to a `TIME`, to `UDINT` to a `DATE`, to `LWORD` to an `LREAL`, to `WORD` to a `UINT`, to `BYTE` to a `USINT`, to `DINT` to an enumeration and to `INT` to a subrange of `INT` report nothing; a pointer to `BYTE` bound to a `STRING[10]`, to `INT` to a `DINT`, to `DWORD` to an `LWORD`, to `REAL` to an `LREAL`, to `WORD` to an `INT`, to `INT` to a `UINT`, to `BYTE` to a `SINT`, to `BYTE` to a `BOOL`, to `STRING` to an `INT`, to `INT` to an enumeration and to `WORD` to a subrange of `INT` report P2032. Without type punning a reference bound to a variable of another named type reports P2032, however the two are held.

**REQ-IC-analyzer-154** A type spelled out in place has no name to be another type by, so a reference to one is bound to a variable that is held the same way, with type punning allowed or not: a pointer to `ARRAY[0..1] OF DINT` bound to an `ARRAY[1..2] OF DINT` or an `ARRAY[0..3] OF DINT`, to `ARRAY[0..1, 0..1] OF INT` bound to an `ARRAY[1..4] OF INT`, to `ARRAY[0..1] OF DWORD` bound to an `ARRAY[0..1] OF REAL` and to `INT` bound to an `INT(0..10)` report nothing; a pointer to `ARRAY[0..3] OF DINT` bound to an `ARRAY[0..1] OF DINT`, to `ARRAY[0..1] OF WORD` bound to an `ARRAY[0..1] OF INT`, to `ARRAY[0..1] OF STRING[20]` bound to an `ARRAY[0..1] OF STRING[10]`, to an array of a structure bound to an array of a structure with other fields, to an array bound to a variable that is not one, to `INT` bound to an array and to `WORD` bound to an `INT(0..10)` report P2032.

**REQ-IC-analyzer-155** With type punning allowed, a reference to a string is bound to a string of the same encoding, of any length: a pointer to `STRING` bound to a `STRING[10]` and to `WSTRING` bound to a `WSTRING[10]` report nothing, and a pointer to `WSTRING` bound to a `STRING` and to `STRING` bound to a `WSTRING[10]` report P2032.

**REQ-IC-analyzer-156** With type punning allowed, a structure is viewed as a structure with the same fields, a function block as itself only, and a reference as a reference to the same type: a pointer to a structure bound to a variable of a structure type with other fields, to `DINT` bound to a structure, to a function block bound to an instance of a block that extends it, to `DWORD` bound to a pointer, to a pointer bound to a `DWORD` and to a `POINTER TO DWORD` bound to a `POINTER TO REAL` report P2032; a pointer to a structure bound to a variable of that type or of another structure type with the same fields, and a pointer to a function block and to a pointer bound to a variable of that type, report nothing.

A call leaves a reference in its result, or in an output the caller stores with `=>`. The reference is stored where a reference variable of its type is. It used to be stored unchecked: `p := F()` with a result that is a pointer to `DINT`, and `k(q => p)` with an output that is one, bound a pointer to `INT` in every dialect.

**REQ-IC-analyzer-157** A reference a call leaves is stored where a reference variable of its type is (REQ-IC-analyzer-087), in every dialect: a function's or a method's result that is a pointer to `DINT`, assigned to a pointer to `INT` (`p := F(x)`, `p := (F(x))`, `p := k.M()`), and an output that is one, stored in a pointer to `INT` (`F(x, q => p)`, `k(q => p)`), report P2032, and the same with a pointer to `INT` report nothing; with type punning allowed a result that is a pointer to `UINT` is stored in a pointer to `WORD`, and without it reports P2032.

**REQ-IC-analyzer-158** A call to a method whose result is a reference spelled in place (`METHOD M : POINTER TO INT`) has that reference type, as a call to a function whose result is one has. It used to have no type, so no rule judged where its result was stored.

**REQ-IC-analyzer-134** A TwinCAT `REFERENCE TO` does not nest: `rr : REFERENCE TO IntRef` on a `REF_TO INT` type, `rr : REFERENCE TO REF_TO INT`, `rp : REFERENCE TO POINTER TO INT`, `pp : POINTER TO REFERENCE TO INT` and `TYPE RR : REFERENCE TO IntRef` report P2036, labelled at the named target or at the variable for a target spelled in place, and `r : REFERENCE TO INT`, `pp : POINTER TO POINTER TO INT` and `pr : POINTER TO IntRef` report nothing. TwinCAT declares neither `REFERENCE TO REFERENCE` nor `POINTER TO REFERENCE`. IronPLC gives a `REFERENCE TO` variable its auto-dereference by its own declaration (`xform_insert_implicit_deref`), which a reference reached through another has not, and which does not reach through a pointer the variable refers to, so a `REFERENCE TO` a pointer, which TwinCAT does declare, is not supported either.

### Subranges and fields

A value of a subrange type is operated at its base type: the name the type relations, the conversion pass and the code generator read for it is its base type's. It used to be known by the subrange's own name, which no relation judged, so a comparison fell back to the left operand's type and narrowed a wider right operand to the subrange, an arithmetic operation took the left operand's subrange type, and codegen computed both at the type of their context. A subrange parameter takes a value of its base type, as a subrange variable does when assigned.

A field of a structure has its declared type, a subrange field its base type, whether the structure is a variable, an element of an array variable or an element of an array that is itself a field. A field reached through an element of an array field (`h.items[1].a`), and a subrange field, used to have no type.

**REQ-IC-analyzer-092** A subrange operand is operated at its base type, in a comparison, an arithmetic operation and a function of several inputs of one type: in `s < l` on a subrange of `INT` and an `LINT` the subrange is converted to `LINT` where the `LINT` used to be narrowed to the subrange, `s + i` on an `INT` is an `INT`, in `s + b` on a subrange of `LINT` the subrange is converted to `LINT`, and in `l := MAX(u, u)` on a subrange of `UINT` the `UINT` result is converted to `LINT`.

**REQ-IC-analyzer-093** An operation on a subrange assigned to a target narrower than its result is a type mismatch: `d := s + b` on a `DINT`, a subrange of `INT` and a subrange of `LINT` reports P4035, as `d := i + l` does.

**REQ-IC-analyzer-094** An argument of a subrange parameter's base type is accepted, and a wider one is not: `f(i)` and `f(s + 1)` with a parameter of a subrange of `INT` report nothing, and `f(d)` on a `DINT` reports P4026.

**REQ-IC-analyzer-095** A field of a structure has its declared type wherever the structure is, and a subrange field its base type: `h.items[1].a` on an array field of structures with a `DINT` field `a` is a `DINT`, converted to `LINT` in `l := h.items[1].a`, and the subrange field `it.r` of a subrange of `INT` is an `INT`, so `r := s.v` on a `REAL` and a subrange field `v` of a subrange of `INT` reports nothing, and `r := h.items[1].a` reports P4035.

**REQ-IC-analyzer-103** A field of a structure or function block has the type it is declared with, as a variable does, whatever kind of type that is: the `STRING[10]` field `h.name` is a `STRING`, the `WSTRING[10]` field `h.wide` a `WSTRING`, the element `h.names[2]` of an `ARRAY[1..2] OF WSTRING[10]` field a `WSTRING`, a field of the enumeration `COLOR` a `COLOR`, and so is a function block output `inst.state` of that enumeration.

### Loops

A `FOR` loop stores its initial value in its control variable and compares and steps it at the control variable's type.

**REQ-IC-analyzer-079** The initial value, final value and step of a `FOR` loop are converted to the type of its control variable as an assigned value is: in `FOR l := d TO e` on an `LINT` and two `DINT`s both bounds are converted to `LINT`.

### Subscripts, shift counts and string positions

An array subscript is compiled at `DINT`, and the count of a shift or rotate at `LINT` when the shifted value is operated at 64 bits and at `DINT` otherwise, whatever their own types: the literals of both already take those types (see Literals). The pass converts a subscript or count of another operation type to that type as an assigned value is converted, so an unsigned subscript is converted to `DINT` whatever its width. A 64-bit subscript, or a 64-bit count of a 32-bit value, is narrowed: the code generator narrowed it before the conversion was recorded, and recording it makes the narrowing visible. A subscript indexes at 32 bits, and no backend indexes at 64 bits. The conversion of a subscript whose type holds values outside the range of `DINT` is recorded as a checked conversion, `ConversionKind::Checked`, which traps rather than wraps, so that such a subscript selects no element rather than another one (REQ-LOW-analyzer-162 in the lowered program design's [Meaning of operations](lowered-program.md#310-meaning-of-operations)). A subrange holds the values of its base type here, as no operation enforces its bounds. Whether a count beyond the value's width should shift every bit out is a separate decision.

**REQ-IC-analyzer-100** A subscript whose operation type differs from `DINT`'s is converted to `DINT`, in a value and in an assignment target, and the conversion is checked when the subscript's type holds values `DINT` does not: the `LINT` of `a[l]`, the `LINT` sum of `a[d + l]`, the `UDINT`, `ULINT`, `DWORD` and `LWORD` of `a[ud]`, `a[ul]`, `a[dw]` and `a[lw]`, and an `LINT(0..3)` subrange, are converted to `DINT` by a checked conversion, the `UINT` of `a[u]` and the `WORD` of `a[w]` by an ordinary one, and the `SINT` of `a[s]` is not converted.

**REQ-IC-analyzer-101** A shift or rotate count whose operation type differs from the count's type is converted to it: the `LINT` count of `SHL(dw, l)` on a `DWORD` is converted to `DINT`, the `DINT` count of `SHL(lw, d)` and `ROR(lw, d)` and the `ULINT` count of `SHR(lw, ul)` on an `LWORD` to `LINT`, and a `SINT` count of a `DWORD` is not converted.

The position or length of a string function -- the `L` of `LEFT` and `RIGHT`, the `L` and `P` of `MID`, `DELETE` and `REPLACE`, and the `P` of `INSERT` -- is compiled at `DINT` whatever its own type, as a subscript is, and its literals already take that type. The pass converts one of another operation type to `DINT` the same way, so a 64-bit position or length is narrowed as the code generator narrowed it.

**REQ-IC-analyzer-104** A string function's position or length whose operation type differs from `DINT`'s is converted to `DINT`: the `LINT` of `LEFT(st, l)`, the `LINT` sum of `RIGHT(st, d + l)`, the `ULINT` length of `DELETE(st, ul, l)`, the `LINT` position of `INSERT(st, 'ab', l)` and the `UINT` of `LEFT(st, u)` are converted to `DINT`, and the `SINT` of `LEFT(st, s)` and the `DINT` position of `MID(st, l, d)` are not converted.

### Arguments

A call to a user-defined function passes each input by value at the operation type of its parameter. The pass records the conversion of an argument of another operation type to the type its parameter is passed as, and codegen compiles the argument at the parameter's width without choosing a conversion. A parameter is passed at its declared type, whatever kind of declaration declares it: a subrange at its base type and an alias at the type it names. An untyped literal takes its parameter's type, as it takes an assignment target's, so the parameter receives the value the program wrote. Codegen used to operate it at its default type (`DINT` or `REAL`, ADR-0028) and convert it, which rounded `f(0.1)` with an `LREAL` parameter to a `REAL` and failed on `f(5000000000)` with an `LINT` one.

**REQ-IC-analyzer-040** An argument whose operation type differs from its parameter's is wrapped in an `ImplicitConversion` to the parameter's type, whatever kind of expression the argument is: the `DINT` of `f(d)` with an `LINT` parameter is converted to `LINT`, and the `USINT` of `f(us)` and the `USINT` sum of `f(us + us)` with a `DINT` parameter to `DINT`.

**REQ-IC-analyzer-041** An argument of its parameter's operation type is not converted: the `SINT` of `f(s)` with an `INT` parameter is not wrapped, and neither is the `USINT` of `f(us)` with a `UINT` one.

**REQ-IC-analyzer-042** An untyped literal argument takes its parameter's type: the `1` of `f(1)` with an `INT` parameter is an `INT`, the `5000000000` of `f(5000000000)` with an `LINT` one an `LINT`, and the `0.1` of `f(0.1)` with an `LREAL` one an `LREAL`.

**REQ-IC-analyzer-043** A parameter of an alias or a subrange type is passed at the type it is operated as: the type the alias names, or the subrange's base type. An argument of the parameter's own type is not converted: in `f(p)` with `p` and the parameter both of an alias of `LREAL`, `p` is not wrapped.

An argument and a result are judged against an alias as an assigned value is: at the type the alias names ([ADR-0077](../adrs/0077-an-alias-is-compatible-wherever-the-type-it-names-is.md)).

**REQ-IC-analyzer-138** An argument is accepted for a parameter of an alias type when it is for one of the type the alias names, in every dialect: `f(5)`, `f(i)` and `f(t)` on a parameter of an alias of `INT`, an `INT` `i` and a `t` of another alias of `INT`, and `g('abc')` on a parameter of an alias of `STRING[255]`. `f(d)` on a `DINT` reports P4026.

**REQ-IC-analyzer-139** An enumeration and its aliases are one enumeration: a value of either is accepted for a parameter of the other, and a value of another enumeration reports P4026.

**REQ-IC-analyzer-140** The result of a call assigned to a variable of an alias or a subrange type is checked at the type the variable is operated as: `m := f()` with `f` returning an `INT` and `m` of an alias or a subrange of `INT` is accepted, and with `f` returning a `DINT` reports P4027.

**REQ-IC-analyzer-044** A named argument is converted as a positional one is.

**REQ-IC-analyzer-045** The arguments of a standard function, other than those REQ-IC-analyzer-143 and REQ-IC-analyzer-148 convert, and of a `VAR_IN_OUT` parameter, are not converted.

**REQ-IC-codegen-001** An argument narrower than its parameter is widened by its own signedness: a `UDINT` above `i32::MAX` passed to an `LINT` parameter keeps its value.

An input of a function block call is stored in a field of the block, and an argument of a method call in a parameter of the method. Both are converted as an assigned value is, to the declared type of the field or parameter (see Assignments).

**REQ-IC-analyzer-046** An input of a function block call is converted to the declared type of its field: in `b(x := d)` on an `LINT` field and a `DINT` the `DINT` is converted to `LINT`, and in `c(PV := d)` on a `CTU_LINT` it is converted to `LINT`, the declared type of the standard block's input.

**REQ-IC-analyzer-048** A positional input of a function block call is stored in the input the block declares in its place, as IEC 61131-3 binds a non-formal call: in `b(d, i)` on a block whose inputs are an `LINT` and a `REAL`, the `DINT` is converted to `LINT` and the `INT` to `REAL`.

**REQ-IC-analyzer-047** An argument of a method call is converted to the declared type of its parameter, whether it is positional or named, and in a call statement or a call expression: in `k.Set(u)` on an `LINT` parameter and a `UDINT` the `UDINT` is converted to `LINT`.

**REQ-IC-analyzer-123** An input of a function block call or an argument of a method call that its field or parameter does not accept reports P4026, as a function's argument does: it is held to the relation an assigned value is, so a value that widens to the declared type passes (ADR-0029, ADR-0031) and a narrowing one or one of another kind does not. In `b(x := i)`, `b(x := u)`, `b(x := l)` and `b(x := s)` on a `DINT` field and an `INT`, a `UDINT`, an `LINT` and a `STRING`, the `INT` passes and the others report P4026, and so do `k.Set(l)` and `k.Set(s)` on a `DINT` parameter.

A `VAR_IN_OUT` of a function block or a method refers to the caller's variable, as a function's does, so its argument is not converted ([VAR_IN_OUT Parameters](var-in-out-parameters.md#semantics)). Each requirement below holds whichever conversions the options allow.

**REQ-IC-analyzer-144** An argument of an elementary `VAR_IN_OUT` of a function block or a method whose type is not the parameter's reports P4059, also where a `VAR_INPUT` of that type accepts it: an `INT`, a `REAL` and a `REF_TO DINT` given to a `DINT` one each do. An alias is the type it names and a subrange its base type. An untyped literal is held to REQ-IC-analyzer-123.

**REQ-IC-analyzer-150** An argument of a `STRING` or `WSTRING` `VAR_IN_OUT` of a function block or a method that holds fewer characters than the parameter, or is of the other character width, reports P4059, and one that holds as many or more is accepted: a `STRING[4]` given to a `STRING[20]` reports it and a `STRING[80]` does not. A string declared without a length holds the default string length. The length of an argument of a `VAR_IN_OUT CONSTANT` is not compared.

**REQ-IC-analyzer-151** An argument of an array `VAR_IN_OUT` of a function block or a method that is not an array of the same bounds and element type reports P4059, whether or not either array type is named: an `INT`, an `ARRAY[1..2] OF INT` and an `ARRAY[0..1] OF DINT` given to an `ARRAY[0..1] OF INT` do. A string element is of the same type when it holds as many characters, neither fewer nor more. A variable-length array is held to REQ-VLA-analyzer-021.

**REQ-IC-analyzer-152** An argument of a structure, enumeration, function block or reference `VAR_IN_OUT` of a function block or a method that is not of the same type reports P4059: an `INT`, and a structure of another name with the same fields, given to a structure do. An alias is the type it names. An instance of a function block derived from the parameter's is accepted.

Codegen drops a positional input of a function block call ([#1855](https://github.com/ironplc/ironplc/issues/1855)), so its recorded conversion has no effect until codegen binds it. Codegen stores the inputs of a standard function block in 32 bits whatever their declared type ([#2054](https://github.com/ironplc/ironplc/issues/2054)).

### Conversions that may change the value

With `--allow-implicit-integer-conversion`, a value of any integer or bit string type may be stored where another such type is expected, and keeps its low bits ([ADR-0079](../adrs/0079-implicit-integer-conversion-that-may-change-the-value-is-behind-a-flag.md)). The relation a stored value is judged by (`is_storable_as`) includes the conversion, and the relation an operator picks its type by (`are_types_compatible`) does not. No dialect enables the flag.

**REQ-IC-analyzer-141** With `--allow-implicit-integer-conversion`, an integer or bit string is accepted where any other is stored: `i := d`, `ud := d`, `w := dw`, `f(d)` on an `INT` parameter, `b(x := l)` on an `INT` input, `f(q => i)` on a `DINT` output and `i := g()` with `g` returning a `DINT` report nothing. Without it they report P4035, P4026 or P4027.

**REQ-IC-analyzer-142** The flag accepts nothing else: a `BOOL` or a `REAL` assigned to an `INT` reports P4035, a `DINT` given to an `INT` `VAR_IN_OUT`, of a function or a function block, reports P4059, `d < u` on a `DINT` and a `UDINT` reports P4049, and a constant the target does not hold, as in `i := DINT#100000`, reports P2026.

A store narrows the value to its target's storage (REQ-LOW-lowering-046), but nothing stores an argument of a standard function before the function reads it. The pass records such an argument's conversion as one that narrows.

**REQ-IC-analyzer-143** With the flag, an argument of a standard function whose input is a fixed integer or bit string type that does not accept it otherwise is wrapped in a narrowing `ImplicitConversion` to the input's type: the `DINT` of `INT_TO_REAL(d)` is converted to `INT`, and the `INT` of `INT_TO_REAL(i)` and the `SINT` of `INT_TO_REAL(s)` are not converted.

With `--allow-implicit-real-narrowing`, an `LREAL` may be stored where a `REAL` is expected, and becomes the nearest `REAL` ([ADR-0083](../adrs/0083-implicit-lreal-to-real-conversion-is-behind-a-flag.md)). `is_storable_as` includes this conversion too, and `are_types_compatible` does not. No dialect enables the flag.

**REQ-IC-analyzer-145** With `--allow-implicit-real-narrowing`, an `LREAL` is accepted where a `REAL` is stored: `r := l`, `a[1] := l` on an array of `REAL`, `s.r := l` on a `REAL` field, `f(l)` on a `REAL` parameter, `REAL_TO_INT(l)`, `b(x := l)` on a `REAL` input, `f(q => r)` on an `LREAL` output, `r := g()` with `g` returning an `LREAL`, and `r : REAL := C` with `C` an `LREAL` constant report nothing. Without it they report P4035, P4026, P4027 or P4022.

**REQ-IC-analyzer-146** The flag accepts nothing else: a `REAL` or an `LREAL` assigned to an `INT` and a `DINT` assigned to a `REAL` report P4035, and an `LREAL` given to a `REAL` `VAR_IN_OUT`, of a function or a function block, reports P4059.

**REQ-IC-analyzer-147** A constant beyond the range of `REAL` that is converted to a `REAL` reports P2040, whether or not it has the `LREAL#` prefix: `r := LREAL#1.0E300` does, as `r := 1.0E300` does, and so does `r : REAL := C` with `C` an `LREAL` constant of 1.0E300. A constant within the range is rounded: `r := LREAL#0.1` reports nothing. A constant named in a statement is judged as a variable: `r := C` reports nothing, and stores infinity.

**REQ-IC-analyzer-149** An initial value beyond the range of `REAL` that is stored in a `REAL` reports P2040 in every dialect and with no flag, whether or not it has the `LREAL#` prefix: `r : REAL := LREAL#1.0E300` does, and so do an element of an array initializer, a member of a structure or function block instance initializer, and the default of a type or a structure field. One within the range is rounded: `r : REAL := LREAL#0.1` reports nothing, as `i : INT := DINT#5` does not. A comparison stores nothing, so `r < LREAL#1.0E300` reports nothing.

A `REAL` is operated on at its storage width, so its conversion needs no narrowing kind.

**REQ-IC-analyzer-148** With the flag, an `LREAL` argument of a standard function whose input is a `REAL` is wrapped in an ordinary `ImplicitConversion` to `REAL`: the `LREAL` of `REAL_TO_INT(l)` is converted to `REAL`, and the `REAL` of `REAL_TO_INT(r)` is not converted.

### Literals

An untyped literal has a generic type (`ANY_INT`) until a context gives it one (ADR-0028). Codegen gives it one top-down: a statement passes the type it stores at into the expression, and that type flows through a negation, parentheses, an arithmetic operation and a function of several inputs of one type whose own type is generic until it reaches the literal. The pass records the type each literal reaches. An arithmetic operation of literals alone is folded to one literal before the pass runs. A literal operand of an arithmetic operation of a concrete type takes that type instead (`d + -1`), and a comparison operand or a function argument is typed by those constructs above.

**REQ-IC-analyzer-050** An untyped literal assigned to a target takes the type the target is stored at: the `1` of `l := 1` on an `LINT` is an `LINT`.

**REQ-IC-analyzer-051** The type of the context flows through a negation and parentheses: the `1` of `l := -(1)` is an `LINT`.

**REQ-IC-analyzer-053** The bounds and step of a `FOR` loop take the type of its control variable.

**REQ-IC-analyzer-054** A literal input of a function block call takes the declared type of the field it is stored in, for a user-defined block and a standard one: the `5` of `c(PV := 5)` on a `CTU` is an `INT`.

**REQ-IC-analyzer-055** A literal assigned through a dereference takes the type the reference refers to: the `5` of `r^ := 5` on a `REF_TO LINT` is an `LINT`.

**REQ-IC-analyzer-056** A literal assigned to a subrange target takes the subrange's base type.

Every construct a literal can sit in either passes the type of its context on, computes at a type of its own, or computes at a fixed type, and the literal takes the type it reaches:

**REQ-IC-analyzer-057** A function of several inputs of one type (`MIN`, `MAX`, `LIMIT`, `SEL`, `MUX`, `EXPT`, `ATAN2`) gives its literal inputs of that type its own type, not its context's: the `5` of `l := MAX(d, 5)` on an `LINT` and a `DINT` is a `DINT`, and the `DINT` result is converted to `LINT`.

**REQ-IC-analyzer-058** A literal selector of `MUX` takes `DINT`, the type `MUX` reads it as, whatever the type of the inputs it selects between, and one of `SEL` takes `BOOL`: `SEL(1, a, b)` selects `b` (ADR-0086).

**REQ-IC-analyzer-059** The count of a shift or rotate takes `LINT` when the shifted value is operated at 64 bits and `DINT` otherwise.

**REQ-IC-analyzer-060** A position or length input of a string function (`LEFT`, `RIGHT`, `MID`, `INSERT`, `DELETE`, `REPLACE`) takes `DINT`.

**REQ-IC-analyzer-061** The input of a type conversion function takes the conversion's source type: the `5` of `INT_TO_REAL(5)` is an `INT`.

**REQ-IC-analyzer-062** A comparison of two untyped literals compares at the left one's default type: both literals of `1 < 2` are `DINT`s.

**REQ-IC-analyzer-063** A literal argument of a method call takes the declared type of the parameter it is passed to.

**REQ-IC-analyzer-064** A literal subscript of an array access whose subscripts are not all literals takes `DINT`.

**REQ-IC-analyzer-069** A literal subscript of the target of an output assignment takes `DINT`, as one of an assignment's target does: the `2` of `f(q => a[2])`, `r := F(q => a[2])` and `k.M(mq => a[2])`.

`SIZEOF` measures its argument rather than computing it, so no backend compiles the argument; the literals of its subscripts are typed all the same, so that no literal in the analyzed library is left at a generic category.

**REQ-IC-analyzer-124** A literal subscript of the argument of `SIZEOF` takes `DINT`, as one of any variable does: the `2` of `d := SIZEOF(arr[2])` and the `1` and `2` of `d := SIZEOF(m[1, 2])`.

**REQ-IC-analyzer-065** The literals of a `CASE` selector take the selector's type, and those of an `IF`, `WHILE` or `REPEAT` condition the type the condition is tested at.

**REQ-IC-analyzer-067** An operation on one value of a numeric type passes its own type, not its context's, to its literal inputs: the count `1` of `lw := SHL(w, 1)` on an `LWORD` and a `DWORD` is a `DINT`, since the `DWORD` is shifted at 32 bits.

**REQ-IC-analyzer-068** The type the pass gives an untyped literal is recorded as inferred (`ExprType::Inferred`), and a prefixed literal's stays stated (`ExprType::Concrete`), so a rule can tell a type the program wrote from one the pass chose: the `1` of `l := 1` is an inferred `LINT`, the `LINT#1` of `l := LINT#1` a stated one.

**REQ-IC-analyzer-066** A typed numeric literal keeps its own type and, in a context of another numeric type, is wrapped in an `ImplicitConversion` to it: the `UDINT#4000000000` of `l := UDINT#4000000000` on an `LINT` is converted to `LINT`.

**REQ-IC-codegen-002** An integer or real literal compiles at the type the analyzer recorded for it, not at a type its context passes down: `l := 5000000000` stores 5000000000, and `l := UDINT#4000000000` stores 4000000000.

A time, date, boolean or bit-string literal names its own type and compiles at it, as a typed numeric literal does. A literal codegen builds itself has no recorded type: a member initializer of a function block instance takes the field's type in a user-defined block, and in a standard one a number is stored as a `DINT` and any other literal at the field's type.

A literal a standard function does not give a type to (`TRUNC`, a typed time function such as `MUL_TIME`) takes its default type, as does a literal argument of a user-defined function whose parameter the argument pass did not give it, before the argument's conversion. The member initializers of a function block instance, which codegen compiles as expressions it builds itself, are not typed by the pass.

## Codegen

Every expression compiles at its own type, the one the analyzer recorded for
it, and codegen converts nothing to the type of the expression it is used in:
where a value is used at another type, the analyzer recorded the conversion,
or the program wrote one, such as `INT_TO_REAL`. A value with no operation
type -- the buffer of a string, the data offset of an aggregate, or a constant
codegen builds itself -- is loaded at the default slot type.

**REQ-IC-codegen-019** Codegen chooses no conversion of its own: with the recorded conversions removed, `l := ud` on an `LINT` and a `UDINT`, `r := i` on a `REAL` and an `INT`, and `lr := r * r` on an `LREAL` and a `REAL` are internal errors (P9998), since lowering assigns only a value of the destination's type, rather than compiled with a conversion.

An `ImplicitConversion` compiles its operand at the operand's own type and
converts it to the type the node records. A comparison compiles at the type of
its left operand, else of its right one when the left one has no type codegen
can place. A pair of which neither operand has one is reported (P9999) rather
than compiled at the type of its context. Codegen does not choose a
comparison's operand type, and does not decide which operand to convert.

An operation on one value -- a negation, `NOT`, a numeric function of one
input (`ABS`, `SQRT`, ...), `MOVE`, or a shift or rotate, whose count only
says how far -- has its operand's type, and computes at that type, as an
arithmetic operation computes at its result's: `NOT` of a `BOOL` at `BOOL`, a
negation of a `TIME` at `TIME`. One the analyzer gave no type is reported
rather than computed at another type.

A function of several inputs of one type (`MAX`, `MIN`, `LIMIT`, `SEL`, `MUX`,
`EXPT`, `ATAN2`) computes at the type the analyzer recorded for the call, and
selects its builtin by that type's width and signedness. Each input compiles at
the type recorded for it, which for an input of the function's type is the
call's width (see Standard functions). A call without a recorded type is
reported, not compiled at another type.

**REQ-IC-codegen-003** An operation on one value assigned to a wider target computes at its operand's type: `lw := SHL(dw, 1)` with `dw = 16#80000000` stores 0, `lw := NOT dw` with `dw = 0` stores `16#FFFFFFFF`, and `l := -d` with `d` the least `DINT` stores that `DINT`.

A variable is read at its own type. A variable of a reference type holds the index of the variable it refers to, and its own type is the reference, which the analyzer knows by `REF_TO` and the type it references (see References), so it is read as that 64-bit index whatever it refers to. A read through it is a dereference, which the analyzer spells as one even for a bare `REFERENCE TO` read.

**REQ-IC-codegen-010** A variable of a reference type is read as the 64-bit index it holds, whatever type it refers to: with `q := REF(r)` on a `REAL` `r` that is not the first variable, `q^` reads `r`, and so does `q2^` after `q2 := q`; a `REF_TO LREAL` reads its target the same way.

**REQ-IC-codegen-004** A function of several inputs of one type selects its builtin at the type the analyzer recorded for the call, whatever the type of its context: `MAX` of the `UDINT`s 3000000000 and 1 passed to a `DINT` input of a function block selects 3000000000, and `l := MAX(i, l2)` with `l2 = 5000000000` stores 5000000000.

A condition of an `IF`, `ELSIF`, `WHILE` or `REPEAT` compiles at its own type,
the `BOOL` the analyzer gave it, as any other expression does. A comparison in
it reads its operand type from its operands, so the condition passes no
operand type down.

**REQ-IC-codegen-007** A condition compiles at its `BOOL` type whatever its comparisons compare: `IF NOT (a > b)` with the `DWORD`s `a = 5` and `b = 3` skips its body, and so does the same condition on `LWORD`s.

A field of a user-defined function block and a parameter of a method are
operated at their declared type, whatever kind of declaration declares them: a
subrange at its base type. A value stored through a dereference is compiled at
the type the analyzer gave it, which is the referenced type, and truncated to
that type's width as a value stored in the variable directly is (ADR-0001).

**REQ-IC-codegen-005** A value stored in a function block field, a method parameter or through a dereference keeps the value of its declared type: `b(x := 4000000000)` on a field of a subrange of `LINT` stores 4000000000, and `q^ := 1.5` on a `REF_TO REAL` stores 1.5.

**REQ-IC-codegen-021** A value stored through a dereference wraps at the width of the type the reference refers to: `p^ := a + a` on `SINT`s of 100 stores -56, as `x := a + a` does.

**REQ-IC-codegen-014** A time or date stored in a variable or input of its long type keeps its value: `ld := d` with `d = D#2100-01-01` stores `LDATE#2100-01-01` where it stored a date thousands of millennia away, and so do `ldt := dt` after 2038, `keep(x := d)` on an `LDATE` input, `lt := t` with `t = T#-5s` and `ltod := tod`.

**REQ-IC-codegen-023** A short time or date stored in a variable of its long type keeps its value whatever names it, and so does a bit string literal stored in a wider bit string: the literals `DT#2100-01-01-12:00:00`, `D#2100-01-01`, `T#-5s` and `TOD#23:00:00` stored in an `LDT`, an `LDATE`, an `LTIME` and an `LTOD`, and `DWORD#16#FFFF_FFFF` stored in an `LWORD`; the function forms `ADD(dt, t)` and `SUB(dt, t)` with `dt` after 2038, `ADD(t, t)` and `ADD(t, t, t)` with `t = T#-5s`, and `ADD(tod, t)`; and, with a date after 2038 or a negative time, the operators `dt + t`, `t + t` and `tod + t`, the typed calls `ADD_DT_TIME(dt, t)`, `ADD_TIME(t, t)`, `ADD_TOD_TIME(tod, t)` and `CONCAT_DATE_TOD(d, tod)`, `DT_TO_TOD(dt)`, the parenthesized variable `(dt)`, an array element, a structure field, and the result and the argument of a user-defined function.

A bit string and the unsigned integer of its width, which `--allow-cross-family-conversion` lets one stand for the other (ADR-0031), share an operation type, so a value stored from one to the other is not converted and keeps its bits.

**REQ-IC-codegen-027** A value stored from a bit string to the unsigned integer of its width, or back, keeps its bits: `BYTE` and `USINT`, `WORD` and `UINT`, `DWORD` and `UDINT`, and `LWORD` and `ULINT` holding all ones store 255, 65535, 4294967295 and 18446744073709551615 in each direction, and so do a `UINT` stored in a `WORD` structure field and passed to a `WORD` input of a function.

**REQ-IC-codegen-029** A value `--allow-implicit-integer-conversion` lets a narrower or differently signed type take keeps its low bits, wherever it is stored: with the `DINT` 100000, the `INT` of `i := d`, of a structure field, of a function's parameter, of a function block's input and of `f(q => i)` is -31072, and so is the `INT` that `INT_TO_DINT(d)` and `INT_TO_REAL(d)` convert; the `SINT` of `s := d` is -96; the `LINT` 4295067296 stored in an `INT` is -31072; and the `DINT` -1 stored in a `UDINT` is 4294967295.

**REQ-IC-codegen-030** With `--allow-implicit-real-narrowing`, an `LREAL` stored in a `REAL` becomes the nearest `REAL`, wherever it is stored: 0.1 becomes the `REAL` nearest to 0.1, 16777217 becomes 16777216, 1.0E-300 becomes 0 and 1.0E300 becomes infinity. An argument of a standard function whose input is a `REAL` is rounded before the function reads it, so `REAL_TO_DINT(l)` of 16777217 is 16777216.

**REQ-IC-codegen-009** The result of a call to a user-defined function or a method, and a dereference, stored in a wider target keep their value: `l := big(u)` with `big` returning the `UDINT` 4000000000 stores 4000000000, as do `l := k.Big()` and `l := p^`, and `lr := half(3.0)` with `half` returning a `REAL` stores 1.5.

**REQ-IC-codegen-022** A function block output stored by a call in a target of another type keeps its value: `f(q => lr)` with the `REAL` output `q = 1.5` stores 1.5 in an `LREAL`, `f(qu => lu)` with the `UDINT` output `qu = 4000000000` stores 4000000000 in an `LINT`, `f(qd => a[2])` with the `DINT` output `qd = -5` stores -5 in an element of an `ARRAY OF LINT`, and `c(CD := TRUE, CV => l)` on a `CTD` counted below zero stores -1 in an `LINT`.

An arithmetic operation, in the operator and the function form, computes at
its own result type: a typed overload's routine, or the numeric type at whose
width the analyzer placed every operand, a subrange's being its base type. An
operation with neither, or with an operand of another width, is an internal
error, rather than compiled at the type of the expression it is used in,
which is how a subrange operand and a field reached through an array of
structures used to compile.

**REQ-IC-codegen-012** An operation on a subrange or on a field reached through an array of structures computes at its own type, as on a variable of the base or field type: `gt := s > l` with `s = 10` on a subrange of `INT` and `l = 4294967297` stores `FALSE`, `l := s * s` with `s = 100000` on a subrange of `DINT` wraps at 32 bits as `DINT * DINT` does, `l := MAX(u, v)` with `u = 4000000000` on a subrange of `UDINT` stores 4000000000, `l := h.items[1].a * h.items[2].a` on `DINT` fields of 100000 wraps at 32 bits, and a `REAL` or `LREAL` target converts such a field's value rather than reading its bits: `r := s.v` with a subrange field `v = 7` of a subrange of `INT` stores 7.0, and `lr := h.items[1].a` with `a = -5` stores -5.0.

**REQ-IC-codegen-017** The result of a standard function whose signature fixes its type keeps its value in a wider target: `lr := INT_TO_REAL(i)` with `i = 3` stores 3.0, `l := DINT_TO_UDINT(d)` with `d = -5` stores 4294967291, and `SUB_DT_TIME` and `DT_TO_DATE` of a date after 2038 stored in an `LDT` and an `LDATE` keep the date.

**REQ-IC-codegen-011** `TRUNC`, `BCD_TO_INT` and `SIZEOF` compute at the integer type the analyzer recorded for the call: `x := TRUNC(r)` with `r = 2.75` and a `REAL` target stores 2.0, `l := TRUNC(lr)` with `lr = 5000000000.5` stores 5000000000, and `SIZEOF` and `BCD_TO_INT` assigned to an `LINT` store their value at 64 bits.

A parameter of a user-defined function is passed at its declared type the same way, whatever kind of declaration declares it.

**REQ-IC-codegen-006** A function's parameter of an alias or a subrange type receives the value of the type it is operated as: `pass(p)` with `p = 2.5` and a parameter of an alias of `LREAL` passes 2.5, and `pass(b)` with `b = 5000000000` and a parameter of an alias or a subrange of `LINT` passes 5000000000.

**REQ-IC-codegen-028** An argument and a result of another type than an alias arrive converted to the type the alias names: the `INT` 7 of `half(i)` and the literal `3` of `half(3)` on a parameter of an alias of `LREAL` are 7.0 and 3.0, a `STRING[30]` passed to a parameter of an alias of `STRING[10]` keeps its first 10 characters, and an `INT` result stored in a variable of an alias of `LINT` keeps its value.

**REQ-IC-codegen-016** A function or method whose return type is an alias or a subrange returns the value of the type it is operated as: `keep(x)` and `k.Half()` with a return type that is an alias of `LREAL` return 2.5 and 1.25, and a function returning a subrange or an alias of `LINT` returns 4294967298 and 4294967297.

Every other variable of a function, a method or a function block body -- a local, a field, a function's or a method's return value -- is stored and loaded at its declared type too, whatever kind of declaration declares it: the type the analyzer resolved for it, a subrange at its base type, an enumeration as a `DINT` and a reference as its 64-bit index.

**REQ-IC-codegen-020** A function's return value of a subrange of `LINT` and a method-local `REFERENCE TO` are stored at 64 bits: `f := p` in a function returning a subrange of `LINT`, and `r REF= target` on a method-local `REFERENCE TO INT`, store the 64-bit value with a 64-bit store.

`AND`, `OR` and `XOR` compute at the type the analyzer recorded for the operation, to which it converted an operand of another width.

A typed time or date function compiles each operand at the type the analyzer recorded for it, which is the width the routine computes at. Lowering does not lower an operand of another width, so its statement is not compiled (P9999), rather than widened as the code generator used to widen a short operand of a long form and the number a duration is scaled by. The analyzer writes a typed fold as the calls it folds to, so no step widens the previous step's result on the stack.

An array subscript and a shift or rotate count compile at the type the analyzer recorded for them, which is `DINT`, or `LINT` for the count of a value operated at 64 bits. A subscript of another width is an internal error, and lowering does not lower a count of another width, so its statement is not compiled; neither is narrowed or widened as the code generator used to. The code generator compiles a checked conversion of a subscript as a subscript check (`CHECK_SUBSCRIPT_I64`, `CHECK_SUBSCRIPT_U64` or `CHECK_SUBSCRIPT_U32`), which leaves a value in the range of `DINT` as it is and traps (`V4007`) on any other.

**REQ-IC-codegen-022** A subscript whose conversion the analyzer recorded as checked traps with `V4007` when its value is outside the range of `DINT`, rather than selecting the element at the position its low bits name: an `LINT` subscript of 4294967297 on `ARRAY[0..3]`, and a `UDINT` subscript of 4294967295, a `DWORD` of `16#FFFFFFFF` and a `ULINT` of 18446744073709551615 on `ARRAY[-3..100]`, each trap.

**REQ-IC-codegen-015** A subscript or shift count whose conversion the analyzer did not record is not compiled: with the recorded conversions removed, `a[l]` and `a[d + l]` report P9998, `SHL(dw, l)` and `SHL(lw, d)` report P9999, and `a[d]` and `SHL(dw, d)` compile.

A string function's position or length compiles at the type the analyzer recorded for it, which is `DINT`. Lowering does not lower one of another width, so its statement is not compiled, rather than narrowed as the code generator used to.

**REQ-IC-codegen-018** A string position or length whose conversion the analyzer did not record is not compiled: with the recorded conversions removed, `LEFT(st, l)`, `MID(st, d, l)`, `INSERT(st, 'ab', l)` and `REPLACE(st, 'ab', l, d)` report P9999, and `LEFT(st, d)` compiles.

`INT_TO_BCD` selects its encoding by the width of its input, the bit string as wide as it (REQ-IC-analyzer-090). An input of a width with no encoding is an internal error, not encoded at the width of the call's context as the code generator used to.

**REQ-IC-codegen-013** A typed time or date operation whose operand conversion the analyzer did not record is not compiled: with the recorded conversions removed, `lt + t`, `SUB_LDATE_LDATE(lda, da)`, `lt * d`, `MUL_LTIME(lt, r)` and `t * l` report P9999, and `lt + lt` compiles.

**REQ-IC-codegen-008** `AND`, `OR` and `XOR` keep every bit of their widest operand and widen their result by its own type: with `lw = 16#100000000` and `w = 1`, `w OR lw` and `lw OR w` give `16#100000001`, and with the `DWORD`s `d1 = 16#80000000` and `d2 = 1`, `lw := d1 OR d2` stores `16#80000001`.
