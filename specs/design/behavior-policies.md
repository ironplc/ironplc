# Behavior Policies

## Overview

A *behavior policy* is a named choice among enumerated, documented,
deterministic alternatives for one semantic of a standard operation that
IEC 61131-3 leaves to the implementer. [ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md)
decides that a policy is selected at compile time and encoded in the
bytecode: the compiler picks an alternative from its options and emits the
builtin func_id that carries it, and the VM dispatches on what it decodes.
The VM holds no policy state and exposes no policy setting.

This document is the design for that machinery, for its first application,
the two policies of `STRING_TO_<numeric>`, for its second, the first call
of `F_TRIG`, for its third, the BCD conversions, for its fourth, the
length of a string declared without one, the one policy that is a value
analysis uses rather than an encoding, for its fifth, the `EN` and `ENO` a
function block declares, for its sixth, `SHR` of a negative integer, and for
its seventh, a global variable that a project and a library both declare,
which decides what a name means and is encoded nowhere. It builds on:

- **[ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md)**: the decision and its rules
- **[Bytecode Instruction Set](bytecode-instruction-set.md)**: the `BUILTIN` opcode and func_id ranges
- **[ADR-0038](../adrs/0038-no-restrictions-on-flag-combinations.md)**: policies compose freely; a preset names a real combination

The [glossary](../steering/glossary.md#behavior-policy) defines the term and
how it relates to a dialect, an extension and a flag.

## The policy machinery

### Alternatives are encoding offsets

Every policy is an enum in `ironplc_container::policy` implementing
`BehaviorPolicy`. The enums live in the container crate rather than with the
compiler options because an alternative is an encoding commitment: its
discriminant is the offset of its func_id within the block for the operation
it governs, or, for a standard function block the VM runs natively, it picks
the block's `FB_CALL` type id (see
[the second application](#second-application-f_trigs-first-call)). The
parser (options), codegen (selection) and VM (dispatch) share that one
definition.

**REQ-BP-container-001** Each alternative of a behavior policy has an encoding offset equal to its position in the policy's `ALL` list, and the first alternative (offset 0) is the policy's default.

The first-is-default rule lets a preset table name the default without a
second source of truth, and matches ADR-0049 rule 4: the standard's result,
or a trap where the standard says "error", is always offset 0.

### Selection: `CompilerOptions`

A policy is a field on `CompilerOptions`, declared in the `policies` section
of `define_compiler_options!` next to the `--allow-*` flags. The declaration
names the policy's enum, the alternative each non-default profile selects, and
the option key. From that one row the macro generates the field, the profile's
selection that `from_profile` applies, and the `POLICY_DESCRIPTORS` table the
CLI, LSP, MCP server and `ironplcc profiles` derive their surface from. A
dialect selects no policy
([ADR-0075](../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md)).

**REQ-BP-parser-004** `CompilerOptions::POLICY_DESCRIPTORS` names every behavior policy with its `--policy-*` CLI flag, its `policy_*` option key, its alternatives in encoding order, and its default, which is the first alternative.

**REQ-BP-parser-003** `CompilerOptions::set_policy_by_key` selects an alternative by option key and CLI name, and rejects an unknown key or an alternative the policy does not have without changing the options.

Unlike a flag, which can only enable, a policy selection *replaces* the
profile's: `--profile codesys --policy-string-to-num-failure trap` compiles
CODESYS syntax with the strict failure behavior. The three front ends apply
the same rule: the CLI flag takes the alternative's CLI name, the LSP
`initializationOptions` take it as a string under the lowerCamelCase key
(`policyStringToNumFailure`), and the MCP `options` object takes it as a
string under the option key.

### Encoding: a func_id block per operation

An operation with policies owns a block of builtin func_ids. Within the
block, the ID is arithmetic over the target type and the policies, so the VM
decodes the alternatives from the ID rather than matching a table:

```text
func_id = BASE + target * TARGET_STRIDE + non_numeric * 2 + failure
```

Each assigned ID is also a named row in the instruction set's builtin table,
so the disassembler names the alternative and the wire-format tests pin it.
An ID inside the block that names no conversion (a spare slot, an unassigned
target) is an unknown builtin like any other and traps `V9007`. That is how
ADR-0049 rule 6 works: a VM build that omits an alternative omits its rows,
and nothing else changes.

## First application: `STRING_TO_<numeric>`

### The policies

| Policy | Option key | Alternatives (encoding order) | Default |
|---|---|---|---|
| Non-numeric: what counts as convertible when the string has characters that are not part of a literal | `policy_string_to_num_non_numeric` | `reject`, `ignore-trailing`, `ignore-surrounding` | `reject` |
| Failure: what happens when the string is not convertible | `policy_string_to_num_failure` | `trap`, `zero` | `trap` |

**REQ-BP-parser-001** The default `CompilerOptions`, and the `iec61131-3-ed2` and `iec61131-3-ed3` profiles, select `reject` and `trap`.

**REQ-BP-parser-002** The `rusty` profile selects `reject` and `zero`; the `codesys`, `twincat` and `oip` profiles select `ignore-trailing` and `zero`.

The profiles select the surveyed behaviors in ADR-0049: RuSTy rejects trailing
characters and never faults; CODESYS and TwinCAT (observed) stop at the first
invalid character and document 0 for a string that is not valid in the target
type. No profile selects `ignore-surrounding`; it exists because Rockwell
documents it for `STOD`, and a program ported from Logix can ask for it.

### The block

| Requirement | Value | Meaning |
|---|---|---|
| **REQ-BP-container-002** | `0x0480 + target * 8 + non_numeric * 2 + failure` | The func_id of a `STRING_TO_<numeric>` conversion; each assigned target's six `CONV_STR_TO_<target>_*` rows pin its position |
| **REQ-BP-container-003** | `builtin::str_to_num::decode` | Inverts the arithmetic for every encoded ID and returns `None` for every other ID in `0x0480..=0x04FF` |

The block reserves `0x0480..=0x04FF`: sixteen targets, each with a stride of
eight (three non-numeric alternatives times two failure alternatives, and two
spare for a further failure alternative). The targets sit at fixed positions:
even positions are unsigned and the odd position after each is the signed
type of the same width, in width order 32, 8, 16, 64 (32 first because U32
landed at 0), and the real targets follow. A bit-string type converts as the
unsigned integer of its width and has no target of its own, so
`STRING_TO_BYTE` and `STRING_TO_USINT` compile to the same func_id.

| Position | Target | Functions | func_ids |
|---|---|---|---|
| 0 | U32 | `STRING_TO_UDINT`, `STRING_TO_DWORD` | 0x0480–0x0485 |
| 1 | I32 | `STRING_TO_DINT` | 0x0488–0x048D |
| 2 | U8 | `STRING_TO_USINT`, `STRING_TO_BYTE` | 0x0490–0x0495 |
| 3 | I8 | `STRING_TO_SINT` | 0x0498–0x049D |
| 4 | U16 | `STRING_TO_UINT`, `STRING_TO_WORD` | 0x04A0–0x04A5 |
| 5 | I16 | `STRING_TO_INT` | 0x04A8–0x04AD |
| 6 | U64 | `STRING_TO_ULINT`, `STRING_TO_LWORD` | 0x04B0–0x04B5 |
| 7 | I64 | `STRING_TO_LINT` | 0x04B8–0x04BD |
| 8 | F32 | `STRING_TO_REAL` | 0x04C0–0x04C5 |
| 9 | F64 | `STRING_TO_LREAL` | 0x04C8–0x04CD |

Every `STRING_TO_<numeric>` function is on the block; positions 10 through
15 are unassigned. The func_ids from before the block, `CONV_STR_TO_I32` and
`CONV_STR_TO_F32`, were retired in container format version 5.

### Codegen

**REQ-BP-codegen-001** Every `STRING_TO_<numeric>` function compiles to `BUILTIN` with the func_id that `builtin::str_to_num::func_id(target, non_numeric, failure)` gives for its target and the selected policies, so the same source under two selections produces bytecode that differs only in that operand.

**REQ-BP-codegen-002** The conversion emits no `TRUNC_*` after its builtin: the VM range-checks against the target's own bounds and pushes the value as-is, so a sub-32-bit target never wraps.

### The literal grammar

Under every non-numeric alternative, what is converted is an IEC 61131-3
literal of the target type: CODESYS documents the input as "a valid literal
of the target type", and every surveyed implementation accepts `16#FF`, so
the grammar is the meaning of "convertible" rather than a policy.

**REQ-BP-vm-001** A literal is an optional sign, then either a run of decimal digits or a based literal (`2#`, `8#` or `16#` followed by digits of that base), where single `_` separators may appear between digits. A typed prefix (`UDINT#`) is not part of the grammar.

For an unsigned target a `-` sign is accepted by the grammar and is a range
failure for any value but zero, so `-5` fails on range rather than on
syntax. This keeps `ignore-surrounding` from skipping a sign that Rockwell's
`STOD` documents as part of the number.

**REQ-BP-vm-008** A real literal is an optional sign, then a mantissa that is a run of decimal digits, a run with a decimal point and an optional fraction run, or a decimal point with a fraction run, then an optional exponent of `E` or `e`, an optional sign and a run of decimal digits, where single `_` separators may appear between the digits of a run; a based literal, a typed prefix, and the words `inf`, `infinity` and `nan` are not part of the grammar.

The real grammar is CODESYS's "floating-point number, also in exponential
notation". The integer form (`'5'`) is a real literal because every
surveyed implementation converts it; the point-first and point-last forms
(`'.5'`, `'1.'`) because the C `strtod` the surveyed runtimes build on
accepts them, and because rejecting `'.5'` while `ignore-surrounding` skips
the point to convert 5 would be a worse result than 0.5. A decimal point is
not part of an integer literal: CODESYS documents that for an integer target
"floating-point numbers are not convertible; the decimal separator is
treated and truncated as a following character", which is what `reject`
(failure) and `ignore-trailing` (the integer part) already do.

### Scan semantics

**REQ-BP-vm-002** Under `reject`, the string less surrounding ASCII whitespace must be exactly one literal; an empty string, or anything before or after the literal, is a failure.

**REQ-BP-vm-003** Under `ignore-trailing`, the longest literal at the start of the string, after leading ASCII whitespace, is converted and everything after it is ignored; a string with no leading literal is a failure.

**REQ-BP-vm-004** Under `ignore-surrounding`, characters that cannot start a literal (anything but a digit, or a sign immediately followed by a digit) are skipped, then the string is converted as under `ignore-trailing`; a string with no literal anywhere is a failure.

**REQ-BP-vm-005** A literal whose value does not fit the target type is a failure under every non-numeric alternative; no alternative wraps or saturates.

**REQ-BP-vm-009** A real literal whose magnitude rounds to infinity at the target's width is a failure under every non-numeric alternative, and a literal too small for the width rounds to a subnormal or to zero and is not a failure.

**REQ-BP-vm-010** No conversion produces a NaN or an infinity: a word that would spell one is not a literal and so is a failure under every non-numeric alternative, `ignore-surrounding` skips it to a literal behind it, and under `zero` a failure produces positive 0.0.

Range is a failure, not a scan question (ADR-0049): `'4294967296'` is a
well-formed literal that is not convertible to `UDINT`, so under
`ignore-trailing` it fails rather than converting a shorter run of its digits.
The same holds at every width: `'300'` is not convertible to `SINT`, and the
conversion fails rather than truncating to 44.

One scanner serves every integer target. It accumulates the literal's
magnitude in 64 bits and checks it against the target's largest magnitude on
each side of zero, which holds `ULINT`'s `2^64 - 1` and `LINT`'s `2^63` below
zero without wider arithmetic; the target contributes nothing but those
bounds and its slot width, which is what keeps the eleven functions from
having eleven scanners.

The real targets have a second scanner behind the same policies and the
same failure handling. It measures the literal by the real grammar and
parses it with `core`'s `FromStr` at the target's width (`f32` for `REAL`,
`f64` for `LREAL`), so the value is the correctly rounded value of the text
at that width rather than a wide parse narrowed; a magnitude that rounds to
infinity there is the real targets' out-of-range. Overflow is a failure
because an infinity is a value the text did not name, exactly as `'300'`
names a value `SINT` does not hold; underflow is not, because zero or a
subnormal is the value the text names at that width.

### Failure

**REQ-BP-vm-006** Under `trap`, a failure halts execution with `V4006 StringNotConvertible`, whose message names the target type and the offending string; under `zero`, the conversion produces 0 and execution continues.

**REQ-BP-vm-007** A `WSTRING` operand traps `V9014 EncodingMismatch` regardless of policy, and a func_id in the block that names no conversion traps `V9007 InvalidBuiltinFunction`.

The trap carries a bounded preview of the offending string (its first
sixteen bytes, with an ellipsis if more followed), because the VM is `no_std`
and a trap cannot own the value; sixteen bytes is enough to show any
`UDINT` literal, the first sixteen characters of a 64-bit one, and to
recognise a mistyped one.

The trap names the target the func_id encodes. A bit-string function shares
the unsigned target of its width, so `STRING_TO_BYTE('300')` reports that
`'300'` is not convertible to `USINT`: the encoding does not say which of the
two functions was called, and the range it names is the same.

## Second application: `F_TRIG`'s first call

### The policy

| Policy | Option key | Alternatives (encoding order) | Default |
|---|---|---|---|
| First call: whether `F_TRIG` reports a falling edge on its first execution when `CLK` is `FALSE` | `policy_f_trig_first_call` | `edge`, `no-edge` | `edge` |

IEC 61131-3 Edition 2 and Edition 3 (table 45 in Edition 3) declare `F_TRIG`
as `Q := NOT CLK AND NOT M; M := NOT CLK;` with `M` declared without an
initial value, so `FALSE`, and the note under the table says that an
`F_TRIG` whose `CLK` is `FALSE` has `Q` at `TRUE` after its first execution
following a cold restart. That is `edge`, and
[#2565](https://github.com/ironplc/ironplc/issues/2565) reports that matiec
does it. Edition 1 started `M` at `TRUE`, so the block starts as though
`CLK` had been `FALSE` and reports no edge until `CLK` has been `TRUE`.
That is `no-edge`. CODESYS documents its Standard library's `F_TRIG` as
following Edition 1, TwinCAT's documentation describes the same behaviour,
and RuSTy's `F_TRIG` does the same (its edge memory starts `FALSE` and
holds the previous `CLK`). The Open Industry Project (OIP) documents that its
`F_TRIG` does not pulse at startup. Before the policy, IronPLC did `no-edge` in
every dialect.

**REQ-BP-parser-005** The default `CompilerOptions`, and the `iec61131-3-ed2` and `iec61131-3-ed3` profiles, select `edge`.

**REQ-BP-parser-006** The `rusty`, `codesys`, `twincat` and `oip` profiles select `no-edge`.

### The encoding

`F_TRIG` runs natively in the VM ([ADR-0003](../adrs/0003-plc-standard-function-blocks-as-intrinsics.md)),
so its alternatives are `FB_CALL` type ids rather than a func_id block. The
`FB_CALL` type id is the operand that names the family member, as ADR-0049
rule 3 asks. `0x0041`, the id `F_TRIG` had before the policy, keeps its
meaning, `no-edge`, so a container compiled before the policy runs as it
did; `edge` takes the next id. The policy's encoding offsets (its `index`)
still follow REQ-BP-container-001; `fb_type::f_trig` maps each alternative
to its id with a match rather than arithmetic.

| Requirement | Alternative | `FB_CALL` type id | Constant |
|---|---|---|---|
| **REQ-BP-container-004** | `edge` | `0x0042` | `fb_type::F_TRIG_FIRST_EDGE` |
| **REQ-BP-container-005** | `no-edge` | `0x0041` | `fb_type::F_TRIG_NO_FIRST_EDGE` |

The analyzer records table 45's `F_TRIG` on the type, and lowering replaces
it with the alternative the options select
(`StandardFunctionBlock::FTrig(FirstCall)`), so no backend reads the option
(REQ-LOW-lowering-073).

**REQ-BP-codegen-003** An `F_TRIG` call compiles to `FB_CALL` with the type id that `fb_type::f_trig` gives for the selected alternative, so the same source under the two selections produces bytecode that differs only in that operand.

### Execution

**REQ-BP-vm-011** Under `0x0042`, an `F_TRIG` instance's first execution with `CLK` `FALSE` sets `Q` to `TRUE`; under `0x0041` it leaves `Q` `FALSE`.

**REQ-BP-vm-012** Under both ids, every execution after the first sets `Q` to `TRUE` exactly when `CLK` is `FALSE` and was `TRUE` at the execution before.

The instance's hidden field starts at zero under both ids. Under `0x0042` it
holds table 45's `M`; under `0x0041` it holds `NOT M`, the previous `CLK`,
which is what it held before the policy.

## Third application: BCD conversions

### The policies

`BCD_TO_INT` decodes a bit string (`BYTE`, `WORD`, `DWORD` or `LWORD`) whose
nibbles are decimal digits, most significant first, and `INT_TO_BCD` encodes
an integer that way. IEC 61131-3 (Edition 2, table 22) defines neither what a
nibble above 9 decodes to nor what a value with more digits than the bit
string holds encodes to.
The runtimes that implement them disagree, so each is a policy whose
alternatives are what those runtimes are observed to do
([ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md) rule 5):

| Policy | Option key | Alternatives (encoding order) | Default |
|---|---|---|---|
| Invalid digit: what `BCD_TO_INT` does with a nibble above 9 | `policy_bcd_invalid_digit` | `trap`, `zero`, `digit-value` | `trap` |
| Overflow: what `INT_TO_BCD` does with a value that has more digits than the bit string holds | `policy_bcd_overflow` | `trap`, `low-digits` | `trap` |

| Alternative | Result | Emulates |
|---|---|---|
| invalid digit `trap` | halt with `V4008 BcdInvalidDigit` | truST (observed, `stdlib_conversion_decisions.rs`) |
| invalid digit `zero` | the whole result is 0 | matiec (observed, `lib/C/iec_std_lib.h`, which also sets `ENO` to `FALSE`); OIP (documented, for its unsigned decoders) |
| invalid digit `digit-value` | the nibble counts at its value, so `16#1A` is 20 | 4diac FORTE (observed, `func_BCD_TO.h`) |
| overflow `trap` | halt with `V4009 BcdOverflow` | truST (observed) |
| overflow `low-digits` | keep the digits that fit, so 123 to a `BYTE` is `16#23` | matiec (observed) and 4diac FORTE (observed, `func_TO_BCD.h`); OIP (documented, for its unsigned encoders) |

**REQ-BP-parser-007** The default `CompilerOptions`, and every profile but `oip`, select `trap` for both BCD policies. The `oip` profile selects `zero` and `low-digits`.

OIP documents both for its unsigned conversions. It documents something else
for the signed pair, which one policy cannot also select: its `BCD_TO_INT`
counts a digit above nine at its raw value, and its `INT_TO_BCD` gives 0 for a
negative value. The `oip` profile's documentation lists both as differences.
Another profile selects an alternative once its target's behavior is
documented or observed. A program ported from matiec or 4diac asks for its runtime's
alternatives with the `--policy-bcd-*` flags.

`INT_TO_BCD` takes a signed operand as well, and reads its bits of its width
as an unsigned integer, so a negative value has more digits than its bit
string holds: `INT_TO_BCD` of a `SINT` of -1 encodes 255, which traps under
`trap` and is `16#55` under `low-digits`. None of the surveyed runtimes takes
a signed operand; reading it as unsigned is what IronPLC did before the
policy.

Before the policies, IronPLC decoded a nibble above 9 as 0 and kept the
digits of the rest (`16#1A` was 10), which no surveyed runtime does, and
encoded the low digits. A program that relied on the first now traps, or,
under `zero`, gets 0.

### The block

| Requirement | Value | Meaning |
|---|---|---|
| **REQ-BP-container-006** | `0x0500 + conversion * 16 + width * 4 + alternative` | The func_id of a BCD conversion; the twenty `BCD_TO_INT_<bits>_*` and `INT_TO_BCD_<bits>_*` rows pin its position |
| **REQ-BP-container-007** | `builtin::bcd::decode` | Inverts the arithmetic for every encoded ID and returns `None` for every other ID in `0x0500..=0x051F` |

`conversion` is 0 for `BCD_TO_INT` and 1 for `INT_TO_BCD`; `width` is 0 to 3
for 8, 16, 32 and 64 bits; `alternative` is the alternative's encoding offset
in the policy the conversion is under. Each width owns a stride of four, room
for a further alternative of either policy. The func_ids from before the
policies, `BCD_TO_INT_8` to `INT_TO_BCD_64` (`0x0391`–`0x0398`), were retired
in container format version 5, so no build of the VM runs the old behavior:
a container compiled before the policies is rejected at load.

### Codegen

**REQ-BP-codegen-004** `BCD_TO_INT` and `INT_TO_BCD` compile to `BUILTIN` with the func_id that `builtin::bcd::func_id(conversion, width)` gives for the width of the bit string and the selected alternative, so the same source under two selections produces bytecode that differs only in that operand.

The bit string `BCD_TO_INT` reads is an I32 slot up to 32 bits and an I64
slot for 64, and its value is the same width. `INT_TO_BCD` takes its value
as an I64 slot whatever the width, so that a value wider than the bit string
needs no second encoding: lowering converts the operand to `ULINT`, reading a
signed operand's bits of its width as unsigned first.

### Execution

**REQ-BP-vm-013** Under every alternative, a bit string whose every nibble is 0 to 9 decodes to the number its digits spell, most significant first, and the bits of an I32 slot above the bit string's width are not read.

**REQ-BP-vm-014** A bit string with a nibble above 9 halts with `V4008 BcdInvalidDigit`, whose message names the bit string's type and value, under `trap`; decodes to 0 under `zero`; and decodes with each nibble counting at its value under `digit-value`.

**REQ-BP-vm-015** A value below `10^digits`, where `digits` is a quarter of the bit string's width, encodes as its digits, one per nibble, under both alternatives; a larger value halts with `V4009 BcdOverflow`, whose message names the value and the bit string's type, under `trap`, and encodes as the value modulo `10^digits` under `low-digits`.

**REQ-BP-vm-016** A func_id in `0x0500..=0x051F` that names no conversion, or one of the retired func_ids `0x0391`–`0x0398`, traps `V9007 InvalidBuiltinFunction`.

Under `digit-value` the largest results are 166 666 665 for a `DWORD` and
16 666 666 666 666 665 for an `LWORD`, every nibble 15, so a decoded value
fits the slot of its width.

## Fourth application: the default string length

### The policy

IEC 61131-3 leaves the length of a `STRING` or `WSTRING` declared without one
(`s : STRING;`) to the implementer. The default string length is a policy
whose value is that length, in characters, for both types: no target found
gives the two different defaults. Unlike the policies above, it changes the
type of a declaration rather than what an operation does, so it is a value
analysis uses, not an encoding
([ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md)
rule 7).

| Profile | Length | Emulates |
|---|---|---|
| `iec61131-3-ed2`, `iec61131-3-ed3` | 254 | IronPLC's length before the policy; the standard leaves it to the implementer |
| `rusty` | 80 | RuSTy (observed, `DEFAULT_STRING_LEN` in `src/typesystem.rs`) |
| `codesys` | 80 | CODESYS (documented: "If a size is not defined, then 80 characters are reserved by default") |
| `twincat` | 80 | TwinCAT 3 (documented) |
| `oip` | 80 | OIP (documented: "unbounded is 80") |

**REQ-BP-parser-008** The default `CompilerOptions`, and the `iec61131-3-ed2` and `iec61131-3-ed3` profiles, select a default string length of 254; the `rusty`, `codesys`, `twincat` and `oip` profiles select 80.

The policy is not one of `POLICY_DESCRIPTORS`, whose alternatives are
names. Its own descriptor gives the same surface: a `--policy-*` flag that
takes the length and replaces the profile's selection, the LSP
`initializationOptions` key `policyDefaultStringLength` and the MCP option
`policy_default_string_length`, both a number. Any length a string can
declare, 0 to 65535, may be selected, not only the profiles' lengths: the
maintainer decided this, as a departure from ADR-0049 rule 5.

**REQ-BP-parser-009** `CompilerOptions::DEFAULT_STRING_LENGTH_POLICY` names the default string length's CLI flag, `--policy-default-string-length`, and its option key, `policy_default_string_length`, the `CompilerOptions` field that holds the selected length.

### Where the length is applied

Analysis applies the length wherever it reads a string type declared
without one, as
[ADR-0064](../adrs/0064-every-string-has-an-explicit-capacity.md) decides:
the slots the string takes, and the cut of an initial value longer than the
string. Lowering gives the string type that capacity, so the storage a
backend lays out, the value a store cuts to, and `SIZEOF` all follow from
it; a `*_TO_STRING` result, which has no declared length, takes it as well.

**REQ-BP-codegen-005** A `STRING` or `WSTRING` declared without a length is laid out with the selected default string length as its `max_length` in the debug section's string layout.

The container needs no record of the selection: each string's length is
already in its header and its debug string layout, so no VM reads a default
of its own.

## Fifth application: a function block's `EN` and `ENO`

### The policy

| Policy | Option key | Alternatives (encoding order) | Default |
|---|---|---|---|
| EN and ENO: what an `EN` input and an `ENO` output that a function block declares do | `policy_en_eno` | `execution-control`, `ordinary` | `execution-control` |

IEC 61131-3 lets a function block declare an `EN` input
(`VAR_INPUT EN : BOOL := 1; END_VAR`), an `ENO` output
(`VAR_OUTPUT ENO : BOOL; END_VAR`), or both, and gives them a meaning
(Edition 2, 2.5.2.1a): when `EN` is `FALSE` the body is not executed and
`ENO` is reset to `FALSE`; otherwise `ENO` is set to `TRUE` and the body
runs, and may assign `ENO` itself. The block's outputs keep the values the
last execution left them.

| Alternative | Result | Emulates |
|---|---|---|
| `execution-control` | `EN` and `ENO` have the meaning above | IEC 61131-3 Edition 2, 2.5.2.1a; matiec and truST (observed, conformance suite `pou/fb_en_eno`) |
| `ordinary` | `EN` and `ENO` are variables like any other: the body runs whatever `EN` is, and `ENO` holds what the body assigns it | RuSTy (observed, conformance suite `pou/fb_en_eno`); TwinCAT, which provides no `EN` and `ENO` of its own and lets a block declare variables of those names (observed) |

**REQ-BP-parser-010** The default `CompilerOptions`, and the `iec61131-3-ed2`, `iec61131-3-ed3` and `codesys` profiles, select `execution-control`.

**REQ-BP-parser-011** The `rusty` and `twincat` profiles select `ordinary`.

No CODESYS behavior is documented or observed, so its profile keeps the
default.

The policy governs the meaning of the declarations, not whether they parse.
`EN` and `ENO` are keywords, which name the enable input and output wherever
the standard uses them and are names anywhere else only under
`--allow-keywords-as-names`; the `rusty`, `codesys`, `twincat` and `oip`
dialects turn that flag on.

### The encoding

The policy selects no func_id or type id. Lowering writes the alternative
into the program: under `execution-control` the body of a block that
declares `EN` or `ENO` begins with the statements that give them their
meaning (REQ-LOW-lowering-234, REQ-LOW-lowering-235), and under `ordinary`
it begins with nothing of theirs (REQ-LOW-lowering-236). The bytecode carries
the alternative as the instructions of those statements, so the VM needs
nothing new, and a block that declares neither costs nothing under either
alternative. The alternatives' encoding offsets still follow
REQ-BP-container-001.

## Sixth application: `SHR` of a negative integer

### The policy

| Policy | Option key | Alternatives (encoding order) | Default |
|---|---|---|---|
| Negative right shift: what `SHR` of a negative integer does | `policy_shr_negative` | `trap`, `sign-fill` | `trap` |

IEC 61131-3 shifts bit strings only, so what `SHR` of an integer gives is the
vendors' to say ([Bit Shift Operands](bit-shift-operands.md)). For a negative
one CODESYS says that "the result will depend on the processor used", and no
documentation read for TwinCAT or RuSTy says.

| Alternative | Result | Emulates |
|---|---|---|
| `trap` | halt with `V4011 NegativeShiftRight` | nothing; ADR-0049 rule 5 for a result documented as processor-dependent |
| `sign-fill` | the vacated positions take the sign bit, so `SHR(-8, 1)` is -4 | what the OSCAT library needs of CODESYS, TwinCAT and RuSTy |

**REQ-BP-parser-012** The default `CompilerOptions`, and the `iec61131-3-ed2` and `iec61131-3-ed3` profiles, select `trap`.

**REQ-BP-parser-013** The `rusty`, `codesys` and `twincat` profiles select `sign-fill`.

The evidence for `sign-fill` is a library rather than a runtime. OSCAT Basic is
published for CODESYS and TwinCAT and ported to RuSTy, and its date functions
shift a negative integer right for every date in March: they give the right
date when the sign bit fills and the wrong one when zeros do. The maintainer
accepted that as showing what the three targets do, as a departure from
ADR-0049 rule 5, which asks for a document or an observation
([ADR-0082](../adrs/0082-integer-bit-shift-behind-its-own-flag.md)). No
alternative fills with zeros, because nothing shows a target that does.

### The block

| Requirement | Value | Meaning |
|---|---|---|
| **REQ-BP-container-008** | `0x0520 + width * 4 + alternative` | The func_id of `SHR` of a signed integer; the four `SHR_SIGNED_<width>_*` rows pin its position |

`width` is 0 for a 32-bit operation and 1 for a 64-bit one, and `alternative`
is the alternative's encoding offset, with two slots spare. The block runs to
`0x0527`.

**REQ-BP-codegen-006** `SHR` of a signed integer compiles to `BUILTIN` with the func_id that `builtin::shr::func_id(width, negative)` gives for its operation width and the selected alternative, so the same source under two selections produces bytecode that differs only in that operand.

REQ-BS-vm-001 says what each builtin does.

## Seventh application: a global variable that a library declares too

### The policy

| Policy | Option key | Alternatives (encoding order) | Default |
|---|---|---|---|
| Library global conflict: what a bare name means when the project and a library it references both declare a global variable of that name | `policy_library_global_conflict` | `ambiguous`, `project-first` | `ambiguous` |

A TwinCAT global variable list may declare a variable that a library also
declares: a list with `PI`, in a project that references Tc2_System, whose
`PI` is a `VAR_GLOBAL`. The two are different variables, because a list's are
declared in the list's own scope, and the bare name `PI` could be either
([Variable Binding](variable-binding.md), section 6.2). IEC 61131-3 has
neither lists nor libraries, so it does not say.

| Alternative | Result | Emulates |
|---|---|---|
| `ambiguous` | each use of the bare name is P4132 | nothing; the strict default, which picks neither variable |
| `project-first` | the variable of the project that the reference is in | CODESYS and TwinCAT, whose documentation puts the application's global variables before those of the libraries it references |

**REQ-BP-parser-014** The default `CompilerOptions`, and the `iec61131-3-ed2`, `iec61131-3-ed3` and `rusty` profiles, select `ambiguous`.

**REQ-BP-parser-015** The `codesys` and `twincat` profiles select `project-first`.

REQ-VB-analyzer-080 says what each alternative resolves a name to. Two lists
of one project that declare a name are ambiguous under both, as CODESYS
documents.

No RuSTy behavior is documented or observed, so its profile keeps the default.

A project cannot declare a top-level `VAR_GLOBAL` with a library's name: the
two share the global scope, and the repeated declaration is P4014
([Compatibility Libraries](compatibility-libraries.md),
REQ-CL-analyzer-007). This policy does not change that.

### The encoding

There is none. The alternative decides which variable a name is, in the
analyzer, and the bytecode of the program holds the variable it chose. That
is a departure from ADR-0049, which has a policy select a func_id. As with
`EN` and `ENO`, two selections of the same program differ in the variables
they use and not in an operand that records the choice.

## Eighth application: the storage of `LTIME`

### The policy

| Policy | Option key | Alternatives (encoding order) | Default |
|---|---|---|---|
| LTIME storage: whether an `LTIME`, a 64-bit count of nanoseconds, is signed | `policy_ltime_storage` | `signed-ns`, `unsigned-ns` | `signed-ns` |

IEC 61131-3 leaves the representation of a duration to the implementer.
[ADR-0087](../adrs/0087-ltime-counts-nanoseconds-and-its-sign-is-a-behavior-policy.md)
decides that an `LTIME` counts nanoseconds under every profile and that its
sign is this policy. Like the default string length, it is a property of a
type, which analysis applies
([ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md)
rule 7).

| Alternative | Range | Emulates |
|---|---|---|
| `signed-ns` | about ±292 years | IEC 61131-3 Edition 3; Siemens S7 |
| `unsigned-ns` | 0 to 2^64 − 1 ns, about 584 years | TwinCAT (observed: TcUnit 1.3.1, which TwinCAT compiles, writes `LTIME#213503D23H34M33S709MS551US615NS`); CODESYS, assumed as TwinCAT |

**REQ-BP-parser-016** The default `CompilerOptions`, and the `iec61131-3-ed2` and `iec61131-3-ed3` profiles, select `signed-ns`.

**REQ-BP-parser-017** The `rusty`, `codesys` and `twincat` profiles select `unsigned-ns`.

RuSTy seems to aim to support CODESYS, so the `rusty` profile follows
CODESYS. That is a guess, not a documented or observed behavior: the
maintainer's departure from ADR-0049 rule 5.

### Where the storage is applied

`TemporalStorage::of` (`compiler/dsl/src/temporal_storage.rs`) takes the
selection and gives the unit, bits and signedness of every temporal type.
Analysis checks a literal against it (P2039), stores an initial value at its
count, and lowering gives the lowered type its signedness, so an unsigned
`LTIME` is compared, divided and converted as an unsigned integer. A `TIME`
widened to an `LTIME` is multiplied by 10^6.

**REQ-BP-codegen-007** An `LTIME` variable is described in the debug section with the type tag `LTIME` (18) under `signed-ns` and `LTIME_UNSIGNED` (29) under `unsigned-ns`; both tags read the slot as a count of nanoseconds.

The container needs no other record of the selection: no VM reads one, and
`__SYSTEM_UP_LTIME` counts nanoseconds under both alternatives.

## Ninth application: the storage of `TIME`

### The policy

| Policy | Option key | Alternatives (encoding order) | Default |
|---|---|---|---|
| TIME storage: whether a `TIME`, a 32-bit count of milliseconds, is signed | `policy_time_storage` | `signed-ms`, `unsigned-ms` | `signed-ms` |

IEC 61131-3 leaves the representation of a duration to the implementer.
[ADR-0088](../adrs/0088-time-sign-is-a-behavior-policy.md) decides that
whether a `TIME` is signed is this policy; it counts milliseconds under both,
as [ADR-0021](../adrs/0021-time-32bit-ltime-64bit.md) decided. Like the
storage of `LTIME`, it is a property of a type, which analysis applies
(ADR-0049 rule 7).

| Alternative | Range | Emulates |
|---|---|---|
| `signed-ms` | `T#-24d20h31m23s648ms` to `T#24d20h31m23s647ms` | Siemens S7 |
| `unsigned-ms` | `T#0ms` to `T#49d17h2m47s295ms` | TwinCAT, whose documented maximum `TIME` is `T#49D17H2M47S295MS`; CODESYS, assumed as TwinCAT |

**REQ-BP-parser-018** The default `CompilerOptions`, and the `iec61131-3-ed2` and `iec61131-3-ed3` profiles, select `signed-ms`.

**REQ-BP-parser-019** The `rusty`, `codesys` and `twincat` profiles select `unsigned-ms`.

RuSTy seems to aim to support CODESYS, so the `rusty` profile follows
CODESYS. That is a guess, not a documented or observed behavior: the
maintainer's departure from ADR-0049 rule 5.

### Where the storage is applied

As for `LTIME`: `TemporalStorage::of` takes the selection, analysis checks a
literal against it (P2039), and lowering gives the lowered type its
signedness, so an unsigned `TIME` is compared, divided and converted as an
unsigned integer. The standard timers, which the VM runs natively, read
their `PT` and `ET`, both `TIME`s, as the policy says: lowering names the
alternative in the standard function block (`TimerCount`), and codegen
selects the timer's `FB_CALL` type id from it.

**REQ-BP-codegen-008** A `TIME` variable is described in the debug section with the type tag `TIME` (17) under `signed-ms` and `TIME_UNSIGNED` (30) under `unsigned-ms`, and a call of `TON`, `TOF` or `TP` uses the type id `fb_type::timers` gives for the selected alternative: `TON`, `TOF` and `TP` (`0x0010`–`0x0012`) under `signed-ms`, `TON_UNSIGNED`, `TOF_UNSIGNED` and `TP_UNSIGNED` (`0x0013`–`0x0015`) under `unsigned-ms`.

**REQ-BP-vm-017** A timer run under `TON_UNSIGNED`, `TOF_UNSIGNED` or `TP_UNSIGNED` reads `PT` as an unsigned 32-bit count of milliseconds, so a `PT` above `T#24d20h31m23s647ms` times its full length; under `TON`, `TOF` and `TP` it reads `PT` as a signed count, as before.

## Adding a policy

1. Add the enum to `ironplc_container::policy` implementing `BehaviorPolicy`,
   default first. Each alternative names a real target that documents it or
   is observed to do it
   ([ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md) rule 5).
2. Reserve the operation's func_id block in `ironplc_container::builtin` and
   declare the assigned rows in `declare_builtins!`; pin them in the
   wire-format tests and record them in
   [bytecode-instruction-set.md](bytecode-instruction-set.md). For a
   standard function block the VM runs natively, give each alternative an
   `FB_CALL` type id in `ironplc_container::fb_type` instead, keeping the
   block's existing id for the behaviour it already has. An ID the operation
   had before the policy that names no alternative is retired: remove its row
   and its VM handler and bump `FORMAT_VERSION`
   ([ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md),
   its wire-format stability driver).
3. Add the row to the `policies` section of `define_compiler_options!` with
   the alternative each vendor profile selects. The CLI, LSP, MCP and
   `profiles` surfaces follow from `POLICY_DESCRIPTORS`; the CLI needs one
   `clap_policy!` newtype and one `Option` field, which its drift test
   enforces.
4. Lower the field into the operation's `Intrinsic` (or standard function
   block), from the options the analysis ran with, as
   `ironplc_lowering::parse_policy` does, and select the func_id (or type
   id) from it in the emitter.
5. Dispatch in the VM on the decoded ID, in a module of its own.
6. Document the policy on the page for the operation it governs, with the
   result for every alternative and any divergence from a vendor whose
   behavior is undefined; add the trap's `V4xxx` page.

## Adding a target

1. Add the variant to `builtin::str_to_num::Target` at the position the
   table above reserves, and to `Target::ALL`; declare its six rows in
   `declare_builtins!`, pin them in the wire-format test, and record them in
   [bytecode-instruction-set.md](bytecode-instruction-set.md).
2. Give the VM its scan and slot width (`str_to_num::scan`) and its type
   name in `error.rs`.
3. Map the type to the target in codegen's `str_to_num_target`, and register
   the function in the analyzer if it is not.
4. Test end to end at min, max, one past each bound and the shared invalid
   inputs under every policy combination; extend the benchmark group.
5. Document the function's range on the type-conversions page.
