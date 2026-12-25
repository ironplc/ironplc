# Design: Counter Widths

status: implemented
date: 2026-10-09

## Overview

The standard counters `CTU`, `CTD` and `CTUD` (IEC 61131-3 Section 2.5.2.3.3) have a variant for each integer type of their `PV` and `CV`: `CTU_INT`, `CTU_DINT`, `CTU_UDINT`, `CTU_LINT` and `CTU_ULINT`, and the same for `CTD` and `CTUD`. Each variant counts in its own type. The compiler used to send every variant of a counter to one VM intrinsic that read and wrote `PV` and `CV` as signed 32-bit integers, so a `CTD_LINT` loaded with 5,000,000,000 held 705,032,704 and a `CTU_UDINT` read a preset of 3,000,000,000 as negative ([#2054](https://github.com/ironplc/ironplc/issues/2054)).

## Design

**VM.** Each width a counter counts in has its own `FB_CALL` type id (see `bytecode-instruction-set.md`):

| Counts in | `CTU` | `CTD` | `CTUD` |
|---|---|---|---|
| signed 16-bit (`CTU`, `_INT`) | `0x002C` | `0x002D` | `0x002E` |
| signed 32-bit (`_DINT`) | `0x0020` | `0x0021` | `0x0022` |
| unsigned 32-bit (`_UDINT`) | `0x0023` | `0x0024` | `0x0025` |
| signed 64-bit (`_LINT`) | `0x0026` | `0x0027` | `0x0028` |
| unsigned 64-bit (`_ULINT`) | `0x0029` | `0x002A` | `0x002B` |
| unsigned 16-bit (`WORD`) | `0x0050` | `0x0051` | `0x0052` |

One implementation of each counter is generic over the integer it counts in, so the widths cannot diverge. `PV` and `CV` are read and written at that width, and counting saturates at the type's bounds, as the standard counts only while `CV` is below the type's maximum or above its minimum. The `BOOL` fields are unchanged.

IEC 61131-3 names no counter that counts in `WORD`. Beckhoff's `Tc2_Standard` declares its `CTU`, `CTD` and `CTUD` with a `PV` and a `CV` of `WORD` ([tc2-standard.md](library-interfaces/tc2-standard.md)), so the `WORD` width exists for a library definition's counters ([base-sets-and-library-definitions.md](base-sets-and-library-definitions.md)); no name of the analyzer's tables counts in it. Its ids follow the bistables' and edge detectors', since the counters' range has no three free ids.

The `INT` counters were the last to get a width of their own, so their ids follow the `_ULINT` ids. Until then they counted in 32 bits, so `CV` went past the bounds of `INT` and wrapped when it was stored in an `INT`: a `CTD` loaded with -32768 and counted down gave 32767 ([#2332](https://github.com/ironplc/ironplc/issues/2332)).

**Codegen.** A standard counter instance is dispatched to the type id of its width. Each field of a standard function block instance is stored and read at the operation type of its declared type, as a user-defined block's is, rather than at the default slot type: a `CTU_LINT`'s `PV` is stored as the `LINT` the analyzer converted its input to (REQ-IC-analyzer-046).

**REQ-CW-vm-001** The width a counter counts in follows from its type id: the `_INT` ids count in a signed 16-bit integer, and the `_DINT`, `_UDINT`, `_LINT` and `_ULINT` ids in a signed 32-bit, an unsigned 32-bit, a signed 64-bit and an unsigned 64-bit integer.

**REQ-CW-vm-002** A counter reads `PV` and writes `CV` at its own width: a `CTU_LINT` at the largest `DINT` counts past it, a `CTU_UDINT` with a preset of 3,000,000,000 and a `CV` of 0 sets `Q` to `FALSE`, and a `CTUD_ULINT` loaded with the largest `ULINT` holds it.

**REQ-CW-vm-003** Counting saturates at the bounds of the counter's type: a `CTU_UDINT` at the largest `UDINT` stays there, and a `CTD_ULINT` at 0 stays at 0 with `Q` `TRUE`.

A counter writes `CV` as a store of the value writes a slot: a signed count sign-extended and an unsigned one zero-extended. A value read from a 32-bit signed slot widens to 64 bits as it is, so a `CTD` counted below zero, stored in an `LINT`, used to read as 4294967295 rather than -1.

**REQ-CW-vm-004** A counter writes `CV` extended by the signedness of its width: a `CTD` counted down from 0 holds -1 in all 64 bits of its field, and a `CTU_UDINT` at the largest `UDINT` holds it with the upper 32 bits zero.

**REQ-CW-vm-005** A counter of `INT` reads `PV` and writes `CV` as a signed 16-bit integer and saturates at the bounds of `INT`: a `CTU` at 32767 stays there on a rising edge with `Q` `TRUE` for a preset of 32767, a `CTD` at -32768 stays there, a `CTUD` stays at each bound, and a `CTD` loaded with a preset of -32768 holds it.

**REQ-CW-vm-006** A counter of `WORD` reads `PV` and writes `CV` as an unsigned 16-bit integer and saturates at the bounds of `WORD`: a `CTU` at 65535 stays there on a rising edge with `Q` `TRUE` for a preset of 65535, a `CTU` with a preset of 50,000 and a `CV` of 40,000 sets `Q` to `FALSE`, a `CTD` at 0 stays there with `Q` `TRUE`, and a `CTUD` loaded with 65535 holds it with the upper bits zero.

**REQ-CW-codegen-001** A counter of each width keeps the values of its type end to end: a `CTD_LINT` and a `CTUD_LINT` loaded with 5,000,000,000 hold it in `CV`, read as a field and as an output; a `CTU_UDINT` with a preset of 3,000,000,000 keeps `Q` `FALSE`; a `CTD_UDINT` counting down from 0 stays at 0; and a `CTD_ULINT` loaded with 10,000,000,000,000,000,000 holds it.

**REQ-CW-codegen-002** A counter of `INT` keeps `CV` within the bounds of `INT` end to end: a `CTD` loaded with -32768 and counted down holds -32768, read as an output into an `INT` and as a field into a `DINT`, and `CV < -32768` is `FALSE`; a `CTU` after 40,000 rising edges holds 32767, and `CV > 32767` is `FALSE`.

**REQ-CW-codegen-004** A counter of `WORD` width is dispatched to the `WORD` type ids: `0x0050`, `0x0051` and `0x0052` for `CTU`, `CTD` and `CTUD`.

## Names of the `INT` counters

IEC 61131-3 Edition 2 names the counters that count in `INT` only `CTU`, `CTD` and `CTUD`. Edition 3 also names them `CTU_INT`, `CTD_INT` and `CTUD_INT`. As an Edition 3 construct, those names are accepted only with a base set of Edition 3, which the `iec61131-3-ed3` and `rusty` profiles select ([ADR-0074](../adrs/0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md), [ADR-0075](../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md)). RuSTy's language is Edition 2 based, but its published manual lists these names among its standard functions ([standard library](https://plc-lang.github.io/rusty/print.html)). No other vendor profile selects one.

A name is the counter it names, not a counter of its own: `CTU_INT` records the identity `CTU` records, so it runs on the same VM block as `CTU`, counts in 16 bits and saturates at the bounds of `INT`. The analyzer registers the names before any declaration, so the standard block is the one a name resolves to.

With a base set of Edition 2 the names are ordinary identifiers, so an Edition 2 program may declare a function block of its own named `CTU_INT`. With one of Edition 3, such a declaration is reported as one named like any other standard function block is.

**REQ-CW-parser-001** The `iec61131-3-ed3` and `rusty` profiles select a base set of Edition 3, and no other profile does.

**REQ-CW-analyzer-001** With a base set of Edition 3, `CTU_INT`, `CTD_INT` and `CTUD_INT` are the standard function blocks `CTU`, `CTD` and `CTUD`: the type environment records for each the identity of the counter it names, counting in `INT`, and a program that declares and calls them has no problem.

**REQ-CW-analyzer-002** With a base set of Edition 2, `CTU_INT`, `CTD_INT` and `CTUD_INT` name no standard function block: a variable declared with one is P2008, and a function block a program declares with one of these names is a user-defined block.

**REQ-CW-analyzer-003** With a base set of Edition 3, a function block a program declares named `CTU_INT`, `CTD_INT` or `CTUD_INT` is P4013 and P4015, as one named like any other standard function block is.

**REQ-CW-codegen-003** With a base set of Edition 3, `CTU_INT`, `CTD_INT` and `CTUD_INT` compute what `CTU`, `CTD` and `CTUD` compute: after the same calls they leave the same `CV`, `Q`, `QU` and `QD`.
