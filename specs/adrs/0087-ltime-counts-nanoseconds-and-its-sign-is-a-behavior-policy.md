# LTIME Counts Nanoseconds, and Its Sign Is a Behavior Policy

status: accepted
date: 2026-12-26

## Context and Problem Statement

[ADR-0021](0021-time-32bit-ltime-64bit.md) stores `LTIME` as a signed 64-bit
count of milliseconds, the unit `TIME` counts, so that widening a `TIME` to
an `LTIME` needs no conversion. That made IronPLC's `LTIME` match no runtime:

| Target | `LTIME` |
|---|---|
| IEC 61131-3 Edition 3 | signed 64-bit, nanoseconds |
| Siemens S7-1200/1500 | signed 64-bit, nanoseconds |
| TwinCAT 3 | unsigned 64-bit, nanoseconds |
| CODESYS | assumed as TwinCAT, on which TwinCAT 3 is built |
| RuSTy | assumed as CODESYS |

The TwinCAT row is observed: TcUnit 1.3.1, which TwinCAT compiles, writes
`LTIME#213503D23H34M33S709MS551US615NS`, which is 2^64 − 1 ns, and expects it
printed back with its microseconds and nanoseconds. Under ADR-0021 that
literal is cut to its milliseconds. The IEC and Siemens rows are from the
maintainer's knowledge of those documents; they were not re-read for this
record.

[ADR-0036](0036-no-ironplc-dialect.md) treats behavior that matches no real
target as a defect, not as a dialect to keep, and
[ADR-0049](0049-behavior-policies-selected-at-compile-time.md) rule 7 lets a
property of a type that the standard leaves to the implementer be a behavior
policy that analysis applies.

## Decision Drivers

* **What the program writes is what it gets.** A literal or a value must not
  lose part of itself to a unit no target uses.
* **Match a real target** (ADR-0036, ADR-0049 rule 5).
* **The container means the same on every VM** (ADR-0049 rule 3): a VM holds
  no policy state.

## Considered Options

* **A — `LTIME` counts nanoseconds; its sign is a policy:** `signed-ns` by
  default, `unsigned-ns` for TwinCAT, CODESYS and RuSTy.
* **B — keep milliseconds as an alternative** next to the two nanosecond
  ones, as the default of the IEC profiles.
* **C — `LTIME` counts signed nanoseconds everywhere**, with no policy.

## Decision Outcome

Chosen option: **A**, decided by the maintainer in
[#2992](https://github.com/ironplc/ironplc/issues/2992).

1. **`LTIME` counts nanoseconds** under every profile.
   `TemporalStorage::of` (`compiler/dsl/src/temporal_storage.rs`) is the one
   place that says so; `TIME` still counts milliseconds.
2. **The behavior policy `policy_ltime_storage`** (`--policy-ltime-storage`)
   selects whether the 64-bit count is signed:
   * `signed-ns`, the default, and the `iec61131-3-ed2` and `iec61131-3-ed3`
     profiles: about ±292 years.
   * `unsigned-ns`, the `twincat`, `codesys` and `rusty` profiles: 0 to
     2^64 − 1 ns, about 584 years. RuSTy seems to aim to support CODESYS, so
     the `rusty` profile follows CODESYS; this is a guess, not a documented or
     observed behavior, and is the maintainer's departure from ADR-0049
     rule 5.
3. **Analysis applies it** (ADR-0049 rule 7): the range a literal is checked
   against, the count an initial value is stored as, and the signedness of the
   lowered type all follow the selection. The lowered type of a time or date
   records its signedness, so comparison, division and conversion of an
   unsigned `LTIME` are unsigned.
4. **A `TIME` widened to an `LTIME` is scaled** by 10^6. Lowering divides
   an `LTIME` converted to a `TIME` by the same factor, rounding toward
   zero, though no conversion IronPLC accepts narrows one today (an
   implicit narrowing is P4022).
5. **The container needs no record of the selection.** Each debug variable's
   type tag says how to read its count: `LTIME` (18) is now a signed count of
   nanoseconds, and `LTIME_UNSIGNED` (29) an unsigned one. `__SYSTEM_UP_LTIME`
   counts nanoseconds under both alternatives, so the VM writes it the same
   way whatever was selected.

### Consequences

* Good, because TcUnit's `LTIME` values are exact under the `twincat` profile.
* Good, because the IEC profiles match the standard's unit.
* Bad, because a program's `LTIME` values, and the results of `LTIME_TO_LINT`
  and the like, change from milliseconds to nanoseconds, and an `LTIME` that
  held more than about 292 years under ADR-0021 is now out of range.
* Bad, because `.iplc` files with `LTIME` variables are incompatible with
  earlier VMs (the container format version is bumped).

### Confirmation

End-to-end tests run `LTIME` literals, `TIME`↔`LTIME` conversions and
comparisons under both alternatives, and the analyzer's range tests pin the
bounds of each.

## Pros and Cons of the Options

### B — keep milliseconds as an alternative

* Good, because existing programs keep their results.
* Bad, because no target counts `LTIME` in milliseconds, so the alternative
  is the defect ADR-0036 says not to keep.

### C — signed nanoseconds everywhere

* Good, because there is no policy to carry.
* Bad, because TwinCAT's largest values, which TcUnit uses, would be out of
  range.

## More Information

This decision supersedes ADR-0021 **for `LTIME` only**. ADR-0021's storage of
`TIME`, a signed 32-bit count of milliseconds, still holds.


`TIME`'s storage is the subject of a policy of its own, tracked in #2992.
