# Design: UNION Type Declarations

status: partially implemented
date: 2026-12-14

## Overview

CODESYS and TwinCAT let a type declaration name a `UNION`: a structured type whose members all start at the same place in memory, so they share one storage the size of the largest member. Writing one member and reading another reinterprets the same bytes.

```
TYPE U_Value :
UNION
    i : INT;
    r : REAL;
    b : ARRAY[0..3] OF BYTE;
END_UNION
END_TYPE
```

`UNION` is in neither edition of IEC 61131-3, so it is a vendor extension behind `--allow-union`. TcUnit declares one (`U_ExpectedOrActual`), which is why the [TcUnit support](tcunit-support.md) work needs it.

Parsing and semantic analysis of unions are implemented. Code generation is not: lowering reports a union as not implemented yet (P9999).

## Representation

A union has the same members, member access and declaration rules as a structure. It differs only in where the members are stored. So a union is not a new kind of type declaration: it is a `StructureDeclaration` whose `layout` is `MemberLayout::Overlapping`, where a `STRUCT` is `MemberLayout::Sequential`. The analyzer's `SemanticType::Structure` carries the same `layout`.

Every structure path therefore handles a union without a separate branch: member access, member types, the declaration order of types, duplicate member names, and the use of a union as a variable, a structure member or an array element. Each pattern that reads a structure's fields also names `layout`, so that a new use of the fields cannot silently treat a union as a structure. The places that do differ check it: rendering (`UNION`/`END_UNION`), the storage a type occupies, constant initialization, the description of the type in messages, the MCP `types_all` kind, and lowering.

This replaces the separate `DataTypeDeclarationKind::Union` variant the [TwinCAT dialect design](beckhoff-twincat-dialect.md) sketched. That variant would have repeated the structure handling in every place that matches on a type declaration.

## Syntax and gating

**REQ-UN-parser-001** With `allow_union`, `name : UNION members END_UNION` in a `TYPE` block parses as a `StructureDeclaration` whose `layout` is `MemberLayout::Overlapping`; a `STRUCT` parses with `MemberLayout::Sequential`.

**REQ-UN-parser-002** Without `allow_union`, `UNION` and `END_UNION` are identifiers, so a union declaration is a syntax error (P0002) and a program may name a variable `UNION` or `END_UNION`.

**REQ-UN-parser-003** The `codesys` and `twincat` dialects enable `allow_union`, and no other dialect does.

**REQ-UN-parser-004** With `allow_missing_semicolon`, `END_UNION` ends its declaration without a `;` only when `allow_union` is also on; otherwise an identifier spelled `END_UNION` is not a statement terminator.

**REQ-UN-plc2plc-001** A union renders as `UNION` ... `END_UNION`, and the rendering re-parses to the same declaration.

## Semantic analysis

**REQ-UN-analyzer-001** A union is a type: a variable, a structure member and an array element may each be of a union type, and `u.m` has the type of the member `m`.

**REQ-UN-analyzer-002** A member a union does not declare is P4084, as for a structure.

**REQ-UN-analyzer-003** A union that declares two members with the same name is P2001, as for a structure.

**REQ-UN-analyzer-004** A `CONSTANT` variable of a union type is P4008 unless at least one member has a default or the variable's initializer gives a member a value. The members share one storage, so a value for any one of them is a value for the whole union.

**REQ-UN-analyzer-005** A union occupies the storage of its largest member, not the sum of its members.

## Code generation

Not implemented. [ADR-0073](../adrs/0073-a-union-is-a-type-of-the-lowered-program.md) (proposed) records how a union is lowered and what reading a member means. It lowers a union whose members are all scalars first: each fits in the union's one slot, so its members overlap byte for byte. Members that are strings, arrays or structures need more than one slot, and overlapping them as TwinCAT's `MEMCPY` into a union relies on is a later decision.

**REQ-UN-lowering-001** A declaration whose type is a union, or holds one, is P9999 (not implemented) where it is declared. `check` lowers what a program reaches (ADR-0058), so it reports the same P9999 for a union that a program reaches.

## Not covered

- An anonymous `UNION` in a variable declaration (`v : UNION ... END_UNION;`). TcUnit does not use one.
- Initializing a union from a structure initializer (`u : U := (i := 1)`) beyond the constant check above. Lowering does not reach it until union code generation exists.
