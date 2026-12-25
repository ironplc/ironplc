# Integer Bit Shifts Behind Their Own Flag, Trapping on a Negative Right Shift

status: accepted
date: 2026-12-25

## Context and Problem Statement

IEC 61131-3 declares `SHL`, `SHR`, `ROL` and `ROR` over `ANY_BIT`, with an
`ANY_INT` count, and so did IronPLC in every dialect. Programs written for
CODESYS, TwinCAT and RuSTy shift integers, `SHR(i, 1)` on an `INT`, and count
with a bit string, `SHR(w, b)` with `b : BYTE`. What the vendors document:

| Target | Integer as the shifted value | `SHR` of a negative integer | Count |
|---|---|---|---|
| CODESYS | [`SHR`](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_operator_shr.html) is allowed on `INT`, `DINT` and `LINT`; [SA0052](https://content.helpme-codesys.com/en/CODESYS%20Static%20Analysis/_san_rule_sa0052.html) shows all four functions on signed integers as permitted but unusual | "the result will depend on the processor used" | `BYTE` in every example |
| TwinCAT | [SA0052](https://infosys.beckhoff.com/content/1033/te1200_tc3_plcstaticanalysis/20911366283.html) and [SA0147](https://infosys.beckhoff.com/content/1033/te1200_tc3_plcstaticanalysis/20911227531.html) show all four functions on signed, and shifts on unsigned, integers as allowed but unusual | Not stated | `BYTE` in the examples of [`SHL`](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528934539.html) and [`SHR`](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528939915.html) |
| RuSTy | The [manual](https://plc-lang.github.io/rusty/print.html) gives `SHL` and `SHR` `IN: ANY` | Not found | `UDINT` |

The CODESYS and TwinCAT operator pages of `ROL` and `ROR` list only `BYTE`,
`WORD`, `DWORD` and `LWORD`; the static analysis pages show that the compilers
take integers too.

Which flag admits these operands, and what does `SHR` of a negative integer
do?

## Decision Drivers

* **A flag names one rule** (the amendment to
  [ADR-0031](0031-expanded-implicit-type-widening.md), and
  [ADR-0053](0053-bit-string-arithmetic-behind-its-own-flag.md)).
* **IronPLC does what a real target does, and nothing else**
  ([ADR-0036](0036-no-ironplc-dialect.md)).
* **A result the vendor documents as processor-dependent traps**
  ([ADR-0049](0049-behavior-policies-selected-at-compile-time.md), rule 5).

## Considered Options

For the shifted value:

* A new flag, `--allow-integer-bit-shift`, for all four functions
* The same flag for `SHL` and `SHR` only

For the count:

* `--allow-cross-family-widening`
* The new flag

For `SHR` of a negative integer:

* Trap
* Fill with the sign bit
* Fill with zeros

## Decision Outcome

* **`--allow-integer-bit-shift` admits an integer as the value of all four
  functions.** The `rusty`, `codesys` and `twincat` dialects enable it.
  Without it, an integer is reported as P4131, which names the flag.
* **`--allow-cross-family-widening` admits a bit string as the count**, when
  it widens to an integer as it does wherever a wider integer is expected.
  An `LWORD` widens to none and stays an error.
* **`SHR` of a negative integer traps** (V4011), by ADR-0049 rule 5. No policy
  is added: a policy needs a target observed to do something else.

### Consequences

* Good, because the strict dialects keep rejecting what the standard does not
  define, and now name the flag that accepts it.
* Good, because each flag still names one rule.
* Good, because no program computes a number that would differ on the target
  it was written for.
* Good, because `SHL`, `ROL` and `ROR` of any integer, and `SHR` of one that
  is not negative, have one result, so nothing else needs a choice.
* Bad, because a ported program that shifts negative integers right halts at
  the first one, whatever fill its target used.
* Neutral, because P4026 becomes P4131 for an integer shifted in a strict
  dialect. The program is rejected either way.

## Pros and Cons of the Options

### `SHL` and `SHR` only

* Good, because the operator pages of `ROL` and `ROR` list no integers.
* Bad, because the same vendors' static analysis pages show integers rotated,
  so a program they compile would be rejected.

### The new flag for the count

* Good, because one flag would cover every shift the standard does not define.
* Bad, because it would gate two rules, a value and a count, of which the
  second is the widening another flag already names.

### Fill with the sign bit

* Good, because it is the arithmetic shift, a division by a power of two.
* Bad, because none of the three targets documents it, and it would be a
  number a program silently computes with.

### Fill with zeros

* Good, because it is what `SHR` of a bit string does.
* Bad, for the reasons of the sign bit.

## More Information

The design is [Bit Shift Operands](../design/bit-shift-operands.md). If a real
target is observed to give a definite result for `SHR` of a negative integer,
it becomes an alternative of a behavior policy, with the trap as the default.
