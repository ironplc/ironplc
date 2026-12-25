# Keyword Function Forms Design

## Problem

IEC 61131-3 defines function forms for operators: `MOD(a, b)`, `AND(a, b)`, `OR(a, b)`, `XOR(a, b)`, and `NOT(a)`. These are the functional equivalents of the infix/prefix operators `a MOD b`, `a AND b`, `a OR b`, `a XOR b`, and `NOT a`.

The IronPLC parser tokenizes MOD, AND, OR, XOR, and NOT as keyword tokens (`TokenType::Mod`, `TokenType::And`, etc.), not as identifiers. The `function_name()` parser rule only accepts `TokenType::Identifier`, so these keywords cannot appear as function call names. Writing `MOD(a, b)` produces a parse error.

The analyzer already registers signatures for all five functions, and codegen already routes them to the correct opcodes. The problem is purely in the parser.

## Approach

Extend the `function_name()` PEG rule to accept these keyword tokens as alternatives, following the existing `variable_identifier()` pattern in the codebase.

### Parser change

Only the `function_name()` rule in `compiler/parser/src/parser.rs` needs modification. Add `TokenType::Mod`, `TokenType::And`, `TokenType::Or`, `TokenType::Xor`, and `TokenType::Not` as alternatives after the existing `identifier()` path.

### Disambiguation

The PEG `expression()` precedence macro handles operator-vs-function disambiguation naturally. Operator rules like `x:(@) _ tok(TokenType::Mod) _ y:@` require a left-hand operand and cannot match `MOD(...)` at the start of a subexpression. The `function_expression()` at the bottom of the precedence chain matches it instead.

### NOT special case

`NOT(x)` will continue to parse as `NOT (x)` (unary operator applied to parenthesized expression) in expression context, because the `unary_expression` rule consumes the `NOT` token before `function_expression` gets a chance. This is semantically equivalent for single boolean arguments — the codegen already emits the correct NOT opcode via the unary operator path. No special handling is needed.

### Scope of changes

- **Parser:** Modify `function_name()` rule.
- **Lexer:** No changes.
- **Analyzer:** No changes (signatures already registered).
- **Codegen:** No changes (routing already exists).

## Signatures and code generation

Each function form is one row of the table in
`compiler/analyzer/src/intermediates/operator_function_form.rs`: the function
name, the operator it is a form of, the category every operand has, and whether
the result is the operand type or `BOOL`. The analyzer derives the signature
from the row, and the signature's `BuiltinFunction::Operator` carries the row's
operator to codegen, which compiles the call as that operator.
Neither side keeps a second copy, so the function form cannot accept a narrower
set of operands than its operator, or compile to something other than it.

The categories are those of IEC 61131-3. The bitwise boolean functions were
once declared `BOOL`-only, which rejected `AND(w1, w2)` on `WORD` while
`w1 AND w2` was accepted ([#1567](https://github.com/ironplc/ironplc/issues/1567)).
`MOD` was once declared `ANY_NUM`, which let `MOD(r1, r2)` on `REAL` through
analysis to fail in codegen, which has no floating-point remainder opcode
([#1619](https://github.com/ironplc/ironplc/issues/1619)); IEC 61131-3 Table 24
defines `MOD` over `ANY_INT` only.

The operator spelling of `MOD` is held to the same row. The rule
`rule_operator_operand_type_check` checks `a MOD b` against the `ANY_INT`
category the function-call check applies to `MOD(a, b)`, so the two spellings
agree by construction. With `--allow-bit-string-arithmetic`
([ADR-0053](../adrs/0053-bit-string-arithmetic-behind-its-own-flag.md)) both
also take a bit string, judged as the unsigned integer of its width.

`ADD`, `SUB`, `MUL` and `DIV` also have typed overloads on the time and date
types (IEC 61131-3 Table 30), so their rows carry the names of those
overloads beside the numeric category, and one resolver decides which
overload applies to both spellings. The operator rule checks their operands,
in either spelling, and reports a mismatch as P4049; the function-call rule
checks only their arity. See
[Arithmetic Operator Overloads](arithmetic-operator-overloads.md).

**REQ-KF-analyzer-001** `ADD`, `SUB`, `MUL` and `DIV` accept two `ANY_NUM` operands and return the operand type, or a pair of one of their typed overloads of [Arithmetic Operator Overloads](arithmetic-operator-overloads.md) and return its result type.

**REQ-KF-analyzer-002** `GT`, `GE`, `EQ`, `LE`, `LT` and `NE` accept two `ANY_ELEMENTARY` operands and return `BOOL`.

**REQ-KF-analyzer-003** `AND`, `OR` and `XOR` accept two `ANY_BIT` operands (`BOOL`, `BYTE`, `WORD`, `DWORD`, `LWORD`) and return the operand type.

**REQ-KF-analyzer-004** `NOT` accepts one `ANY_BIT` operand and returns the operand type.

**REQ-KF-analyzer-005** For a function form without typed overloads, an argument outside the category of its operands is reported as P4026.

**REQ-KF-analyzer-006** `MOD` accepts two `ANY_INT` operands and returns the operand type. (With `--allow-bit-string-arithmetic` it accepts bit strings too; see REQ-AO-analyzer-017.)

**REQ-KF-analyzer-007** Without `--allow-bit-string-arithmetic`, an operand of the `MOD` operator outside `ANY_INT` is reported as P4049, and an operand `MOD(a, b)` accepts, `a MOD b` accepts.

**REQ-KF-codegen-001** A call to the function form of an operator, assigned to a variable of its result type, compiles to the same bytecode as the operator expression with the same operands.

## Extensible forms

IEC 61131-3 marks `ADD`, `MUL`, `AND`, `OR` and `XOR` *extensible* (Tables 24
and 26): a call takes any number of inputs `IN1`, `IN2`, ..., `INn`. The row
says so in its arity column, and the analyzer registers the row through the
same extensible-signature mechanism `MUX` uses, with `IN1` and `IN2` declared
and no upper bound. A `FunctionSignature` continues its input parameters past
the declared ones for an extensible function by counting on from the last
declared name, so the argument-type check and named-argument binding treat the
third input exactly as the second. Codegen folds the arguments from the left:
`ADD(a, b, c)` is `(a + b) + c`, which for the two inputs of a binary form is
the same code as before. `GT`, `GE`, `EQ`, `LE` and `LT` are extensible too,
but they are not a fold (see [Extensible comparisons](#extensible-comparisons)).
The remaining forms, `NE` among them, stay binary.

**REQ-KF-analyzer-008** `ADD`, `MUL`, `AND`, `OR` and `XOR` accept any number of inputs of their operand category, two or more.

**REQ-KF-analyzer-009** Every other function form of an operator, `NE` among them, accepts exactly the inputs it declares; a call with more is reported as P4018.

**REQ-KF-analyzer-010** Every input of an extensible call without typed overloads (`AND`, `OR`, `XOR`) is checked against the operand category, so an input beyond the second outside it is reported as P4026.

**REQ-KF-analyzer-011** The named inputs of an extensible call bind by number, `IN3` after `IN2`, so a call may name inputs beyond the declared ones and in any order.

**REQ-KF-codegen-002** A call to an extensible function form with `n` inputs compiles to the same bytecode as the operator expression folded from the left over the same inputs.

### Extensible comparisons

IEC 61131-3 also declares `GT`, `GE`, `EQ`, `LE` and `LT` extensible, with
another meaning: each input is compared with the next, and the result is
`TRUE` when every comparison is. `GT(a, b, c)` is `(a > b) AND (b > c)`, a
decreasing sequence, and `EQ(a, b, c)` says the inputs are all equal. `NE` is
not extensible. A conformance test of the standard reported the missing form.

Their rows say `Arity::Extensible`, so they bind and check their inputs as
`ADD` does. CODESYS and TwinCAT may not take three inputs, and their
documentation could not be checked when this was written, so the base set
decides the form, as it decides the extensible `CONCAT`
([ADR-0074](../adrs/0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md)):
the `iec61131-3-ed2` and `iec61131-3-ed3` base sets declare the comparisons
extensible, and the `codesys` and `twincat` base sets do not. Where they are
not extensible, the analyzer registers the two-input signatures in place of
the extensible ones, and a third input is P4018 with help on writing the call
as comparisons joined by `AND`.

Every input compares at one type, the type all of them widen to, as
`MAX(a, b, c)` computes at it (see
[Comparison Operand Type](comparison-operand-type.md)). Lowering joins the
comparisons with the eager `AND`, as the standard's `&` reads. An input
between two others is compared twice but evaluated once: a variable or a
constant is read again, and any other input is stored in a temporary the
first time and read from it the second (see
[Lowered Program](lowered-program.md), REQ-LOW-lowering-218). So a function
called as a middle input runs once.

**REQ-KF-analyzer-012** With a base set that declares the comparisons extensible, as the `iec61131-3-ed2` and `iec61131-3-ed3` base sets do, `GT`, `GE`, `EQ`, `LE` and `LT` accept any number of inputs, two or more; with one that does not, as the `codesys` and `twincat` base sets, they accept exactly two, and a call with more is reported as P4018 with help on writing it as comparisons joined by `AND`.

**REQ-KF-codegen-003** A call to `GT`, `GE`, `EQ`, `LE` or `LT` with `n` inputs that are variables or constants compiles to the same bytecode as each input compared with the next and the comparisons joined by `AND` from the left: `GT(a, b, c)` as `(a > b) AND (b > c)`.

**REQ-KF-codegen-004** Each input of an extensible comparison is evaluated once, in order, so `GT(a, f(), c)` calls `f` once and compares its one result with `a` and with `c`.

## Testing

- Add parser tests for each keyword-as-function-call (`MOD(a, b)`, `AND(a, b)`, `OR(a, b)`, `XOR(a, b)`).
- Add end-to-end tests for MOD, AND, OR, XOR through the full pipeline.
- Run the extensible comparisons end to end, a middle input with a side effect among them.
- Confirm `NOT(x)` produces the correct result via the existing unary operator path.
