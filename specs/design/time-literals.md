# Design: Time Literals

## Overview

This design specifies the syntax and parsing semantics of IEC 61131-3 duration literals (time literals) in IronPLC. Duration literals denote intervals of time and may be assigned to `TIME` (Edition 2, 32-bit) or `LTIME` (Edition 3, 64-bit) variables.

The design builds on:

- **[ADR-0021: TIME as 32-bit and LTIME as 64-bit with Millisecond Precision](../adrs/0021-time-32bit-ltime-64bit.md)** — storage width and unit
- **[ADR-0022: IEC 61131-3:2013 Compiler Flag for LTIME and Future Features](../adrs/0022-edition-3-compiler-flag.md)** — the Edition 3 gate; see its amendment for the flag that was built

## Design Goals

1. **Standard conformance** — IEC 61131-3 is a case-insensitive language for keywords and literal markers; time literals must accept every case combination.
2. **Edition coverage** — a single grammar spans Edition 2 (`T#` / `TIME#`) and Edition 3 (adds `LTIME#`); Edition 3 constructs are gated by the existing compiler flag.
3. **Testability** — every syntactic claim is a numbered requirement that a parser test can cite by ID.
4. **Narrow scope for precision** — the unit a type stores belongs to ADR-0021; this document only requires that the parser preserve the input value without loss, and that no literal is cut to fit its type (REQ-TL-030).

## Scope

**In scope:** The grammar of duration literals: prefixes (`T`, `TIME`, `LTIME`), unit suffixes (`d`, `h`, `m`, `s`, `ms`, and the Edition 3 `us` and `ns`), compound forms, the underscore visual separator, and the optional leading sign. Case-insensitive parsing for all tokens in the duration literal.

**Out of scope:**

- Sub-millisecond precision handling (owned by ADR-0021)
- Timer function blocks (TON, TOF, TP)
- Date, time-of-day, and date-and-time literals (separate grammar productions)
- Build-time enforcement of the REQ-TL → test link (see Future Work)

---

## 1. Grammar

A duration literal has the form:

```
duration   = prefix '#' ['-'] interval
prefix     = 'T' | 'TIME' | 'LTIME'                    (case-insensitive)
interval   = scalar | compound
scalar     = fixed_point unit
compound   = integer unit ['_'] { integer unit ['_'] } [fixed_point trailing_unit]
unit       = 'd' | 'h' | 'm' | 's' | 'ms' | 'us' | 'ns'  (case-insensitive)
```

Units in a compound interval appear in strictly descending magnitude order.

## 2. Prefix

**REQ-TL-001** A duration literal begins with one of the prefixes `T`, `TIME`, or `LTIME`, followed by `#`.

**REQ-TL-002** The prefix is recognized case-insensitively. `T#`, `t#`, `TIME#`, `time#`, `Time#` are equivalent; likewise every case variant of `LTIME#`.

**REQ-TL-003** The `LTIME` prefix is only accepted when
`CompilerOptions::allow_long_time_types` is `true` (set directly, or by the
`iec61131-3-ed3`, `codesys` or `twincat` dialect preset). When the flag is
`false`, `xform_demote_keywords` demotes `LTIME` to an ordinary identifier
before parsing, so `LTIME#5s` fails with `P0002 Syntax error` at the `#` rather
than with a message naming the edition — the accepted cost of demotion under
[ADR-0040](../adrs/0040-dialect-violations-diagnosed-in-policy-phase.md) rule 3,
which applies because `LTIME` is a legal variable name in Edition 2. The Edition
3 gate itself is [ADR-0022](../adrs/0022-edition-3-compiler-flag.md).

## 3. Unit Suffixes

**REQ-TL-010** The complete set of supported unit suffixes is exactly `d` (days), `h` (hours), `m` (minutes), `s` (seconds), `ms` (milliseconds), `us` (microseconds) and `ns` (nanoseconds). Any other unit name, such as `ps` or `w`, is a parse error (P0002) whatever the options.

**REQ-TL-013** `us` and `ns` are IEC 61131-3 Edition 3 units; Edition 2 has only `d` to `ms`. They are accepted only when `CompilerOptions::allow_sub_millisecond_units` is `true` (set directly, or by the `iec61131-3-ed3`, `codesys` or `twincat` dialect preset). Otherwise the token rule `rule_token_no_sub_millisecond_unit` reports each such unit as P0013, naming the flag ([ADR-0040](../adrs/0040-dialect-violations-diagnosed-in-policy-phase.md)); the grammar itself accepts them in every configuration. Both `T#`/`TIME#` and `LTIME#` literals may use them.

**REQ-TL-014** A `us` or `ns` part contributes its exact value to the `DurationLiteral` (REQ-TL-030): `LTIME#1000D15H23M12S34MS2US44NS` holds 2 µs and 44 ns beyond its milliseconds. A fraction of a nanosecond (`T#1.5ns`) is truncated by the parser, the one place a literal loses part of its value: no type counts finer than a nanosecond. An `LTIME` stores such a literal exactly ([ADR-0087](../adrs/0087-ltime-counts-nanoseconds-and-its-sign-is-a-behavior-policy.md)); a `TIME` stores it only when its value is whole milliseconds, and reports any other as P2052 (REQ-TL-030).

**REQ-TL-011** Unit suffixes are recognized case-insensitively. Every case variant of a unit is accepted and produces the same `DurationLiteral`. For example, `T#5S`, `T#5s`, `T#500Ms`, `T#500MS`, `T#500mS`, and `T#500ms` are all valid; `T#1H30M30S` equals `T#1h30m30s`.

**REQ-TL-012** When scanning an interval, `ms` is matched before `m` so that a token like `100ms` is not misread as minutes followed by a stray unit.

## 4. Interval Forms

**REQ-TL-020** An interval may be a single scalar: an integer or fixed-point number followed by a unit (e.g., `T#1.5s`, `T#500ms`, `T#2D`).

**REQ-TL-021** An interval may be a compound sequence of parts whose units appear in strictly descending magnitude order (`d` > `h` > `m` > `s` > `ms` > `us` > `ns`). All leading parts are integers; the trailing part may be fixed-point. Example: `T#1d2h30m15s500ms`.

**REQ-TL-022** A compound interval may include `_` between adjacent parts as a visual separator. The separator is optional and has no semantic effect. Example: `T#1d_2h_30m` equals `T#1d2h30m`.

**REQ-TL-023** An optional `-` sign between `#` and the first part negates the interval. Example: `T#-5s` represents negative five seconds.

## 5. Precision and Storage

**REQ-TL-030** The parser preserves the full literal value in a `DurationLiteral` without precision loss. Nothing truncates it afterwards: a literal whose value is not a whole number of the unit its type stores (`T#1.5ms` in a `TIME`, which counts milliseconds) is reported by the analyzer as P2052 (`rule_temporal_literal_range`), and `TemporalStorage::of` (`compiler/dsl/src/temporal_storage.rs`) says what each type stores: whole milliseconds for a `TIME` ([ADR-0021](../adrs/0021-time-32bit-ltime-64bit.md)) and nanoseconds for an `LTIME` ([ADR-0087](../adrs/0087-ltime-counts-nanoseconds-and-its-sign-is-a-behavior-policy.md)).

## 6. Edition Coverage

| Edition | Prefixes available | Notes |
|---------|-------------------|-------|
| IEC 61131-3 Edition 2 (1993) | `T#`, `TIME#` | REQ-TL-001 through REQ-TL-002 and REQ-TL-010 through REQ-TL-023 apply; `us` and `ns` are P0013 (REQ-TL-013) |
| IEC 61131-3 Edition 3 (2013) | `T#`, `TIME#`, `LTIME#` | All REQs apply; REQ-TL-003 requires `allow_long_time_types` to enable `LTIME#`, and REQ-TL-013 `allow_sub_millisecond_units` to enable `us` and `ns` |

Unit suffix case-insensitivity (REQ-TL-011) applies in both editions.

## 7. Test Mapping

Parser tests link to requirements via the existing `{area}_spec_req_{id}_{description}` naming convention (see [spec-conformance-testing.md](spec-conformance-testing.md)). Tests live in `compiler/parser/src/tests/`.

| Requirement | Test function |
|---|---|
| REQ-TL-002 | `duration_spec_req_tl_002_prefix_case_insensitive` |
| REQ-TL-010 | `duration_spec_req_tl_010_unsupported_unit_rejected` |
| REQ-TL-013 | `duration_spec_req_tl_013_sub_millisecond_unit_when_flag_off_then_p0013`, and the tests in `compiler/parser/src/rule_token_no_sub_millisecond_unit.rs` |
| REQ-TL-014 | `duration_spec_req_tl_014_sub_millisecond_unit_when_flag_on_then_exact`, `end_to_end_when_sub_millisecond_units_then_value_exact` (`compiler/codegen/tests/it/`) |
| REQ-TL-011 | `duration_spec_req_tl_011_unit_suffix_uppercase_accepted` |
| REQ-TL-011 | `duration_spec_req_tl_011_unit_suffix_mixed_case_accepted` |
| REQ-TL-012 | `duration_spec_req_tl_012_ms_matched_before_m` |
| REQ-TL-021 | `duration_spec_req_tl_021_compound_interval`, `parse_when_compound_duration_then_sum_of_parts`, `parse_when_compound_duration_malformed_then_error` |
| REQ-TL-022 | `duration_spec_req_tl_022_compound_with_underscore` |
| REQ-TL-023 | `duration_spec_req_tl_023_negative_duration` |

REQ-TL-001 and REQ-TL-020 are covered by existing parser tests for basic duration literals and fixed-point durations (e.g., `parse_program_when_fixed_point_duration_then_ok` in `compiler/parser/src/tests/`). REQ-TL-003 is covered by the keyword-demotion tests in `compiler/parser/src/xform_demote_keywords.rs`, which gate `LTIME` on `allow_long_time_types` per [ADR-0022](../adrs/0022-edition-3-compiler-flag.md). REQ-TL-030 is an invariant verified in codegen and DSL tests rather than parser tests.

## 8. Implementation

The duration literal grammar lives in `compiler/parser/src/parser.rs`, section marked `// B.1.2.3.1 Duration`. Duration units and the `T`/`D` prefixes are identifier tokens, matched by the general helper rule `contextual_keyword`, which compares the identifier text case-insensitively (REQ-TL-011):

```rust
rule contextual_keyword(val: &'static str) -> &'input Token = token:[t] {?
  if token.token_type == TokenType::Identifier && token.text.eq_ignore_ascii_case(val) {
    return Ok(token)
  }
  Err(val)
}
```

The prefix productions `T` / `t` / `D` / `d` are therefore a single `contextual_keyword("T")` and `contextual_keyword("D")`.

An interval is one rule, `interval()`: one or more `number unit` parts with an optional `_` between them. `combine_interval_parts` checks the order of the units (strictly descending, which also rules out a repeated unit) and that only the last part is fractional; a violation fails the literal with a syntax error.

The lexer alone cannot deliver those parts: an identifier may contain digits and `_`, so `T#1m30s` lexes as `1` and the identifier `m30s`. The token transform `xform_split_duration_units` runs before parsing and, inside a duration literal only (a `T`, `TIME` or `LTIME` prefix, `#`, an optional `-`, then the adjacent tokens), splits such an identifier into its letter, digit and `_` runs, and joins `1`, `.`, `5` back into the fixed-point `1.5` when a fractional part follows a unit (`T#1m1.5s`).

The same module's `duration_intervals` returns the interval tokens of each duration literal in the split stream. `rule_token_no_sub_millisecond_unit` reads the units from it (REQ-TL-013), so an identifier `us` outside a duration literal is never reported.

## 9. Future Work

- **Build-time REQ-TL enforcement.** The `#[spec_test(REQ_XX_NNN)]` macro infrastructure in `compiler/container/build.rs` currently scans only `bytecode-container-format.md` and `bytecode-instruction-set.md`. Extending it (or adding analogous machinery to `compiler/parser/`) to scan `time-literals.md` would turn the Test Mapping table into a compile-time check. Today humans verify the mapping by reading this document.
