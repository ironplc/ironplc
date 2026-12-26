# Design: The BIT Data Type

status: partially implemented
date: 2026-12-14

## Overview

`BIT` is a CODESYS and Beckhoff TwinCAT 3 data type: a Boolean that takes one
bit of memory. Its documented properties, from the vendors' public
documentation as reported by search results (the vendor hosts were not
reachable when this was written):

- It is valid only for the members of a structure and the variables of a
  function block (CODESYS, Beckhoff and ABB's CODESYS-based documentation
  agree).
- Beckhoff documents pointers and references to `BIT`, and arrays of `BIT`, as
  invalid.
- `BIT` members declared one after another are packed into bytes, and access
  to them is slower than to `BOOL`.

TcUnit 1.3.1 uses `BIT` as a union member (`U_ExpectedOrActual`), takes `ADR`
of that member inside `{warning disable C0355}`, initializes a function block's
`BIT` variable with `:= 1`, and passes a `BIT` to an `ANY` input. These are
the constructs TwinCAT accepts that this design has to accept too.

What the vendor documentation does not settle was decided by a person, and is
recorded as decided (see *Decisions*).

## Decisions

| Question | Answer |
|---|---|
| Where `BIT` is allowed | The type of a structure member, of a union member, and of a function block's variable. Anywhere else is P2050. |
| How `BIT` combines with `BOOL` | `BIT` is a type of its own. A `BOOL` value is not a `BIT` value nor the reverse; `TRUE` and `FALSE` are both. |
| Integer literals | As for `BOOL`: `0` and `1` are `FALSE` and `TRUE` where a `BIT` is stored ([ADR-0086](../adrs/0086-integer-literals-0-and-1-are-boolean-data-where-a-bool-is-stored.md)). |
| `ADR` and `SIZEOF` of a `BIT` | Accepted. |
| Generic types | `BIT` matches `ANY` and no other generic type. |
| Packing | Not yet. A `BIT` is stored as a `BOOL`; packing is a follow-up. |
| Type identity | `BIT` is an elementary type with debug tag 28 ([ADR-0072](../adrs/0072-bit-is-an-elementary-type-with-debug-tag-28.md)). |
| Gating | `--allow-bit-type`, enabled by the `codesys` and `twincat` dialects. `BIT` is a keyword only under the flag. |

## Design

### Gating

`BIT` is not a reserved word of IEC 61131-3, so a program may name a type or a
variable `BIT`. The word is a keyword only under the flag, as `LTIME` is a
keyword only under `--allow-long-time-types`.

**REQ-BIT-parser-001** The `codesys` and `twincat` dialects enable `allow_bit_type`, and no other dialect does.

**REQ-BIT-parser-002** Without `allow_bit_type`, `BIT` is an identifier: a variable or a type may be named `BIT`.

**REQ-BIT-parser-003** With `allow_bit_type`, `BIT` is an elementary type name wherever an elementary type name may be written.

### Type

**REQ-BIT-analyzer-001** With `allow_bit_type`, `BIT` is an elementary type whose type id is debug tag 28, distinct from `BOOL`'s, and whose representation is `BOOL`'s.

**REQ-BIT-analyzer-002** Without `allow_bit_type`, `BIT` names no type, and a type a program declares named `BIT` has no problem.

**REQ-BIT-analyzer-003** Assigning a `BOOL` value to a `BIT`, or a `BIT` value to a `BOOL`, is P4035; assigning a `BIT` value to a `BIT` has no problem.

**REQ-BIT-analyzer-004** Assigning `TRUE` or `FALSE` to a `BIT` has no problem.

**REQ-BIT-analyzer-014** An integer literal stored in a `BIT` is judged as one stored in a `BOOL` (REQ-ETR-analyzer-019 to 022): `b := 1`, a function block input `p := 1` and the initial value `1` have no problem, `b := 2` is P2053, and `b := INT#1`, `b := -1` and `b := NOT 1` are P4035.

**REQ-BIT-analyzer-005** A `BIT` operand of a Boolean operator (`AND`, `OR`, `XOR`, `NOT`) or the condition of an `IF` is a problem, as an operand of any other type that is not `BOOL` or a bit string is; comparing two `BIT` values for equality has no problem.

**REQ-BIT-analyzer-006** A `BIT` value is accepted where `ANY` is expected, and not where `ANY_BIT`, `ANY_ELEMENTARY` or any other generic type is.

### Placement

**REQ-BIT-analyzer-010** With `allow_bit_type`, `BIT` as the whole type of a structure member, a union member or a variable a function block declares has no problem.

**REQ-BIT-analyzer-011** With `allow_bit_type`, `BIT` named anywhere else is P2050: the variables of a program, a function or a method, a global variable, a function's return type, a type alias, the element type of an array, and the target type of `POINTER TO`, `REFERENCE TO` or `REF_TO`.

**REQ-BIT-analyzer-012** `ADR` and `SIZEOF` of a `BIT` variable have no problem.

**REQ-BIT-analyzer-013** A `BIT` written once is reported once: a named reference type `TYPE RB : REFERENCE TO BIT` reports P2050 at its `BIT` once, however many variables are declared with `RB`.

### Storage

A `BIT` is lowered as a `BOOL`: the lowered program's type of a `BIT` is
`TypeKind::Bool`, so every backend stores, reads and writes it as one. Two
consequences remain until packing is implemented: `SIZEOF` of a structure with
several `BIT` members is larger than in TwinCAT, and the debug section tags a
`BIT` variable `BOOL` (0), because the lowered program does not record that a
type is a `BIT`. Debug tag 28 is reserved and decoded for when it does.

**REQ-BIT-container-001** A slot with debug tag 28 decodes and renders as a Boolean, as a slot with tag 0 does.

**REQ-BIT-codegen-001** A `BIT` structure member and a function block's `BIT` variable keep the value written to them, and read back as `TRUE` or `FALSE`.

## Not yet implemented

- Packing consecutive `BIT` members into bytes, and the debug section tagging a
  `BIT` variable 28. Tracked by
  [#2832](https://github.com/ironplc/ironplc/issues/2832).
