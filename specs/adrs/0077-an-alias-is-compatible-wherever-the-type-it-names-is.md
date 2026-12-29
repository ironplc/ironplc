# An Alias Is Compatible Wherever the Type It Names Is

status: accepted
date: 2026-12-24

## Context and Problem Statement

A simple derived type gives an existing type another name, possibly with
another initial value: `TYPE MyInt : INT; END_TYPE`. An assignment and an
input of a function block or method call checked a value against the type the
alias names. A function argument and a function result were checked against
the alias's own name instead:

| With `m : MyInt` and `i : INT` | Before |
|---|---|
| `m := i` | accepted |
| `inst(N := i)`, `N : MyInt` of a function block | accepted |
| `F(N := i)`, `N : MyInt` of a function | P4026 |
| `F(N := 5)` | P4026 |
| `m := G()`, `G` returning `INT` | P4027 |

No record decided the difference. ADR-0029 kept exact matching for
"user-defined type mismatches" without saying whether an alias is one. In the
library TcUnit, `TEST('name')` passes a string literal to an input of type
`T_MaxString`, an alias of `STRING(255)`, so every such call was rejected.

Is an alias the type it names, or a type a value must be converted to?

## Decision Drivers

* **IEC 61131-3.** The second edition (2003, 2.3.3.3) lets a variable of a
  derived type be used anywhere a variable of its parent type can be. No rule
  was found for the other direction, a value of the parent type where the
  derived type is required. The third edition's wording was not checked.
* **Real targets** ([ADR-0036](0036-no-ironplc-dialect.md)). Beckhoff and
  CODESYS both document an alias as an alternative name for a type. Neither
  page shows an `INT` passed for an alias of `INT`.
* **One relation.** A value accepted in an assignment and rejected as an
  argument of the same type is a puzzle.

## Considered Options

* **A** — An alias is compatible wherever its type is, in every dialect.
* **B** — The same, in the vendor dialects only.
* **C** — An alias is a distinct type in every position.

## Decision Outcome

Chosen option: **A**, by the maintainer on 2026-12-24.

* A value is judged against an alias as against the type the alias names, in
  an assignment, an input of a function, function block or method, and a
  function result, in every dialect. The implicit conversions of ADR-0028,
  ADR-0029, ADR-0031 and ADR-0067 apply through it.
* The aliases of one type are compatible with each other, and so is an alias
  of an alias.
* An enumeration and its aliases are one enumeration. Two enumerations
  declared separately stay different types.
* An alias keeps its own identity and name
  ([ADR-0055](0055-concrete-type-ids-numbered-by-debug-tag.md)): this decides
  compatibility, not what a diagnostic or a debugger shows.

### Consequences

* Good, because every position that stores a value gives the same answer.
* Good, because a program that uses aliases as TwinCAT libraries do compiles.
* Good, because no flag is needed.
* Neutral, because programs that reported P4026 or P4027 only for an alias now
  compile. No program that compiled is rejected.
* Bad, because an alias cannot keep two quantities of one type apart.

### Confirmation

REQ-IC-analyzer-138, REQ-IC-analyzer-139, REQ-IC-analyzer-140 and
REQ-IC-codegen-028 in
[implicit-conversions.md](../design/implicit-conversions.md).

## Pros and Cons of the Options

### B — Vendor dialects only

* Bad, because the IEC dialects would keep accepting `m := i` and rejecting
  `F(i)`, which no rule found in the standard supports.
* Bad, because it needs a flag for a difference no target is known to have.

### C — A distinct type in every position

* Good, because an alias could separate quantities of one type.
* Bad, because it rejects working programs, including `x := 42` on an alias
  of `BYTE`.
* Bad, because it contradicts how both vendors describe an alias.
