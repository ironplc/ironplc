# BIT Is an Elementary Type with Debug Tag 28

status: accepted
date: 2026-12-14

## Context and Problem Statement

CODESYS and Beckhoff TwinCAT have a `BIT` data type: a one-bit Boolean for the
members of a structure and the variables of a function block (see
[The BIT Data Type](../design/bit-data-type.md)). It was decided that `BIT` is a
type of its own, not an alias of `BOOL`: a `BOOL` value is not a `BIT` value.

A type's identity is its `TypeId` ([ADR-0055](0055-concrete-type-ids-numbered-by-debug-tag.md)).
An elementary type's id is its debug tag (`iec_type_tag`, ADR-0019), and
ADR-0055 leaves ids 25 to 255 unallocated, so that no id is mistaken for an
aggregate tag (25 to 27) or for `OTHER` (255). `BIT` is not among the tags.

What id does `BIT` get?

## Decision Drivers

* `BIT` must be a type distinct from `BOOL`.
* A debugger should be able to show a `BIT` variable as a Boolean.
* The container format should not change incompatibly.

## Considered Options

* A new debug tag, `BIT` = 28, which is also its id
* An id allocated from 256 up, as a predeclared type that is not elementary

## Decision Outcome

Chosen option: "A new debug tag, `BIT` = 28", because it keeps one numbering
for every elementary type across the analyzer, codegen and the debugger, and
lets a debugger render a `BIT` as a Boolean.

* `iec_type_tag::BIT` is 28. A slot tagged 28 holds the value as a slot tagged
  `BOOL` (0) does.
* `BIT`'s `TypeId` is 28. Ids 29 to 255 stay unallocated.
* New tag values are additive (see
  [Bytecode Container Format](../design/bytecode-container-format.md)): a
  reader that does not know tag 28 renders it as it renders `OTHER`, so the
  format version does not change.

### Consequences

* Good, because `BIT` is distinct from `BOOL` by id, as every other elementary
  type is.
* Good, because a debugger that knows tag 28 renders `TRUE` or `FALSE`.
* Bad, because tags are no longer contiguous: the elementary tags are 0 to 24
  and 28. Code that asks whether an id is elementary must not test `<= LDT`.
* Neutral, because a reader that predates tag 28 shows a `BIT` as `OTHER`.

### Confirmation

* `analyzer/src/type_id.rs` tests: every elementary type, `BIT` included, has a
  distinct id that is a debug tag.
* `container/src/debug_format` tests: tag 28 renders as `TRUE` or `FALSE`.

## Pros and Cons of the Options

### A new debug tag, `BIT` = 28 (chosen)

* Good, because no special case for one elementary type in the analyzer's
  numbering.
* Bad, because it changes ADR-0055's reserved range.

### An id allocated from 256 up

* Good, because neither ADR-0055 nor the container changes.
* Bad, because codegen derives a variable's debug tag from its type's id, so a
  `BIT` would be tagged `OTHER` and a debugger could not show its value.
* Bad, because every check that asks whether a type is elementary would need a
  case for `BIT`.

## More Information

* ADR-0019: Type Encoding in Debug Variable Names
* ADR-0055: Concrete Type IDs Numbered by the Debug Type Tag
