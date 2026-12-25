# Design: What a Pointer May Refer To

status: proposed
date: 2026-12-25

## Overview

CODESYS and TwinCAT treat a pointer as a byte address. A program may point a `POINTER TO BYTE` at a `STRING`, add 1 to it to reach the next character, and compare it with a `DWORD`. In IronPLC a pointer names a whole variable ([ADR and POINTER TO](adr-and-pointer-to.md), [ADR-0017](../adrs/0017-unified-data-region.md), [ADR-0046](../adrs/0046-flat-variable-table-for-function-calls.md)), and an access through it reads or writes the variable as if it had the pointer's type. When the two types are stored differently, the access corrupts memory:

```iecst
PROGRAM main
VAR
   s : STRING(10) := 'abc';
   p : POINTER TO BYTE;
   b : BYTE;
END_VAR
p := ADR(s);
b := p^;        (* the string's header, not 'a' *)
p^ := 16#41;    (* s is no longer a valid string *)
END_PROGRAM
```

This document gives the rule that stops the corruption, which every option needs, and compares three options for what a pointer may do beyond it:

- **A. Refuse.** A pointer refers to a variable of its own type. Anything else is reported as not supported.
- **B. Same stored form.** A pointer may also view a variable of another type that is stored the same way, such as a `REAL` as a `DWORD`.
- **C. Byte offset.** A pointer names a variable and a byte in it, so arithmetic and walking a string work, and every access is checked against the variable's size.

One rule holds for all of them: **an access outside the variable a pointer names traps, or does not compile. It never reads or writes another variable.**

Which variable a pointer names is a separate matter, and in two cases it is not the one the program means: a pointer kept after the call whose variable it names ([below](#adr-of-a-functions-input)), and a pointer to a field of a function block, which names a copy that every instance shares ([issue 2120](https://github.com/ironplc/ironplc/issues/2120)). No option changes the second.

## What programs need

The OSCAT Basic 3.31 library, checked with the `twincat` dialect, reports 132 errors in 45 files:

| Pattern | Errors |
|---|---|
| Pointer arithmetic, mostly `pt := pt + 1` over a string's bytes | 48 |
| A pointer to one type given a pointer to another, or a pointer kept in a `DWORD` | 44 |
| `ADR` of a function's input | 32 |
| A pointer compared with a `DWORD` or another pointer | 7 |
| A pointer to `ARRAY[0..n]` where `ARRAY[1..n]` is expected | 1 |

The counts are of errors, not of files that would then compile. A file can have several of them, and fixing one can uncover another.

## What the vendors document

CODESYS documents [ADR](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_operator_adr.html), [pointers](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_datatype_pointer.html) and [references](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_datatype_reference.html), and Beckhoff documents [ADR](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529015179.html), [pointers](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529453451.html) and [references](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529458827.html) for TwinCAT.

- **Address.** `ADR` gives a 32-bit or 64-bit address. It may be assigned to a pointer, a `DWORD` (on 32-bit systems), an `LWORD` or an `__XWORD`.
- **Arithmetic.** Adding to a pointer counts bytes: `p[i]` is `(p + i * SIZEOF(INT))^` for a `POINTER TO INT`. The difference of two pointers is a `DWORD`, on 64-bit systems too.
- **Assigning between pointer types.** The reference pages of both vendors say that the compiler checks that the base types of two references match, and that this "is not checked in the case of pointers". So such an assignment is valid in both, and refusing it is a limit of IronPLC, not a mistake in the program.
- **`ADR` of an input.** Both vendors say that a pointer to an input counts as a write access, that the compiler warns ("not a valid assignment target"), and that the program should copy the input first. CODESYS says this of an "I/O input" and Beckhoff of an "allocated input variable", which reads as an input of the controller (`AT %I*`), not of a function. Neither says what `ADR` of a function's input may do.
- **Keeping an address.** CODESYS warns not to return a pointer to a variable of a function or method to the caller, or assign one to a global variable.
- **Run-time checks.** In both, an application can supply a `CheckPointer` function that checks each access, so a run-time check of a pointer is familiar to these users.

## The rule every option needs

**A pointer or reference may be bound to a variable only when what it refers to and the variable have the same stored form.** Anything else is refused (P2032), whichever flags are on. `--allow-ref-type-punning` lets the elementary types differ within that limit; without it they must be the same.

Two types have the same stored form when each value one can hold is, unchanged, a value of the other. On the bytecode VM an elementary value fills a 64-bit slot whatever its type. An 8-bit or 16-bit value is extended by its own type's sign, so types of the same size do not always qualify:

| Stored form | Types |
|---|---|
| 32 bits | `DINT`, `UDINT`, `DWORD`, `REAL`, `TIME`, `DATE`, `TOD`, `DT` |
| 64 bits | `LINT`, `ULINT`, `LWORD`, `LREAL`, and the long time and date types |
| 16 bits, zero-extended | `UINT`, `WORD` |
| 8 bits, zero-extended | `USINT`, `BYTE` |
| A form of its own | `INT`, `SINT`, `BOOL` |

An `INT` holding -1 read through a `POINTER TO WORD` gives a `WORD` larger than `16#FFFF`, and `16#FF` written into a `BOOL` gives a value that is equal to neither `TRUE` nor `FALSE`. That is why `INT` and `WORD`, or `BOOL` and `BYTE`, are not one form.

The 32-bit row needs every 32-bit value to fill the upper half of its slot the same way. A `REAL` has to follow the integers here: if its upper half is zero instead, a negative `REAL` read as a `DWORD`, converted to `DINT` and then to `LINT`, comes out positive.

For the other types:

- **Array.** The elements have the same stored form and the pointer's array has no more elements than the variable. The bounds may differ: `ARRAY[0..1]` may view `ARRAY[1..2]`. A pointer to a longer array is refused, because the index is checked against the pointer's bounds and so can reach the next variable.
- **String.** The encoding is the same. The capacity may differ, provided that a store through the pointer stops at the variable's own capacity, which the string's header holds. `POINTER TO STRING` is the usual way to point at a string of any length, and a store through it must not run on into the next variable. Strings in an array are the exception: their capacity must match, because it sets the distance between them.
- **Structure, function block, enumeration, subrange.** Only the same type.
- **Pointer or reference.** Only the same type at every level. Viewing a pointer as a `DWORD`, or as a pointer to another type, lets a program store a reference that names no variable, or one that names a variable of another type ([issue 2527](https://github.com/ironplc/ironplc/issues/2527)).

The rule covers every way a pointer gets its value: an assignment, an initial value, `REF=`, the result of a function or method, and an output (`fb(q => p)`). It holds in every dialect, because three of these corrupt memory even where type punning is off: an array type written in place, which has no name to compare (`POINTER TO ARRAY[0..3] OF DINT` bound to an `ARRAY[0..1] OF DINT`), a function's or method's result, and an output.

An argument to a call already needs exactly the parameter's type (P4026), which is stricter.

## Option A: refuse

`--allow-ref-type-punning` and `--allow-ref-arithmetic` are removed, and a pointer refers only to a variable of its own type. The messages for a pointer to another type (P2032), arithmetic (P2033) and ordering (P2035) say that IronPLC does not support it, since the program is valid for the product it was written for.

| | |
|---|---|
| **OSCAT patterns** | None. |
| **Bounds checks** | No change. An array pointer's bounds never exceed its variable's, so the check of the index is enough. |
| **Bytecode verifier** | The proposed rule R0303, which says that a reference's type matches its variable's, holds for every program. |
| **Other backends** | No change. A reference is always a typed address of a whole variable. |
| **Size** | Small: the dialects' flags, the reference rule in the analyzer, the messages, and documentation. |

It also stops programs that work today, such as a `REAL` read as a `DWORD`.

## Option B: same stored form

The rule above, with `--allow-ref-type-punning` allowing exactly the pairs in its table. The `twincat` dialect enables the flag too, since TwinCAT programs use the same idiom, and an argument to a call is judged by the same rule as an assignment. Arithmetic is refused as in option A.

| | |
|---|---|
| **OSCAT patterns** | The part of the 44 that views a value as another type of the same form, such as a `REAL` as a `DWORD`. The counts above do not separate that part. A pointer to a string's bytes, a `BYTE` pointer used as a `DWORD` pointer, and a pointer kept in a `DWORD` stay errors. The one array with other bounds is accepted. |
| **Bounds checks** | No change, for the same reason as option A. |
| **Bytecode verifier** | R0303 compares stored forms instead of types. |
| **Other backends** | Small. The pairs are fixed by the language rule, not by each backend, so a program is valid for all of them or for none. A backend that stores each type at its own width would allow `INT` as `WORD` too, and gives that up so that programs mean the same everywhere. |
| **Size** | Small beyond the rule itself: the `twincat` dialect, the check of a call's arguments, and documentation. |

`INT` as `WORD` could be added only by giving the VM a pointer that knows its variable's type, which is most of option C.

## Option C: a pointer with a byte offset

A pointer holds two things: **which variable** it was taken from, and **an address** in it. Arithmetic changes the address and never the variable.

```
 63            48 47            32 31                              0
+----------------+----------------+---------------------------------+
|    reserved    |    variable    |        32-bit address           |
+----------------+----------------+---------------------------------+
```

The compiler lists in an *object table* each variable whose address the program takes: where it is stored, how many bytes it has, and how its bytes map to storage. Taking the address of a `VAR_IN_OUT` takes the address of the caller's variable, so the variables passed there are listed too. An array is one entry, so a pointer may move between its elements. A field of a structure or a function block is an entry of its own, so a pointer to it cannot reach the next field.

The compiler also gives each entry a range of 32-bit addresses that does not overlap another's. The table is what a pointer needs in order to know its limits. Ordinary variables keep the storage they have.

`NULL` has address 0 and names no variable. Adding to it changes the address, but it still names no variable, so an access through it always traps.

### What operations mean

- `p + n` and `p - n` add bytes to the address. The result may lie outside the variable; using it for an access traps.
- `p - q` is a `DWORD`, the difference of the addresses.
- `p = q`, `p < q` and the like compare the addresses.
- A pointer assigned to a `DWORD`, or compared with one, gives its 32-bit address. So `last := p + n` with `last` a `DWORD`, then `p <= last`, works.
- A `DWORD` assigned to a pointer is refused. The number no longer says which variable it came from, so an access could not be checked.
- `p^` of an elementary type reads or writes as many bytes as the type has, low byte first. It traps unless all of them are in the variable.
- `p^` of a string type needs a string variable of the same encoding, and traps on any other. It reads from the address to the string's end. A store stops where the variable's capacity ends, as an ordinary store to a string does.
- `ADR(a[i])` is the address of the element, and `p[i]` is `(p + i * SIZEOF(T))^`, as in CODESYS and TwinCAT ([issue 2532](https://github.com/ironplc/ironplc/issues/2532)).

A pointer to an array longer than its variable, such as `POINTER TO ARRAY[0..32000] OF BYTE`, becomes safe, because an index past the variable's real end traps. An argument to a call follows the same rules as an assignment, since most of these pointers are passed to functions.

### Which variables have bytes

- **An elementary value** has the bytes of its type. Writing one byte of a `DWORD` leaves the other three alone, and the VM extends the result by the variable's own type, so `INT` as `WORD` works. A `BOOL` is one byte: any byte but zero, read or written, is `TRUE`.
- **An array of elementary values** has its elements' bytes one after another, although the VM stores each element in a slot of its own.
- **A string** of capacity `n` has its characters and a terminating zero, `n + 1` bytes for a `STRING`. Its length is the position of the first zero. So writing a zero shortens it, and writing past its end and then filling the gap lengthens it. Writing anything but zero in the last byte traps, since the string would have no end.

  How a string is stored does not change. Its characters are already bytes, one after another, behind a header that holds its length. The zero is not stored: a read of the byte after the text gives 0, and a write through a pointer first puts a zero there, then updates the length in the header. Stores that do not go through a pointer never look past the length, so they stay as they are.
- **A structure, a function block, a pointer and an enumeration** have no bytes a program can see. A pointer to one may be bound only to its own type, and an access traps unless the address is the start of a variable or an array element of that type. Their layout in memory is a separate decision, and giving a pointer bytes would let a program make one up.

| | |
|---|---|
| **OSCAT patterns** | The arithmetic (48), the comparisons (7), the array bounds (1), and of the 44 every one that does not turn a `DWORD` back into a pointer or view a structure. The counts above do not show whether any does. |
| **Bounds checks** | Stronger than in A and B, where a pointer is checked only against the program's storage as a whole. Each access is checked against its own variable. An array index is checked against the pointer's bounds and then against the variable. A new trap reports an access outside the variable; it is a fault in the program, so it is a `V4` code. |
| **Bytecode verifier** | R0303 cannot hold, because the type behind a pointer is known only at run time; the run-time check replaces it. The verifier gains the checks that make the table safe to rely on: each entry lies inside the storage it names, and each pointer instruction names a known type. The table needs those checks when a program is loaded, even if no other verifier rule runs then. |
| **Other backends** | The largest cost. The lowered program needs operations for pointer addition, difference and comparison, and for a load and a store of a type through a pointer, each with the one meaning above. Every backend must trap on the same accesses, so a bare machine address is not enough: it carries the variable's limits beside the address, or uses the same table. It must also give strings the same bytes and the same length rule, whatever its own layout is. |
| **Size** | Large: the analyzer, the lowered program and lowering, code generation, the container format (a new version, with the table), the VM, the debugger's view of a pointer, and documentation. |

One cost falls on programs that use no arithmetic: an access through any pointer looks up the table. It has not been measured.

## Comparison

| | A. Refuse | B. Same stored form | C. Byte offset |
|---|---|---|---|
| OSCAT errors it can remove, of the 100 not about `ADR` of an input | 0 | Some of the 44, and the 1 about array bounds | Up to 100 |
| Walk a string by pointer | No | No | Yes |
| `REAL` as `DWORD` | No | Yes | Yes |
| Access outside the variable | Does not compile, or the array index traps | Does not compile, or the array index traps | Traps |
| Verifier rule R0303 | Holds | Compares stored forms | Replaced by a run-time check |
| Work for each other backend | None | None beyond the rule | Pointer operations, limits and string bytes |
| Container format | Same | Same | New version |
| Size | Small | Small | Large |

**Recommendation: option C, limited to elementary values, arrays of them, and strings.** Most of what OSCAT needs is walking a buffer byte by byte, and neither A nor B gives any of that. B is the place to stop if walking a string is not a goal. The rule that stops the corruption is part of every option, and C widens what it accepts without undoing it.

## `ADR` of a function's input

This is a separate choice, and 32 of the 132 errors depend on it under every option.

A function's inputs and local variables exist only during the call. P2029 refuses `ADR` of an input, except with `--allow-ref-stack-variables`, which turns the check off. The two directions pull apart: [issue 2122](https://github.com/ironplc/ironplc/issues/2122) shows that P2029 misses a function's locals, a method's variables and `VAR_IN_OUT`, and asks for more to be refused, while OSCAT takes the address of an input and uses it before the function returns.

The danger is not taking the address but keeping it. On the bytecode VM a kept pointer reads whatever a later call stored there; on a backend with a real stack it reads freed memory. So the options are:

1. **Refuse the address**, and extend that to the variables issue 2122 lists. Simple and safe. The 32 errors stay.
2. **Refuse letting it escape.** `ADR` of any variable that lives only during the call is allowed, and the pointer may be held only in a variable that also lives only during the call. Storing it in the result, an output, a `VAR_IN_OUT`, a global, a field, or through another pointer is P2029. So is passing it to a function that itself lets that parameter escape. This refuses what the CODESYS page warns against and nothing else.
3. **Allow it unchecked**, as `--allow-ref-stack-variables` does. A kept pointer is wrong without any message.

**Recommendation: 2, in every dialect, replacing the flag.** It closes the gaps in issue 2122 by the same rule that lets the OSCAT pattern through. Its cost is that the analyzer must follow a pointer through assignments and calls, and refuses a program when it cannot tell. It also refuses a function that returns the address of its own `VAR_IN_OUT`, which REQ-PTR-codegen-531 requires today; that requirement would have to change, or `VAR_IN_OUT` be excepted because the variable belongs to the caller.

## Open questions

The rules of the chosen option get requirement IDs when it is chosen; this comparison has none.

- Whether OSCAT turns a `DWORD` back into a pointer, or views a structure as bytes. Option C refuses both, and the counts above do not show it.
- How the 44 mismatched pointers divide between same-form pairs, string bytes, wider or narrower views, and pointers kept in a `DWORD`.
- What the vendors' compilers do with `ADR` of a function's input. The pages do not say; compiling a small program with each would.
- What `ADR` gives for a field of an array's element (`a[i].x`), which has no single place at compile time. Refusing it is the safe start.
