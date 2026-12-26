# Integer Bit Shifts Behind Their Own Flag, With a Policy for a Negative Right Shift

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
* **Programs written for the vendors run.** The OSCAT Basic library, published
  for CODESYS and TwinCAT and [ported to RuSTy](https://github.com/PLC-lang/oscat),
  shifts a negative integer right to compute any date in March. Its formula
  gives the right date when the sign bit fills, and the wrong one when zeros
  do. With a trap the library stops on those dates, and so do the functions
  built on it, such as those for daylight saving time and holidays.

## Considered Options

For the shifted value:

* A new flag, `--allow-integer-bit-shift`, for all four functions
* The same flag for `SHL` and `SHR` only

For the count:

* `--allow-cross-family-widening`
* The new flag

For `SHR` of a negative integer:

* Trap, in every profile
* Fill with the sign bit, in every profile
* Fill with zeros, in every profile
* A behavior policy: trap by default, and fill with the sign bit in the vendor
  profiles

## Decision Outcome

* **`--allow-integer-bit-shift` admits an integer as the value of all four
  functions.** The `rusty`, `codesys` and `twincat` dialects enable it.
  Without it, an integer is reported as P4131, which names the flag.
* **`--allow-cross-family-widening` admits a bit string as the count**, when
  it widens to an integer as it does wherever a wider integer is expected.
  An `LWORD` widens to none and stays an error.
* **What `SHR` of a negative integer does is a behavior policy**,
  `--policy-shr-negative`. The default is `trap` (V4011). The `rusty`,
  `codesys` and `twincat` profiles select `sign-fill`, so `SHR(-8, 1)` is -4.

The evidence for `sign-fill` is what OSCAT relies on, not a document or an
observation of a runtime, which ADR-0049 rule 5 asks for. The maintainer
accepted it on 2026-12-25 as a departure from that rule, so that programs that
work on the targets keep working from the first release that shifts integers.
Zero fill is not an alternative, because nothing shows a target that does it.

### Consequences

* Good, because the strict dialects keep rejecting what the standard does not
  define, and now name the flag that accepts it.
* Good, because each flag still names one rule.
* Good, because OSCAT's date functions compute the dates their authors
  intended.
* Good, because a program compiled with no profile stops rather than computing
  a number no one has said is right.
* Good, because `SHL`, `ROL` and `ROR` of any integer, and `SHR` of one that
  is not negative, have one result, so nothing else needs a choice.
* Bad, because on a target whose processor fills with zeros, a program would
  compute something else than under its profile here, and nothing says so.
  `--policy-shr-negative trap` finds such a shift.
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

### Trap, in every profile

* Good, because it follows ADR-0049 rule 5 to the letter.
* Bad, because OSCAT stops on every date in March.

### Fill with the sign bit, in every profile

* Good, because it is the arithmetic shift, which OSCAT needs.
* Bad, because none of the three targets documents it, and a program compiled
  for no vendor would silently compute with it.

### Fill with zeros, in every profile

* Good, because it is what `SHR` of a bit string does.
* Bad, because OSCAT computes wrong dates with it.

## More Information

The designs are [Bit Shift Operands](../design/bit-shift-operands.md) and, for
the policy, [Behavior Policies](../design/behavior-policies.md). A target
observed to do something else changes what its profile selects, or adds an
alternative.
