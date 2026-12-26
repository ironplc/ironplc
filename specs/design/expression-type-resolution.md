# Design: Expression Type Resolution

status: implemented
date: 2026-09-28

## Overview

Every expression in the AST carries the type of its value, by identity:
`Expr::expr_type`. The analyzer's rules and codegen read an expression's type
from it and from nowhere else, so an expression cannot have two types that
disagree.

### Building On

- **[ADR-0013](../adrs/0013-expression-type-annotation-via-wrapper-struct.md)**:
  the `Expr` wrapper carries the annotation.
- **[ADR-0055](../adrs/0055-concrete-type-ids-numbered-by-debug-tag.md)**:
  types are identified by a numeric `TypeId`, and an elementary type's id is
  its debug type tag.
- **[ADR-0001](../adrs/0001-bytecode-integer-arithmetic-type-strategy.md)**:
  the promote-operate-truncate model codegen implements from the type.

## The annotation

```rust
// compiler/dsl/src/textual.rs
pub enum ExprType {
    Concrete(TypeId),         // a value of exactly this type
    Literal(GenericTypeName), // an untyped literal, typed by where it is used
    Null,                     // NULL, of whichever reference type it is used as
}

pub struct Expr {
    pub kind: ExprKind,
    pub expr_type: Option<ExprType>, // None until resolved, or when unresolvable
    pub span: SourceSpan,
}
```

A declaration carries the id of the type it declares in
`VarDecl::type_id`, filled in by `xform_resolve_decl_types`:

- a named type takes its name's id;
- a type spelled out in place (an inline array, enumeration or subrange) is
  entered in the `TypeEnvironment` as an anonymous type with no name, one
  per declaration;
- a reference type is the one type `TypeEnvironment::reference_to(target)`
  interns, so `REF_TO INT` is the same type wherever it is spelled.

The pass runs before the `SymbolEnvironment` is built, so each variable's
`SymbolInfo::type_id` holds the same id as its declaration.

A field is declared as a variable is, so the pass also records, in the
`TypeEnvironment`, the id of the declared type of each field of a structure
or function block (`TypeEnvironment::field_type`).

A structure's type lists its fields, and the environment records the id of
each field's declared type beside it. The two are recorded by different
passes, so they come from one declaration only if each takes the same one: a
structure's field ids are recorded once (`TypeEnvironment::record_structure`),
and only on a structure, so they are those of the declaration whose type the
environment keeps, the first of a repeated name (P2007).

**REQ-ETR-analyzer-006** A repeated type name keeps its first declaration's fields: with `TYPE Pair : STRUCT f : INT; END_STRUCT; END_TYPE` followed by a second `Pair` whose `f` is a `STRING` and which adds `g`, `field_type` of `Pair` and `f` is `INT`, and `Pair` has no field `g`. A structure declared after a type of another kind of its name, such as `TYPE Pair : INT`, records no field on that type.

A type's representation never changes once the type is entered, and a
function block's type names the block and lists none of its fields. A block's
type is entered before declared types are resolved, so that `f : FB` resolves
to it, and by the time its variables' types are known it has been copied into
the types that use it: an array of the block declared ahead of it, such as a
top-level `VAR_GLOBAL`, which is placed before every other declaration. A
field list in the type would be in each copy as the copy was taken, and two
copies of one block could disagree. So the environment records a block's
fields -- its `VAR_INPUT`, `VAR_OUTPUT`, `VAR_IN_OUT` and `VAR` variables, in
order, each with its section and the id of its declared type -- and every
reader looks them up by the block's id (`TypeEnvironment::block_fields`,
`block_field`, `field_type`). A standard block's fields are recorded the same
way when the environment is built.

A block's fields, the names of its properties and the block it `EXTENDS`,
whose fields and properties an instance of the derived block has too, are
recorded together, once (`TypeEnvironment::record_block`): a repeated block
name keeps its first
declaration (P4013), and a library block named like a standard one records
nothing on the standard block. Only a function block the library declares is
recorded as a base: a structure has no fields a block inherits, and the symbol
environment and code generation do not inherit a standard block's, so typing
them here would let a program pass analysis and fail later.

**REQ-ETR-analyzer-002** The type environment records one field for each `VAR_INPUT`, `VAR_OUTPUT`, `VAR_IN_OUT` and `VAR` variable a function block declares, in the order it declares them, with its section and the id of its declared type, whatever that type: a structure, a string, an array and a reference are recorded as an `INT` is, and a `VAR_TEMP` is not. The block's type lists none of them.

**REQ-ETR-analyzer-005** Two declarations that spell the same array of a function block declare types of the same shape wherever they are in the library: a top-level `VAR_GLOBAL g : ARRAY[1..2] OF Counter`, placed before every block, and `VAR_EXTERNAL g : ARRAY[1..2] OF Counter` in a program are the same type, so the external matches the global.

**REQ-ETR-analyzer-003** A field a function block inherits through `EXTENDS` has the type the block that declares it gives it: `field_type` of the derived block and `count`, an `INT` the base block declares, is `INT`. A base that is not a function block the library declares gives no field: `EXTENDS Pair` on a structure `Pair` does not make `Pair`'s field `f` a field of the block, and `EXTENDS TON` does not make `Q` one.

A selection `v.f` may name a field of `v`'s type or, on a function block, a
property. The environment answers both, so that a rule asking whether `f`
names anything reads one answer. `field_names` gives the names of the fields:
a block's own fields in order, then those of each block it inherits from,
nearest first, and a structure's in the order its type lists them. Only a type
recorded as a structure or a block has any: an interface is entered as an
empty structure, so that a variable of it resolves, and `field_names` gives
nothing for it rather than an empty list. `has_property` says whether a block,
or a block it inherits from, declares a property of a name. Only the name is
recorded: property access is not implemented.

**REQ-ETR-analyzer-007** On a block `Derived EXTENDS Base`, `field_names` lists `Derived`'s fields in declaration order, then `Base`'s. A structure's are in declaration order, as are an alias's of it; `field_names` of an interface or an elementary type is `None`. `has_property` of `Derived` holds for a property `Derived` declares and for one `Base` declares, and not for a field; `has_property` of `Base` does not hold for a property only `Derived` declares.

`expr_type` is left out of `Expr`'s equality: its ids are allocated per
compilation, so an expected expression built by hand cannot know them.

## Resolution

`xform_resolve_expr_types` folds the library bottom-up and sets `expr_type`
on each expression from its operands' types:

| Expression | Type |
|---|---|
| Untyped literal (`5`, `16#A5`, `1.5`) | `Literal(UnsignedIntLiteral)` for an unsigned integer literal, which is judged and shown as `ANY_INT`; `Literal(ANY_INT)` for a signed one; `Literal(ANY_REAL)` for a real |
| Typed literal, string, time, boolean | the elementary type |
| Variable | its declaration's `type_id`; an element or field, the element's or field's type; an element of a reference to an array, the referenced array's element type |
| Arithmetic operator | the result of the overload that applies (see [Arithmetic Operator Overloads](arithmetic-operator-overloads.md)), else the concrete operand's type; of untyped integer literals, `ANY_INT` (see *Untyped integer literals*) |
| Unary operator, parenthesised expression | the operand's type; a negation or `NOT` of an untyped integer literal, see *Untyped integer literals* |
| `AND`, `OR`, `XOR`, `AND_THEN`, `OR_ELSE` | the concrete operand's type; of untyped integer literals, see *Untyped integer literals* |
| Comparison | `BOOL`; the operands compare at the type one widens to (see [Comparison Operand Type](comparison-operand-type.md)) |
| Function call | the overload's result, else the declared return type, else for a generic return type the argument bound to it |
| Enumerated value | its enumeration, when qualified |
| `REF(x)` | `reference_to(x's type)` |
| Dereference | the referenced type (`TypeEnvironment::referenced_type`) |
| `NULL` | `Null` |
| Implicit conversion | the type it converts to, recorded when the node is inserted |

### Unary plus

Unary plus (`+x`) is a dialect extension: IEC 61131-3 defines only negation
and `NOT` as unary operators, and a plus sign belongs to a literal only when
it is written directly against the digits (`+0.5`). The parser recognizes
it everywhere; the analyzer rejects it unless `--allow-unary-plus` is set,
before constant folding can fold it away, so a unary plus in a `VAR`
initializer is reported as one in a statement is. Where it is allowed it is
the identity: it takes the operands negation takes and has its operand's
type, and lowering passes its operand through, so no back end sees it.

**REQ-ETR-analyzer-017** Without `--allow-unary-plus`, a unary plus reports P4110, in a statement and in a `VAR` initializer: `y := (+x)` and `y := ( +    0.5 * x)` each report it, while `y := +0.5 * x`, whose sign belongs to the literal, does not.

**REQ-ETR-analyzer-018** A unary plus has the type of its operand and accepts the operands negation accepts: with `--allow-unary-plus`, `+n` on a `DINT` is a `DINT`, and `+x` on a `BOOL`, a `TOD`, a `DATE` or a `DT` reports P4049.

### Untyped integer literals

IEC 61131-3 defines an integer literal as one that represents a value of an
integer type or of `BOOL`, `BYTE`, `WORD`, `DWORD` or `LWORD` (IEC
61131-3:2003 §1.3.43), and its grammar lets the same unprefixed text be a
`bit_string_literal` as well as an `integer_literal` (Annex B.1.2.1), so an
unsigned integer literal written without a prefix stands for a bit string
where its context expects one (ADR-0067). An integer whose width its context
picks, such as the result of `TRUNC`, is not a literal and does not. The two
have different categories, so the relation can tell them apart:
`UnsignedIntLiteral` (shown as `ANY_INT`) for the literal and `ANY_INT` for
the integer.

An operation whose result takes its type from untyped literal operands
computes a value of the category it is declared on, and the literals stand
for the part of that category they can be: an arithmetic operation, a
negation or a numeric function (`ABS`) computes an integer, `ANY_INT`; a
bitwise operation, a shift or a rotation computes a bit string,
`UntypedBitString` (shown as `ANY_BIT`), which a `BYTE`, `WORD`, `DWORD` or
`LWORD` accepts and an integer or `BOOL` does not; a selection (`SEL`, `MUX`,
`MAX`, `MIN`, `LIMIT`, `MOVE`) or parentheses leave the literals a literal.
`ABS` of a literal is replaced by the literal's absolute value after
resolution, and the constant keeps the call's type. With
`--allow-untyped-int-to-bit-string`, which the CODESYS, TwinCAT and RuSTy
dialects enable, `ANY_INT` is accepted where a bit string is expected, and a
bitwise operation on literals is `ANY_INT` too, so it may also be stored in
an integer, as those dialects accept.

The same definition makes the literals 0 and 1 stand for Boolean data
(§2.2.1), so a literal is accepted where a `BOOL` is stored (ADR-0086): by an
assignment, an argument, an input or a result, or as an initial value. The
category alone does not say that a value is a literal: a selection has the
category of its first input, so `SEL(c, 0, TRUNC(r))` has a literal's. Every
input a selection chooses between is therefore asked. An operand of an
operator, a condition and a `CASE` label are not stored, so a number there is
judged by its type.

Whether the number is 0 or 1 is a question about its value, as whether 300 is
a `BYTE` is, so the same rule answers it (`rule_constant_range`), with a
problem of its own: a `BOOL` holds no range of integers. An accepted literal is
written as `FALSE` or `TRUE`, by the pass that records the type of a literal
and by the resolver of initial values, so a backend compiles a `BOOL` from a
Boolean literal only. The rules and the passes read one statement of what a
constant is as a value of a type, `constant_value::of`.

**REQ-ETR-analyzer-012** An unsigned integer literal written without a type prefix is `UnsignedIntLiteral`, decimal or based: `165` and `16#A5`. A negative integer literal, and a call to `TRUNC`, `BCD_TO_INT` or `SIZEOF`, are `ANY_INT`.

**REQ-ETR-analyzer-013** An arithmetic operation, a negation or a numeric function whose result takes its type from untyped integer literals is `ANY_INT`: `16#0F + 1`, `-5`, `ABS(5)` and `ADD(1, 2)`.

**REQ-ETR-analyzer-014** A bitwise operation, a shift or a rotation whose result takes its type from untyped integer literals is `UntypedBitString`: `16#0F AND 16#F0`, `NOT 16#0F`, `XOR(1, 2)` and `SHL(16#0001, 2)`; with `--allow-untyped-int-to-bit-string` each is `ANY_INT`.

**REQ-ETR-analyzer-015** A selection or a parenthesised expression of untyped integer literals is `UnsignedIntLiteral`: `MAX(1, 2)`, `SEL(TRUE, 1, 2)` and `(16#A5)`.

**REQ-ETR-analyzer-016** An `UnsignedIntLiteral` or `UntypedBitString` value is accepted where a `BYTE`, `WORD`, `DWORD` or `LWORD` is expected in every dialect, and an `ANY_INT` value there only with `--allow-untyped-int-to-bit-string`; an `UntypedBitString` value is not accepted where an integer or `BOOL` is: `ob := 16#A5`, `ob := 165` and `ob := 16#0F AND 16#F0` on a `BYTE` are accepted, `w := TRUNC(r)` and `ob := 16#0F + 1` report P4027 and P4035 without the flag and are accepted with it, and `i := 16#0F AND 16#F0` on an `INT` and `x := 16#0F AND 16#F0` on a `BOOL` report P4035.

**REQ-ETR-analyzer-019** The integer literals `0` and `1`, decimal or based, written without a type prefix, are accepted in every dialect where a `BOOL` is stored: assigned to a variable, an array element, a field, a bit of a bit string (`w.0 := 1`) or a function's result; passed as an argument of a function or a method, as an input of a function block, or as a `BOOL` input of a standard function (`SEL(1, a, b)`, `BOOL_TO_INT(1)`); and selected, `x := SEL(c, 0, 1)`, `x := MAX(0, 1)` and `x := MOVE(1)`.

**REQ-ETR-analyzer-020** Any other unsigned integer literal in one of those places reports P2052, once, and nothing else: `x := 2`, `f(2)` and `x := SEL(c, 0, 2)`.

**REQ-ETR-analyzer-021** A number that is not such a literal, or is not stored, is judged by its type, in every dialect, and reports no P2052 whatever its value: `x := -1`, `x := i`, `x := INT#1`, `x := 1.0`, `x := 1 + 1`, `x := NOT 1` and `x := 1 AND 0` report P4035, `f(-1)` P4026, `x := SEL(c, 0, TRUNC(r))` P4027, `c = 1` and `c AND 1` P4049, `IF 1` and `WHILE 0` P4072, and the label of `CASE c OF 2:` P4053.

**REQ-ETR-analyzer-022** An initial value of a `BOOL` that is an integer literal is judged by its value alone, whatever its prefix, as one of a `BYTE` is: `0`, `1` and `INT#1` are accepted, and `2`, `-1` and `INT#2` report P2052, for a variable, an element of an array initializer, a field of a structure or function block instance initializer, and the default of a type or a structure field.

**REQ-ETR-codegen-001** Where a `BOOL` is stored, the literal `0` is `FALSE` and `1` is `TRUE`.

A variable reference is typed by one walk, by type id
(`variable_type::type_id`): the variable's declared type, then
`TypeEnvironment::field_type` for a field, `element_type` for a subscript and
`referenced_type` for a dereference. A subscript of a reference to an array
indexes the array it refers to, as a subscript of its dereference does: a
TwinCAT `REFERENCE TO` is always used without `^`, and a `REF_TO` a subscript
follows without `^`. A rule that asks the type of a reference
(`variable_type::of`) takes the representation of the type the same walk
reaches. Neither reads a field's type from the fields a representation lists,
so a field has the one type its declaration records.

A subscript list subscripts one array and gives one subscript for each of its
dimensions, so an element of an array of arrays is selected one bracket per
array (`rows[1][2]`), and an element of a multi-dimensional array by one list
(`m[1, 2]`). A list with too few or too many subscripts selects no element and
has no type; `rule_array_subscript_count` reports it (P4085). An array type
that records no dimensions has none to count against.

A list on something that is not an array, nor a reference to one, selects no
element and has no type either; `rule_array_subscript_operand` reports it
(P4097), whatever the dialect. Lowering indexes only an array (see
[Lowered Program](lowered-program.md)), so the analyzer rejects every other
list before it is lowered.

**REQ-ETR-analyzer-011** A subscript list on something that is not an array, nor a reference to one, reports P4097: with `x : DINT`, `q : STRING`, `a : ARRAY[1..3] OF DINT` and `pd : REF_TO DINT`, `x[1]`, `q[1]`, `a[1][2]`, `pd[1]` and `pd^[1]` each report it, and `a[1]` does not.

**REQ-ETR-analyzer-008** With `Row : ARRAY[1..3] OF DINT`, `rows : ARRAY[1..2] OF Row` and `m : ARRAY[1..2, 1..3] OF DINT`, `rows[1]` is a `Row`, `rows[1][2]` and `m[1, 2]` are `DINT`, and `rows[1, 2]`, `m[1]` and `m[1][2]` have no type.

**REQ-ETR-analyzer-009** A subscript of a reference to an array selects an element of the array it refers to, as a subscript of its dereference does: with `pa : REF_TO ARRAY[1..3] OF DINT` and `ra : REFERENCE TO ARRAY[1..3] OF DINT`, `pa[2]`, `pa^[2]` and `ra[2]` are `DINT`, and `pa[1, 2]` has no type.

The two rules that check a subscript list, `rule_array_subscript_count`
(P4085) and `rule_array_index_range` (P2027), count and bound it against the
array the walk reaches (`variable_type::subscripted_type_id`), so a list on a
reference to an array is checked against the array it refers to, as the walk
types it.

**REQ-ETR-analyzer-010** A subscript list on a reference to an array is checked against the array it refers to, with and without `^`: with `p : REF_TO ARRAY[1..5] OF INT`, `p[6]` and `p^[6]` report P2027, and with `p : REF_TO ARRAY[1..2, 1..3] OF DINT`, `p[1]` and `p^[1]` report P4085.

**REQ-ETR-analyzer-004** A rule asking the type of a field of a function block instance gets the type the field is declared with, whatever kind of type it is: on a block with a structure output `p`, a `STRING` output `s` and an `ARRAY[1..3] OF INT` variable `a`, `f.p` is the structure, `f.s` a `STRING`, `f.a` the array, `f.a[2]` an `INT`, and `f.p.x` the type of the structure's field `x`.

After the semantic rules, `xform_insert_implicit_conversions` records the
conversions the language makes without the program spelling them: an
`ExprKind::ImplicitConversion` around an operand converted to another type,
and an untyped literal given the type it is used as. See
[Implicit Conversions](implicit-conversions.md).

## Relations that compare by name

The compatibility relation (`type_compat::are_types_compatible`) and the
arithmetic overloads compare elementary types and generic categories by
name. They take their operand's name from `value_type::operand_type_name`,
derived from the `ExprType` each time it is asked for, so it cannot disagree
with it:

- an untyped literal is its generic category;
- an elementary type, or an alias of one, is the elementary name;
- a string is `STRING` or `WSTRING`;
- a reference is known by the type it references;
- a subrange is its own name, or its base type's when anonymous;
- any other type is its own name, and has none when anonymous.

`value_type::check` decides whether a value is accepted where a type is
required. A whole array, structure, enumeration or function block instance
is accepted only for its own type, or an array or structure of identical
shape; a subrange compares as its base type.

## Codegen

`CompileContext::types` holds every type's representation by id.
`type_info::expr_type_info` projects an expression's `expr_type` onto the
operation width and signedness codegen needs:

- an enumeration operates as a `DINT`;
- a subrange operates as its base type;
- a reference, and `NULL`, operate as a 64-bit address;
- an untyped literal defaults to `DINT` or `REAL`.

`type_info::decl_type_info` does the same for a declaration from its
`type_id`. `resolve_type_name` remains only for types written as names
with no declaration behind them: function return types, parameter types
from a signature, array element type names, and conversion function names.

## Inspecting the annotation

`ironplcc echo --types` writes the analyzed program as Structured Text with
the annotation shown as comments, so the types and conversions the analyzer
recorded can be read for a whole program. plc2plc renders it
(`write_to_string_with_types`). It is handed a function that names a
`TypeId`, so it does not depend on the analyzer, and the CLI hands it
`value_type::spelling`.

```
count := ( count (* INT *) + 1 (* CONSTANT INT *) ) (* INT *) ;
flag := ( big (* LINT *) > total (* DINT -> LINT *) ) (* BOOL *) ;
r := Pass ( 0.1 (* CONSTANT REAL -> LREAL *) ) (* LREAL *) ;
b := ( 1 (* CONSTANT ? ANY_INT *) < 2 (* CONSTANT ? ANY_INT *) ) (* BOOL *) ;
```

**REQ-ETR-plc2plc-001** The annotated rendering writes `(* T *)` after every expression, where `T` is the type recorded for it: `count (* INT *)`.

**REQ-ETR-plc2plc-002** An implicit conversion is written as its operand followed by `(* FROM -> TO *)`, and the operand has no comment of its own: `total (* DINT -> LINT *)`.

A literal, an enumerated value and `NULL` have values the compiler knows; a
variable, a call and an operation produce theirs at run time. The comment
tells them apart. A variable declared `CONSTANT` is still loaded at run time,
because constant folding substitutes only literals, so it is not marked. A
`CONSTANT FROM -> TO` comment is a conversion of a value known when compiling,
which the compiler could remove by giving the literal the type `TO`.

**REQ-ETR-plc2plc-003** A literal, an enumerated value and `NULL` are annotated with `CONSTANT` before the type, and no other expression is: `1 (* CONSTANT INT *)` but `count (* INT *)`.

The recording pass gives every untyped literal the type it is compiled at
(ADR-0056), so an expression left at a generic category has no type of its
own: it is one the analyzer did not decide, and it is marked as undecided, as
an expression with no type is.

**REQ-ETR-plc2plc-004** An expression whose type the analyzer did not decide is annotated with `?`: `(* ? *)` with no recorded type, and `(* ? ANY_INT *)` at a generic category.

**REQ-ETR-plc2plc-005** A unary operation and a dereference are parenthesised in the annotated rendering, so the comment on the operand and the comment on the operation are not written side by side: `( NOT flag (* BOOL *) ) (* BOOL *)`.

**REQ-ETR-plc2plc-006** The annotated rendering re-parses to the same library as the plain rendering of the same library.

An output assignment of a function block call stores a value the analyzer recorded but the program does not write: the output the call leaves (see [Call Binding](call-binding.md)). The annotated rendering writes that value's comment after the output.

**REQ-ETR-plc2plc-007** An output assignment is written with the comment of the value it stores after the output's name: `f(q (* REAL -> LREAL *) => out)`, and `f(NOT done (* BOOL *) => flag)` for a negated output.

A call of a standard function lists an input for each input the function declares, including one the call omits, whose value the analyzer wrote (see [Call Binding](call-binding.md)). The program wrote nothing for it, so it is not rendered.

**REQ-ETR-plc2plc-008** A function call is rendered without the inputs the analyzer wrote for the ones it omits: `LIMIT(IN := v, MX := 5)` is written with its `IN` and `MX` and no `MN`.

**REQ-ETR-analyzer-001** `value_type::spelling` writes an elementary type in upper case, any other named type by its declared name, and an anonymous type by its shape: `DINT`, `Color`, `ARRAY[1..2] OF DINT`.

The output is the analyzed program rather than the source: declarations are
in dependency order, named arguments are positional, constant expressions are
folded, and every file is merged into one output. Only the declarations of the
project's own files are written, not those of an activated library.
Assignment targets, `FOR` control variables and `CASE` labels are not
expressions, so they carry no comment.
