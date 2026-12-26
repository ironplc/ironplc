# TIME's Sign Is a Behavior Policy

status: accepted
date: 2026-12-26

## Context and Problem Statement

[ADR-0021](0021-time-32bit-ltime-64bit.md) stores `TIME` as a signed 32-bit
count of milliseconds: about ±24.8 days. Runtimes disagree on the sign:

| Target | `TIME` |
|---|---|
| Siemens S7-1200/1500 | signed 32-bit, milliseconds |
| TwinCAT 3 | unsigned 32-bit, milliseconds; documented maximum `T#49D17H2M47S295MS` |
| CODESYS | assumed as TwinCAT, on which TwinCAT 3 is built |
| RuSTy | assumed as CODESYS |

A TwinCAT program may hold a `TIME` past 24.8 days, which IronPLC reports as
P2039, and a TwinCAT program compares and divides a `TIME` as an unsigned
number. [ADR-0087](0087-ltime-counts-nanoseconds-and-its-sign-is-a-behavior-policy.md)
made the sign of `LTIME` a behavior policy for the same reason. The Siemens
row is from the maintainer's knowledge of its documentation; it was not
re-read for this record.

## Decision Drivers

* **Match a real target** (ADR-0036, ADR-0049 rule 5).
* **The container means the same on every VM** (ADR-0049 rule 3): a VM holds
  no policy state, so the standard timers, which the VM runs natively, must
  be told how to read their `PT`.

## Considered Options

* **A — `TIME`'s sign is a policy:** `signed-ms` by default, `unsigned-ms`
  for TwinCAT, CODESYS and RuSTy.
* **B — keep `TIME` signed everywhere.**

## Decision Outcome

Chosen option: **A**, decided by the maintainer in
[#2992](https://github.com/ironplc/ironplc/issues/2992).

1. **A `TIME` counts milliseconds** under every profile, as ADR-0021
   decided.
2. **The behavior policy `policy_time_storage`** (`--policy-time-storage`)
   selects whether the 32-bit count is signed:
   * `signed-ms`, the default, and the `iec61131-3-ed2` and `iec61131-3-ed3`
     profiles: `T#-24d20h31m23s648ms` to `T#24d20h31m23s647ms`.
   * `unsigned-ms`, the `twincat`, `codesys` and `rusty` profiles: `T#0ms`
     to `T#49d17h2m47s295ms`. RuSTy seems to aim to support CODESYS, so the
     `rusty` profile follows CODESYS; this is a guess, not a documented or
     observed behavior, and is the maintainer's departure from ADR-0049
     rule 5.
3. **Analysis applies it** (ADR-0049 rule 7), as ADR-0087 has it apply the
   storage of `LTIME`: the range a literal is checked against, the count an
   initial value is stored as, and the signedness of the lowered type.
4. **The standard timers read their `PT` and `ET` as the policy says.** Each
   of `TON`, `TOF` and `TP` has a second `FB_CALL` type id, `TON_UNSIGNED`,
   `TOF_UNSIGNED` and `TP_UNSIGNED`, under which the VM reads `PT` as an
   unsigned count, as ADR-0049 rule 3 has F_TRIG's first-call policy select
   a type id.
5. **The debug section records the selection** per variable: `TIME` (17) is
   a signed count and `TIME_UNSIGNED` (30) an unsigned one.

### Consequences

* Good, because a TwinCAT `TIME` past 24.8 days compiles and times its full
  length.
* Bad, because under the vendor profiles a negative `TIME` literal is now
  P2039, and a `TIME` subtraction that goes below zero wraps, as it does in
  TwinCAT.

### Confirmation

End-to-end tests run a `TIME` at TwinCAT's maximum and compare, divide and
widen it under `unsigned-ms`; VM tests run each unsigned timer with a `PT`
past 2^31 ms.

## Pros and Cons of the Options

### B — keep `TIME` signed everywhere

* Good, because there is nothing to select.
* Bad, because a TwinCAT program's `TIME` past 24.8 days does not compile,
  and its comparisons past 2^31 ms would be wrong.

## More Information

This decision refines ADR-0021 for `TIME`; its storage of `TIME` in
milliseconds still holds.
