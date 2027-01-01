# Design: TwinCAT `REFERENCE TO` Reference Types

## Overview

This document describes support for the Beckhoff TwinCAT / CODESYS
`REFERENCE TO` reference type as a separately-flagged alternative to the
IEC 61131-3 `REF_TO` syntax already implemented in IronPLC (see
[ref-to.md](ref-to.md)). `REFERENCE TO` and `REF_TO` are surface variants of
the *same* underlying concept — a strongly-typed reference implemented as a
variable-table index — but with different usage models:

| Concern | IEC `REF_TO` (`--allow-ref-to`) | TwinCAT `REFERENCE TO` (`--allow-reference-to`) |
|---------|--------------------------------|------------------------------------------------|
| Declare | `r : REF_TO INT;` | `r : REFERENCE TO INT;` |
| Bind    | `r := REF(x);` | `r REF= x;` |
| Read    | `y := r^;` (explicit `^`) | `y := r;` (implicit dereference) |
| Write   | `r^ := 5;` (explicit `^`) | `r := 5;` (implicit dereference) |
| Validity| `r = NULL` | `__ISVALIDREF(r)` |

The reference **backend is reused wholesale**: references are type-erased to
`u64` variable-table indices, codegen emits `LOAD_INDIRECT`/`STORE_INDIRECT`,
and the VM traps on null (V4004). None of that depends on the surface keyword,
so `REFERENCE TO` maps onto the existing AST
(`ReferenceDeclaration`, `ReferenceInitializer`, `SemanticType::Reference`,
`ExprKind::{Ref, Deref, Null}`) and needs **no new backend**.

This document supersedes
[beckhoff-twincat-dialect.md](beckhoff-twincat-dialect.md) §2.1 and §3.6, which
treated `REFERENCE TO` as parse-only (a distinct `TypeSpec::ReferenceTo`
reported as unsupported). Here `REFERENCE TO` reuses the `REF_TO` backend to
produce executable code.

## Delivery

The feature is delivered in two phases, one PR each:

- **PR 1 — Front end & binding (this phase).** Flag, lexer keyword, parser
  productions for the `REFERENCE TO` type constructor and the `REF=` binding
  operator, AST tagging so the two syntaxes round-trip distinctly, and reuse of
  the whole existing `REF_TO` analyzer/codegen/VM backend. Access in this phase
  is via the existing explicit `^` operator (enough to prove end-to-end
  execution). Requirements `0xx`–`4xx` and `6xx`.
- **PR 2 — Implicit dereference & TwinCAT-faithful semantics (this phase).** An
  analyzer transform (`xform_insert_implicit_deref`) that makes bare uses of a
  `REFERENCE`-typed variable behave as an automatic dereference — a bare read
  reads *through* the reference and a bare `:=` write stores *through* it, with
  no explicit `^` — plus `__ISVALIDREF` (gated behind `--allow-reference-to`).
  Requirements `5xx`.

## Gating & coexistence

`REFERENCE TO` is gated behind a new `--allow-reference-to` flag,
following the established token-demotion pattern. A new `REFERENCE` keyword
token is demoted to `Identifier` unless `--allow-reference-to` is set — exactly
how `REF_TO`/`REF`/`NULL` are demoted today. The always-present grammar
productions never fire when the keyword is demoted.

`REF_TO` and `REFERENCE TO` are **not** made mutually exclusive. Per
[ADR-0038](../adrs/0038-no-restrictions-on-flag-combinations.md), the compiler
does not restrict `--allow-*` flag combinations; preference is expressed through
dialect presets. The CODESYS and TwinCAT dialects bundle `REFERENCE TO`; CODESYS
bundles `REF_TO` as well, so a real dialect does enable both. Coexistence stays
well-defined because each declaration carries a
`RefSyntax` tag (`RefTo` vs `ReferenceTo`); the PR-2 implicit-dereference
transform keys on `RefSyntax::ReferenceTo`, so `REF_TO` variables are never
implicitly dereferenced even when both flags are set.

## AST tagging

`ReferenceDeclaration` and `ReferenceInitializer` are shared by both syntaxes.
A `syntax: RefSyntax` discriminant records which keyword produced each node so
the renderer can reproduce the original keyword and binding operator:

```rust
pub enum RefSyntax {
    RefTo,        // IEC 61131-3 REF_TO
    ReferenceTo,  // TwinCAT / CODESYS REFERENCE TO
}
```

For `ARRAY [..] OF REFERENCE TO T`, the DSL `ArraySubranges.ref_to` field
changes from `bool` to `Option<RefSyntax>` (`None` = non-reference element,
`Some(_)` = reference element tagged with its surface syntax) so the two array
element syntaxes round-trip distinctly. The tag is only needed up to the
renderer; the analyzer and codegen collapse it to a bool
(`ref_to.is_some()`) at their boundaries, leaving the type system and backend
unchanged.

## `REF=` binding

The TwinCAT binding operator `r REF= x;` is recognized in assignment context
and lowered to the existing reference-assignment form `r := REF(x)` — a normal
assignment whose value expression is `ExprKind::Ref`. No new AST node or opcode
is required; the reference is bound exactly as the IEC form binds it.

### Binding the result of a call

`REF=` also binds a reference to the reference a call returns:
`r REF= fb.M(...)`, `r REF= F(...)`, and a function block's own method called
by its bare name (`r REF= GetTestByName(name)`), as TcUnit's `TEST`,
`FB_AdsTestResultLogger` and `FB_TestSuite` do. The call already *is* a
reference, so the assignment's value is the call expression itself, not
`REF()` of it, and `ref_bind` marks the assignment as a binding. The
implicit-dereference transform leaves a binding untouched
(REQ-RTO-analyzer-502), and lowering stores the call's value into the
reference as `r := F()` does for a `REF_TO` variable. A call whose result
is not a reference is reported (P2051), and a reference to another type
than `r`'s is a reference type mismatch (P2032).

A call's result is not a variable, so member access on it
(`r REF= f.M().field`) stays a syntax error (ironplc/ironplc#2730), and
using a returned `REFERENCE TO` as a value without `REF=` (`n := f.M();`) is
not dereferenced implicitly (ironplc/ironplc#2888).

## `REFERENCE TO` as a return type

A function, method, interface method or property may spell its return type
as `REFERENCE TO T` in place (`METHOD GetResults : REFERENCE TO ST_Results`),
as TcUnit's `I_TestResults` and `FB_TestSuite` do. The return type is a
`FunctionReturnType::Reference`, which holds the same `ReferenceSpec` a
reference spelled in place as another reference's target holds. The analyzer
resolves it to the one reference type to its target, as it resolves a
variable declared `r : REFERENCE TO T`, and records that type's id in the
return type, since the type has no name. The result variable, the method
signature and a function call's value all take that id, so the result is
bound with `REF=` in the body (`GetResults REF= results;`) and is a reference
value to the caller, exactly as with a named reference type
(`TYPE R : REFERENCE TO T; END_TYPE`).

`allow_reference_to` gates the form as it gates a variable declaration: the
`REFERENCE` keyword is demoted unless the flag is on, so the return type is a
syntax error without it. `POINTER TO` is accepted the same way under
`allow_pointer_to` (see [adr-and-pointer-to.md](adr-and-pointer-to.md)). The
IEC `REF_TO` is not: IEC 61131-3 reaches a reference result only through a
named type.

The lifetime rule P2029 applies to a binding of the result as to any other
`REF=`: binding a method's `VAR_TEMP` is reported. A method's own `VAR`
locals are not yet caught (ironplc/ironplc#2122), and a reference to a
function block's field names the field's slot in the bytecode VM
(ironplc/ironplc#2120), as any reference to a field does today.

---

## Requirements

Each requirement below carries a bold `REQ-RTO-<slug>-NNN` marker, where the
slug names the crate that owns (hosts) the conformance test. `RTO` is an unused
area prefix. Every marker has a spec-linked test named
`{area}_spec_req_rto_{nnn}_{description}` (the slug lives in the
`#[spec_test(REQ_RTO_<slug>_NNN)]` attribute, not the function name), enforced
per-crate via the crate-slug mechanism from
[ADR-0037](../adrs/0037-mandatory-crate-slug-in-requirement-ids.md).

### Options & dialects (parser)

**REQ-RTO-parser-001** The `codesys` dialect preset enables
`allow_reference_to`.

**REQ-RTO-parser-002** The `rusty` dialect preset does *not* enable
`allow_reference_to` (Rusty already carries `REF_TO`).

**REQ-RTO-parser-003** Setting both `allow_reference_to` and `allow_ref_to`
together is accepted — the compiler rejects no `--allow-*` combination
(ADR-0038).

### Lexer & keyword demotion (parser)

**REQ-RTO-parser-100** The text `REFERENCE` lexes as a single `Reference`
keyword token (distinct from `REF`, which `REFERENCE` shares a prefix with;
longest-match wins).

**REQ-RTO-parser-101** With `allow_reference_to` off, the `Reference` token is
demoted to `Identifier` so programs may use `REFERENCE` as an identifier.

**REQ-RTO-parser-102** With `allow_reference_to` on, the `Reference` token is
kept as the keyword.

**REQ-RTO-parser-103** `REFERENCE` is a valid identifier in standard mode (flag
off): a program declaring a variable named `REFERENCE` parses.

### Parser productions (parser)

**REQ-RTO-parser-200** `r : REFERENCE TO INT;` yields a
`ReferenceInitializer` tagged `RefSyntax::ReferenceTo`.

**REQ-RTO-parser-201** `TYPE T : REFERENCE TO INT; END_TYPE` yields a
`ReferenceDeclaration` tagged `RefSyntax::ReferenceTo`.

**REQ-RTO-parser-202** A `REF_TO` declaration is tagged `RefSyntax::RefTo`
(regression: existing syntax keeps its tag).

**REQ-RTO-parser-210** `r REF= x;` parses as a reference binding equivalent to
`r := REF(x)` — an assignment whose value is `ExprKind::Ref`.

**REQ-RTO-parser-211** `r REF= f.M(...);` parses as a reference binding whose
value is the method call (`ExprKind::MethodCall`), not `REF()` of it.

**REQ-RTO-parser-212** `r REF= F(...);` parses as a reference binding whose
value is the function call (`ExprKind::Function`).

**REQ-RTO-parser-220** `ARRAY [..] OF REFERENCE TO T` parses and tags the
element `Some(RefSyntax::ReferenceTo)`.

**REQ-RTO-parser-230** `r : REFERENCE TO INT;` in a `VAR_GLOBAL` block yields a
global variable whose reference initializer is tagged `RefSyntax::ReferenceTo`.

**REQ-RTO-parser-231** With `allow_reference_to` off, `r : REFERENCE TO INT;`
in a `VAR_GLOBAL` block is a syntax error.

**REQ-RTO-parser-240** A function, method, interface method or property whose
return type is `REFERENCE TO T` spelled in place has a
`FunctionReturnType::Reference` return type tagged `RefSyntax::ReferenceTo`,
whose span covers the type from its keyword to its target.

**REQ-RTO-parser-241** With `allow_reference_to` off, a `REFERENCE TO T`
return type is a syntax error.

**REQ-RTO-parser-242** A `REF_TO T` return type spelled in place is a syntax
error, even with `allow_ref_to`, `allow_reference_to` and `allow_pointer_to`
on.

### Type resolution & checking (analyzer)

**REQ-RTO-analyzer-300** `REFERENCE TO T` resolves to
`SemanticType::Reference`, reusing the `REF_TO` resolution path.

**REQ-RTO-analyzer-301** Binding a `REFERENCE TO` variable to a mismatched
target type is rejected (P2032), reusing the `REF_TO` type-compatibility rule.

**REQ-RTO-analyzer-310** A `REFERENCE TO T` or `POINTER TO T` return type
whose target `T` is not a declared type is rejected (P2042).

**REQ-RTO-analyzer-320** `r REF= call()` where the call's result is not a
reference is rejected (P2051).

**REQ-RTO-analyzer-321** `r REF= call()` where the call returns a reference to
another type than `r` refers to is rejected (P2032), unless
`allow_ref_type_punning` is set and the two types are held the same way
(REQ-IC-analyzer-153).

### Execution (codegen)

**REQ-RTO-codegen-400** Reading a `REF=`-bound `REFERENCE TO` variable via `^`
yields the referenced value.

**REQ-RTO-codegen-401** Writing through `^` to a `REF=`-bound `REFERENCE TO`
variable stores to the referenced variable.

**REQ-RTO-codegen-402** Dereferencing an unbound `REFERENCE TO` variable traps
`NullDereference` (V4004).

**REQ-RTO-codegen-420** An `ARRAY [..] OF REFERENCE TO T` element can be bound
(`REF=`) and accessed (`^`).

**REQ-RTO-codegen-421** A reference whose target is a named array type
(`REFERENCE TO ARR4` with `TYPE ARR4 : ARRAY [..] OF T`) is subscripted
through `^` exactly as a reference to the inline `ARRAY [..] OF T`.

**REQ-RTO-codegen-430** A global `REFERENCE TO` variable bound with `REF=` by a
program reads and writes the bound global.

**REQ-RTO-codegen-440** A `REFERENCE TO` variable bound with `REF=` to the
reference a call returns reads the referenced variable through a bare use and
writes it through a bare `:=`.

**REQ-RTO-codegen-442** A `REFERENCE TO` variable bound with `REF=` to the
result of a method returning a reference to its instance's field reads the
field. Until function block fields are addressed in place
(ironplc/ironplc#2120), the reference names the slot the bytecode VM copies
the field into for the call, so a write through it after the call returns
does not reach the instance.

**REQ-RTO-codegen-441** A method's result bound with `REF=` to the result of the
function block's own method, called by its bare name, gives the caller the
same reference.

### Round-trip rendering (plc2plc)

**REQ-RTO-plc2plc-600** A `ReferenceTo`-tagged declaration renders as
`REFERENCE TO <target>`.

**REQ-RTO-plc2plc-601** A `REF=` binding renders back as `REF=`.

**REQ-RTO-plc2plc-602** A `RefTo`-tagged declaration still renders as `REF_TO`
(regression).

**REQ-RTO-plc2plc-603** `REFERENCE TO` and `POINTER TO` return types render
back with their own keyword, on a function, method, interface method and
property.

**REQ-RTO-plc2plc-604** A `REF=` binding to a function or method call renders
back as `REF=` followed by the call.

### Implicit dereference & validity — PR 2 (analyzer, codegen)

The `xform_insert_implicit_deref` analyzer transform runs after late-bound
resolution and before both the reference semantic rules (`rule_ref_to`) and
codegen. It keys on each variable's `RefSyntax` tag, so only `REFERENCE TO`
variables are affected; `REF_TO`/`POINTER TO` keep explicit-`^` semantics. The
tag it reads is that of the declaration the name resolves to
([variable-binding.md](variable-binding.md)), so it does not matter where the
variable is declared.

**REQ-RTO-codegen-500** A bare read of a `REFERENCE TO`-declared variable
(`y := r;`, no `^`) reads the referenced value — the transform wraps the read
in an implicit dereference, so it behaves exactly as `y := r^;` would.

**REQ-RTO-codegen-501** A bare write to a `REFERENCE TO`-declared variable
(`r := v;`, no `^`) stores to the referenced variable — the transform marks the
assignment as a dereferencing store, so it behaves exactly as `r^ := v;` would.

**REQ-RTO-analyzer-502** The target of a `REF=` binding is *not* auto-dereferenced
— `r REF= x;` rebinds the reference itself, so the implicit-dereference transform
leaves the binding assignment (and its `REF()` value) untouched.

**REQ-RTO-codegen-503** `__ISVALIDREF(r)` is `FALSE` for an unbound
`REFERENCE TO` variable and `TRUE` once it has been bound with `REF=` — it lowers
to `r <> NULL` against the reference value itself (not its dereference).

**REQ-RTO-codegen-504** Two `REFERENCE TO` variables bound to the same target
observe each other's writes through bare (implicitly-dereferenced) access.

**REQ-RTO-analyzer-505** `__ISVALIDREF` is recognized as a builtin only when
`allow_reference_to` is set; with the flag off it stays an ordinary identifier
and an `__ISVALIDREF(...)` call is reported as an undeclared function.

**REQ-RTO-codegen-510** Arithmetic on a bare `REFERENCE TO` operand
(`y := r + 1;`) uses the dereferenced value and is *not* rejected as
arithmetic-on-a-reference (P2033), because the transform has already replaced the
bare operand with its dereference.

**REQ-RTO-analyzer-506** Whether a bare name is implicitly dereferenced is
decided by the declaration the name resolves to. A `REFERENCE TO` variable that
a function block inherits through `EXTENDS` at any depth, a global one used
without a `VAR_EXTERNAL` where the dialect allows that, and one of a named
global variable list, by its own name or through the list's, are dereferenced
as a variable of the body's own is. Where a nearer declaration of the name is
not `REFERENCE TO`, the name is not dereferenced.

**REQ-RTO-codegen-511** A `REFERENCE TO` variable that a function block
inherits through `EXTENDS` reads and writes the referenced variable through its
bare name, in the body and in the methods of the inheriting block.

**REQ-RTO-codegen-512** A global `REFERENCE TO` variable used without a
`VAR_EXTERNAL` reads and writes the referenced variable through its bare name.

---

## Requirements traceability

| Req | Claim | Test fn | Crate |
|-----|-------|---------|-------|
| REQ-RTO-parser-001 | `codesys` enables `allow_reference_to` | `options_spec_req_rto_001_*` | parser |
| REQ-RTO-parser-002 | `rusty` does not enable `allow_reference_to` | `options_spec_req_rto_002_*` | parser |
| REQ-RTO-parser-003 | Both flags coexist (ADR-0038) | `options_spec_req_rto_003_*` | parser |
| REQ-RTO-parser-100 | `REFERENCE` lexes as `Reference` | `lexer_spec_req_rto_100_*` | parser |
| REQ-RTO-parser-101 | Flag off → `REFERENCE` demoted | `xform_spec_req_rto_101_*` | parser |
| REQ-RTO-parser-102 | Flag on → `REFERENCE` kept | `xform_spec_req_rto_102_*` | parser |
| REQ-RTO-parser-103 | `REFERENCE` identifier in standard mode | `parser_spec_req_rto_103_*` | parser |
| REQ-RTO-parser-200 | `REFERENCE TO` var decl tagged | `parser_spec_req_rto_200_*` | parser |
| REQ-RTO-parser-201 | `REFERENCE TO` type decl tagged | `parser_spec_req_rto_201_*` | parser |
| REQ-RTO-parser-202 | `REF_TO` tagged `RefTo` | `parser_spec_req_rto_202_*` | parser |
| REQ-RTO-parser-210 | `REF=` parses as reference binding | `parser_spec_req_rto_210_*` | parser |
| REQ-RTO-parser-211 | `REF=` to a method call keeps the call | `parser_spec_req_rto_211_*` | parser |
| REQ-RTO-parser-212 | `REF=` to a function call keeps the call | `parser_spec_req_rto_212_*` | parser |
| REQ-RTO-parser-220 | `ARRAY OF REFERENCE TO` tagged | `parser_spec_req_rto_220_*` | parser |
| REQ-RTO-parser-240 | `REFERENCE TO` return type tagged | `parser_spec_req_rto_240_*` | parser |
| REQ-RTO-parser-241 | Flag off → `REFERENCE TO` return type rejected | `parser_spec_req_rto_241_*` | parser |
| REQ-RTO-parser-242 | `REF_TO` return type in place rejected | `parser_spec_req_rto_242_*` | parser |
| REQ-RTO-analyzer-300 | `REFERENCE TO T` resolves to Reference | `analyzer_spec_req_rto_300_*` | analyzer |
| REQ-RTO-analyzer-301 | Reference bind type mismatch rejected | `analyzer_spec_req_rto_301_*` | analyzer |
| REQ-RTO-analyzer-310 | Undeclared reference return target rejected | `analyzer_spec_req_rto_310_*` | analyzer |
| REQ-RTO-analyzer-320 | `REF=` to a non-reference call rejected | `analyzer_spec_req_rto_320_*` | analyzer |
| REQ-RTO-analyzer-321 | `REF=` to a mismatched reference call rejected | `analyzer_spec_req_rto_321_*` | analyzer |
| REQ-RTO-codegen-400 | Read through `^` yields value | `codegen_spec_req_rto_400_*` | codegen |
| REQ-RTO-codegen-401 | Write through `^` stores value | `codegen_spec_req_rto_401_*` | codegen |
| REQ-RTO-codegen-402 | Unbound deref traps NullDereference | `codegen_spec_req_rto_402_*` | codegen |
| REQ-RTO-codegen-420 | `ARRAY OF REFERENCE TO` element access | `codegen_spec_req_rto_420_*` | codegen |
| REQ-RTO-codegen-421 | Named array type target subscript | `codegen_spec_req_rto_421_*` | codegen |
| REQ-RTO-codegen-440 | `REF=` to a call's reference reads and writes the target | `codegen_spec_req_rto_440_*` | codegen |
| REQ-RTO-codegen-442 | `REF=` to a method's field reference reads the field | `codegen_spec_req_rto_442_*` | codegen |
| REQ-RTO-codegen-441 | `REF=` to an own method's reference | `codegen_spec_req_rto_441_*` | codegen |
| REQ-RTO-plc2plc-600 | `REFERENCE TO` declaration renders | `plc2plc_spec_req_rto_600_*` | plc2plc |
| REQ-RTO-plc2plc-601 | `REF=` binding renders | `plc2plc_spec_req_rto_601_*` | plc2plc |
| REQ-RTO-plc2plc-602 | `REF_TO` still renders (regression) | `plc2plc_spec_req_rto_602_*` | plc2plc |
| REQ-RTO-plc2plc-603 | Reference return types render | `plc2plc_spec_req_rto_603_*` | plc2plc |
| REQ-RTO-plc2plc-604 | `REF=` to a call renders | `plc2plc_spec_req_rto_604_*` | plc2plc |
| REQ-RTO-codegen-500 | A bare read auto-dereferences | `codegen_spec_req_rto_500_*` | codegen |
| REQ-RTO-codegen-501 | A bare write auto-dereferences | `codegen_spec_req_rto_501_*` | codegen |
| REQ-RTO-analyzer-502 | The target of `REF=` is not auto-dereferenced | `analyzer_spec_req_rto_502_*` | analyzer |
| REQ-RTO-codegen-503 | `__ISVALIDREF` reflects binding state | `codegen_spec_req_rto_503_*` | codegen |
| REQ-RTO-codegen-504 | Aliasing observed through implicit deref | `codegen_spec_req_rto_504_*` | codegen |
| REQ-RTO-analyzer-505 | `__ISVALIDREF` recognized only when flag set | `analyzer_spec_req_rto_505_*` | analyzer |
| REQ-RTO-codegen-510 | Arithmetic on a bare reference uses the deref value | `codegen_spec_req_rto_510_*` | codegen |
| REQ-RTO-analyzer-506 | The resolved declaration decides the dereference | `analyzer_spec_req_rto_506_*` | analyzer |
| REQ-RTO-codegen-511 | An inherited reference auto-dereferences | `codegen_spec_req_rto_511_*` | codegen |
| REQ-RTO-codegen-512 | A global reference auto-dereferences | `codegen_spec_req_rto_512_*` | codegen |

## Out of scope (this document)

- `POINTER TO` and the `ADR()`/`^` pointer model — since implemented; see
  [adr-and-pointer-to.md](adr-and-pointer-to.md).
- `S=` / `R=` extended assignment operators.
- TwinCAT OOP features (methods, properties, interfaces).
- Implicit dereference of `REFERENCE TO` **array elements** and
  `TYPE`-alias-declared reference variables — PR 2's transform keys on a direct
  `VAR ... : REFERENCE TO ...;` declaration (matching the tagging scope of PR 1's
  `ReferenceInitializer`); those two forms keep explicit-`^` access.
