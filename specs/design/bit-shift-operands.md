# Design: Bit Shift Operands

status: implemented
date: 2026-12-25

## Overview

IEC 61131-3 declares `SHL`, `SHR`, `ROL` and `ROR` over `ANY_BIT` with an
`ANY_INT` count, and IronPLC's signatures say the same. This document says
which other operands the four take, under which flags, and what they compute.
[ADR-0082](../adrs/0082-integer-bit-shift-behind-its-own-flag.md) records why.

| Operand | Accepted with | Reported otherwise as |
|---|---|---|
| Value: `BYTE`, `WORD`, `DWORD`, `LWORD` | always | |
| Value: an integer | `--allow-integer-bit-shift` | P4131 |
| Value: `BOOL` | never | P4087 |
| Count: an integer | always | |
| Count: `BYTE`, `WORD`, `DWORD` | `--allow-cross-family-widening` | P4026 |
| Count: `LWORD`, `BOOL` | never | P4026 |

The `rusty`, `codesys` and `twincat` dialects enable both flags. Any other
type is P4026 for either operand.

The flags act where an argument is checked against its parameter
(`intermediates/bit_shift_operand.rs`), not in the signatures, so the
signatures stay the standard's.

## Operands

**REQ-BS-analyzer-001** With `--allow-integer-bit-shift`, `SHL`, `SHR`, `ROL` and `ROR` accept a value of any integer type, and the result has the type of the value.

**REQ-BS-analyzer-002** Without `--allow-integer-bit-shift`, a value of an integer type is reported once, as P4131 at the value.

**REQ-BS-analyzer-003** With `--allow-cross-family-widening`, the four accept a `BYTE`, `WORD` or `DWORD` count; without it, a bit-string count is P4026, and an `LWORD` or `BOOL` count is P4026 either way.

**REQ-BS-analyzer-004** A `BOOL` value is P4087 in every dialect, and a value that is neither a bit string nor an integer is P4026.

## Values

A shift or rotate of an integer moves the bits of its two's-complement
representation within the width of its type, as it moves those of the bit
string of that width, and the result is read back as the integer type.
`SHL(i, 1)` on an `INT` of 16384 is therefore -32768, and `ROR(i, 1)` on an
`INT` of 1 is -32768.

`SHR` differs for a signed integer: which bit fills the vacated position is
visible only for a negative value, and CODESYS documents that result as
depending on the processor. A behavior policy says what it is, trap or fill
with the sign bit, and names the profiles that select each
([behavior policies](behavior-policies.md#sixth-application-shr-of-a-negative-integer)).

As for a bit string, the count is taken modulo the operation width, 32 or 64
bits (REQ-LOW-codegen-089), and for a rotate modulo the width of the type.

A signed integer lowers to the unsigned intrinsic between two conversions,
except for `SHR`, which has a signed intrinsic of its own for each operation
width. An unsigned integer lowers exactly as the bit string of its width does.

**REQ-BS-lowering-001** `SHL`, `ROL` and `ROR` of a signed integer lower to the intrinsic of the bit string of its width, converted back to the signed type and narrowed to its width; `SHR` of a signed integer lowers to `shr_i32` or `shr_i64`.

**REQ-BS-codegen-001** A shift or rotate of an integer gives the value the same operation gives on the bit string of its width, read as the integer type, unless it is `SHR` of a negative value.

**REQ-BS-codegen-002** `SHR` of a negative integer halts the program with `V4011 NegativeShiftRight` under `trap`, and gives the value with its vacated positions filled with the sign bit under `sign-fill`, so `SHR(-8, 1)` is -4 and `SHR(-1, 1)` is -1 at every width.

**REQ-BS-codegen-003** A bit-string count shifts by the unsigned integer it holds.

**REQ-BS-vm-001** Every `SHR_SIGNED_*` builtin shifts a value that is zero or more right by the count modulo the operation width. For a negative value, the `_TRAP` ones trap `V4011 NegativeShiftRight` whatever the count, and the `_SIGN_FILL` ones fill the vacated positions with the sign bit.
