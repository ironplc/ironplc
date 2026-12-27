# Design: Variable-Length Arrays

status: partially implemented
date: 2026-12-25

## Overview

A variable-length array, `ARRAY[*] OF INT`, is the type of a parameter that
takes an array of any bounds. `*` stands for the bounds of one dimension, so
`ARRAY[*, *]` takes any two-dimensional array. The body reads the bounds of
the array it was given with `LOWER_BOUND(a, 1)` and `UPPER_BOUND(a, 1)`.

IEC 61131-3 Edition 3 adds the construct, and
[Beckhoff](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/8825257611.html)
and
[CODESYS](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_datatype_array.html)
document it. Their documentation agrees that:

- it is allowed in the `VAR_IN_OUT` of a function, function block or method;
- it may have any number of dimensions, separated by commas;
- its elements may be of an elementary type, a user-defined type or a function
  block;
- the functions are written `LOWER_BOUND(<variable name>, <dimension number>)`.

The documentation does not give the type the functions return, say whether the
dimension number must be a literal, or say whether a list may mix `*` with
stated bounds. The text of Edition 3 was not checked. A person decided what
IronPLC does for those (see *Decisions*).

This design checks the construct. It does not give it code: passing the bounds
with the reference is tracked by
[issue #1793](https://github.com/ironplc/ironplc/issues/1793).

## Decisions

| Question | Answer |
|---|---|
| Gating | `--allow-variable-length-arrays`, enabled by the `iec61131-3-ed3`, `codesys` and `twincat` dialects. |
| Where it is allowed | A `VAR_IN_OUT` parameter of a function, function block or method, for now. Anywhere else is P4129. |
| Result of `LOWER_BOUND` and `UPPER_BOUND` | `DINT`. |
| Where the two functions are declared | Only under the flag, as `SIZEOF` is under its own. |
| Dimension number | An integer literal that numbers one of the array's dimensions, from 1. Anything else is P4130. |
| A list that mixes `*` and stated bounds | A syntax error: no vendor documents one. |
| Code | None. A program that declares such a parameter compiles when it does not call the function or method. |

## Design

### Gating and grammar

Every array specification accepts `*` in place of its bounds, and a rule
rejects what the flag or the placement does not allow, per
[ADR-0040](../adrs/0040-strategy-for-ungatable-syntax.md).

**REQ-VLA-parser-001** The `iec61131-3-ed3`, `codesys`, `twincat` and `oip` dialects enable `allow_variable_length_arrays`, and no other dialect does.

**REQ-VLA-parser-002** An array specification whose bounds are a list of `*` separated by commas is a variable-length array of one dimension for each `*`.

**REQ-VLA-parser-003** A list of bounds that mixes `*` and a stated range is a syntax error.

**REQ-VLA-plc2plc-001** A variable-length array is written back with one `*` for each dimension.

### Placement

**REQ-VLA-analyzer-001** Without `allow_variable_length_arrays`, a variable-length array is P4128 wherever it is declared.

**REQ-VLA-analyzer-002** With the flag, a variable-length array as the type of a `VAR_IN_OUT` parameter of a function, function block or method has no problem.

**REQ-VLA-analyzer-003** With the flag, a variable-length array anywhere else is P4129: another section, a program, a global, a type declaration, or the target of a reference.

### Type

A variable-length array is a semantic type of its own, not an array type whose
list of bounds is empty. It has no size and no bounds, so each place that asks
an array for them has to say what it does instead.

**REQ-VLA-analyzer-010** A subscript list on a variable-length array has one subscript for each `*` (P4085 otherwise), and no subscript is checked against bounds.

**REQ-VLA-analyzer-011** An element of a variable-length array has the declared element type.

**REQ-VLA-analyzer-012** Assigning to a whole variable-length array is P2037: its bounds are not known to be those of the value.

### Arguments

**REQ-VLA-analyzer-020** A variable-length array parameter takes an array of any bounds that has as many dimensions and the same element type, in a call of a function, a function block instance or a method.

**REQ-VLA-analyzer-021** Any other argument for a variable-length array parameter is P4059.

**REQ-VLA-analyzer-022** The argument may be a variable-length array parameter of the caller, held to the same rule.

### `LOWER_BOUND` and `UPPER_BOUND`

**REQ-VLA-analyzer-030** `LOWER_BOUND` and `UPPER_BOUND` accept a variable-length array, then an integer literal from 1 to the number of its dimensions.

**REQ-VLA-analyzer-031** Any other argument is P4130.

**REQ-VLA-analyzer-032** Without `allow_variable_length_arrays`, neither function is declared: a program may declare its own.

**REQ-VLA-analyzer-033** Both return `DINT`.

### Lowering

The body of a function or method that takes a variable-length array has no
lowered form yet, so lowering leaves the body out and reports the calls
(P9999). A library can declare such a method on a block that a program uses,
and the program compiles as long as it does not call the method. A function
block holds its `VAR_IN_OUT` in its instance, so declaring an instance of a
block that takes one is reported.

**REQ-VLA-lowering-001** A program that calls no function or method that takes a variable-length array lowers whole, with no body for those it does not call.

**REQ-VLA-lowering-002** A call of a function or method that takes a variable-length array is P9999 at the statement that makes it.
