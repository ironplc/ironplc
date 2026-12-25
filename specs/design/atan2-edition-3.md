# Design: ATAN2 as an Edition 3 Standard Function

status: implemented
date: 2026-12-10

## Overview

`ATAN2(IN1, IN2)` is the two-input arc tangent: the angle in radians from the positive X axis to the point (`IN2`, `IN1`), in the range [-pi, pi]. IEC 61131-3 Edition 3 adds it to the numerical functions after `ATAN`. Edition 2 has only `ATAN`, so in an Edition 2 program `ATAN2` is an ordinary name, and a program may declare a function of its own with it. The compiler used to register `ATAN2` as a standard function whatever the dialect, so such a declaration was P4016 under every dialect.

## Design

As an Edition 3 construct, `ATAN2` is a standard function only with a base set of Edition 3, which the `iec61131-3-ed3` and `rusty` profiles select ([ADR-0074](../adrs/0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md), [ADR-0075](../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md)). RuSTy's language is Edition 2 based, but its published manual lists `ATAN2` among its standard functions ([standard library](https://plc-lang.github.io/rusty/print.html)). No other vendor profile selects one. This follows the `_INT` names of the `INT` counters (see [Counter Widths](counter-widths.md)).

The analyzer registers the `ATAN2` signature after the standard functions every dialect has, and before any declaration of the program, so a program's declaration of `ATAN2` is a duplicate exactly when the base set has it. Lowering, codegen and the VM do not change: what a call to `ATAN2` computes is the same whichever base set made it a standard function.

**REQ-AT-parser-001** The `iec61131-3-ed3` and `rusty` profiles select a base set of Edition 3, and no other profile does.

**REQ-AT-analyzer-001** With a base set of Edition 2, `ATAN2` names no standard function: a function a program declares with that name has no problem and is the function a call to `ATAN2` reaches, and a call to `ATAN2` where the program declares none is P4017.

**REQ-AT-analyzer-002** With a base set of Edition 3, `ATAN2` is the standard function of two `ANY_REAL` inputs `IN1` and `IN2` returning `ANY_REAL`, and a function a program declares with that name is P4016.
