# Design: Pointers and the Bytes of a Value

status: proposed
date: 2026-12-26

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
- **B. Same size.** A pointer may also view a variable as another elementary type of the same size, such as a `REAL` as a `DWORD`.
- **C. Byte offset.** A pointer names a variable and a byte in it, so arithmetic, walking a string and copying bytes with `MEMCPY` work, and every access is checked against the variable.

One rule holds for all of them: **an access outside the variable a pointer names traps, or does not compile. It never reads or writes another variable.**

Which variable a pointer names is a separate matter, and in two cases it is not the one the program means: a pointer used after the call whose variable it names ([below](#a-pointer-to-a-variable-that-lives-only-during-a-call)), and a pointer to a field of a function block, which names a copy that every instance shares ([issue 2120](https://github.com/ironplc/ironplc/issues/2120)). No option changes the second.

A pointer is not the only way a program reads a variable as another type. A union does it ([ADR-0073](../adrs/0073-a-union-is-a-type-of-the-lowered-program.md), proposed), and so does a copy with `MEMCPY`. This design gives all three one answer to the question underneath them: [what the bytes of a value are](#the-bytes-of-a-value).

## What programs need

Two bodies of code set the target.

The OSCAT Basic 3.31 library, checked with the `twincat` dialect, reports 132 errors in 45 files:

| Pattern | Errors |
|---|---|
| Pointer arithmetic, mostly `pt := pt + 1` over a string's bytes | 48 |
| A pointer to one type given a pointer to another, or a pointer kept in a `DWORD` | 44 |
| `ADR` of a function's input | 32 |
| A pointer compared with a `DWORD` or another pointer | 7 |
| A pointer to `ARRAY[0..n]` where `ARRAY[1..n]` is expected | 1 |

The counts are of errors, not of files that would then compile. A file can have several of them, and fixing one can uncover another.

TcUnit 1.3.1, which the TwinCAT work aims to run without changing it ([TcUnit support](tcunit-support.md)), uses:

- pointers (`POINTER TO`, `ADR`, `^`), `MEMCPY` and `SIZEOF`;
- `ANY` parameters, and a union with string members that it fills with `ADR` and `MEMCPY` (ADR-0073);
- `{attribute 'pack_mode'}`, which sets how a structure's fields are packed.

These come from those two records. TcUnit's source was not read for this document.

So an option is judged by OSCAT's five patterns and by one more: copying bytes from one variable to another.

## What the vendors document

CODESYS documents [ADR](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_operator_adr.html), [pointers](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_datatype_pointer.html), [references](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_datatype_reference.html) and [`pack_mode`](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_pragma_attribute_pack_mode.html). Beckhoff documents [ADR](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529015179.html), [pointers](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529453451.html), [references](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529458827.html), [alignment](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/3539428491.html) and [`pack_mode`](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529746059.html) for TwinCAT.

- **Address.** `ADR` gives a 32-bit or 64-bit address. It may be assigned to a pointer, a `DWORD` (on 32-bit systems), an `LWORD` or an `__XWORD`. TwinCAT also has `PVOID`, a pointer with no type, and recommends it for the result of `ADR`.
- **Arithmetic.** Adding to a pointer counts bytes: `p[i]` is `(p + i * SIZEOF(INT))^` for a `POINTER TO INT`. The difference of two pointers is a `DWORD`, on 64-bit systems too.
- **Assigning between pointer types.** The reference pages of both vendors say that the compiler checks that the base types of two references match, and that this "is not checked in the case of pointers". So such an assignment is valid in both, and refusing it is a limit of IronPLC, not a mistake in the program.
- **`ADR` of an input.** Both vendors say that a pointer to an input counts as a write access, that the compiler warns ("not a valid assignment target"), and that the program should copy the input first. CODESYS says this of an "I/O input" and Beckhoff of an "allocated input variable", which reads as an input of the controller (`AT %I*`), not of a function. Neither says what `ADR` of a function's input may do.
- **Keeping an address.** CODESYS warns not to return a pointer to a variable of a function or method to the caller, or assign one to a global variable.
- **Run-time checks.** In both, an application can supply a `CheckPointer` function that checks each access, so a run-time check of a pointer is familiar to these users.
- **Structure layout.** TwinCAT 3 places a value at a multiple of its own size, up to 8 bytes, and pads a structure to a multiple of its largest member's. It does not initialize the padding. `{attribute 'pack_mode'}` sets the limit to 1, 2, 4 or 8 bytes in both products, and strings are always at byte addresses. Without the attribute, CODESYS "typically uses pack mode 4 or 8, depending on the device description".

## The bytes of a value

Reading a variable as another type means something only once each value has bytes. ADR-0073 gives the rule for a union's elementary members, and leaves strings, arrays and structures for a later decision. This design uses that rule for pointers and `MEMCPY` too, and extends it to the rest:

| Value | Its bytes |
|---|---|
| Integer, bit string, real, time, date | The value as its type represents it, low byte first (ADR-0073) |
| `BOOL` | One byte, 1 or 0. A byte that is not 0 reads as `TRUE` (ADR-0073) |
| Array | Its elements' bytes one after another, the last subscript changing fastest |
| `STRING(n)` | `n + 1` bytes: the characters, then a zero. The first zero ends the string |
| `WSTRING(n)` | `2 * (n + 1)` bytes: 16-bit characters, low byte first, then a zero character |
| Structure | Its fields in order, with the padding described below |
| Union | Its members' bytes, each starting at the union's first byte (ADR-0073) |
| Enumeration, subrange | The bytes of its underlying type |

`SIZEOF` already gives these sizes for every row but a structure, which it reports as not implemented (REQ-LOW-lowering-103). The structure row gives it that size.

A structure is laid out as TwinCAT 3 and the `pack_mode` pages describe. An elementary field lies at a multiple of its own size, or of the packing limit when that is smaller. A string lies at any byte. An array or a nested structure lies where its largest elementary part would. The structure is padded at its end to the same multiple. A padding byte reads 0 and a write to it is dropped, so two structures with equal fields have equal bytes.

The packing limit is 8 bytes, as in TwinCAT 3, unless `{attribute 'pack_mode'}` sets another. CODESYS takes 4 or 8 from the device, so the default is a candidate for a behavior policy ([ADR-0049](../adrs/0049-behavior-policies-selected-at-compile-time.md)).

Three kinds of value have **no bytes a program can read or change**: a pointer or reference, a function block instance, and an interface value. A program that could write their bytes could make up a pointer to anything. Copying one whole, onto a variable of the same type, is the one access allowed. Any other traps.

Two rules keep a write through bytes from breaking what the rest of the compiler relies on:

- A write that leaves an enumeration or a subrange holding a value its type does not have traps.
- A write into a `BOOL` variable stores 1 for any byte that is not 0. A union keeps the byte as written; a `BOOL` variable keeps only whether it was 0.

How a backend holds a value is its own business. The bytes are what a program sees through a pointer, a union or `MEMCPY`: a backend that holds an `INT` in a 64-bit slot gives the same two bytes as one that holds it in two.

Option A needs none of this. Option B needs the first two rows. Option C needs all of it.

## The rule every option needs

**A pointer or reference may be bound to a variable only when what it refers to and the variable are held the same way.** Anything else is refused (P2032), whichever flags are on. `--allow-ref-type-punning` lets the elementary types differ within that limit; without it they must be the same.

By their bytes, any two elementary types of the same size could view each other. The bytecode VM cannot honour every such pair yet. It holds an elementary value in a 64-bit slot, and extends an 8-bit or 16-bit value by its own type's sign. A store through a pointer writes the slot the way the pointer's type holds it, because the store does not know the variable's type. So until a pointer knows its variable, which options B and C add, the rule allows only the pairs that are held identically:

| Held as | Types |
|---|---|
| 32 bits | `DINT`, `UDINT`, `DWORD`, `REAL`, `TIME`, `DATE`, `TOD`, `DT` |
| 64 bits | `LINT`, `ULINT`, `LWORD`, `LREAL`, and the long time and date types |
| 16 bits, zero-extended | `UINT`, `WORD` |
| 8 bits, zero-extended | `USINT`, `BYTE` |
| A form of its own | `INT`, `SINT`, `BOOL` |

An `INT` holding -1 read through a `POINTER TO WORD` gives a `WORD` larger than `16#FFFF`, and `16#FF` written into a `BOOL` gives a value that is equal to neither `TRUE` nor `FALSE`. That is why `INT` and `WORD`, or `BOOL` and `BYTE`, are not in one row.

The 32-bit row needs every 32-bit value to fill the upper half of its slot the same way. A `REAL` has to follow the integers here: if its upper half is zero instead, a negative `REAL` read as a `DWORD`, converted to `DINT` and then to `LINT`, comes out positive.

For the other types:

- **Array.** The elements are held the same way and the pointer's array has no more elements than the variable. The bounds may differ: `ARRAY[0..1]` may view `ARRAY[1..2]`. A pointer to a longer array is refused, because the index is checked against the pointer's bounds and so can reach the next variable.
- **String.** The encoding is the same. The capacity may differ, provided that a store through the pointer stops at the variable's own capacity, which the string's header holds. `POINTER TO STRING` is the usual way to point at a string of any length, and a store through it must not run on into the next variable. Strings in an array are the exception: their capacity must match, because it sets the distance between them.
- **Structure, function block, enumeration, subrange.** Only the same type.
- **Pointer or reference.** Only the same type at every level. Viewing a pointer as a `DWORD`, or as a pointer to another type, lets a program store a reference that names no variable, or one that names a variable of another type ([issue 2527](https://github.com/ironplc/ironplc/issues/2527)).

### One judgement for every store

IronPLC has one relation that decides whether a value may be stored in a variable. An assignment, an output of a call and an input of a call all ask it ([Implicit Conversions](implicit-conversions.md)), so that the three cannot be judged differently. It does not judge a reference. Each statement that can store a reference has a check of its own instead, and three cases get past them, even where type punning is off:

- an array type written in place, which has no name to compare (`POINTER TO ARRAY[0..3] OF DINT` bound to an `ARRAY[0..1] OF DINT`);
- the result of a function or method;
- an output (`fb(q => p)`).

Each of the three can write to another variable. The rule above therefore belongs in that one relation. It then holds in every dialect and for every way a reference is stored: an assignment, an initial value, `REF=`, a result and an output, and any way added later.

An argument to a call already needs exactly the parameter's type (P4026), which is stricter.

## Option A: refuse

`--allow-ref-type-punning` and `--allow-ref-arithmetic` are removed, and a pointer refers only to a variable of its own type. The messages for a pointer to another type (P2032), arithmetic (P2033) and ordering (P2035) say that IronPLC does not support it, since the program is valid for the product it was written for.

| | |
|---|---|
| **OSCAT patterns** | None. |
| **`MEMCPY`** | Cannot be supported: no value has bytes. |
| **Bounds checks** | No change. An array pointer's bounds never exceed its variable's, so the check of the index is enough. |
| **Bytecode verifier** | The proposed rule R0303, which says that a reference's type matches its variable's, holds for every program. |
| **Other backends** | No change. A reference is always a typed address of a whole variable. |
| **Size** | Small: the dialects' flags, the store relation in the analyzer, the messages, and documentation. |

It also stops programs that work today, such as a `REAL` read as a `DWORD`.

## Option B: same size

A pointer may view an elementary variable as another elementary type of the same size, and an array of one as an array of the other. An access means what an access to a union member means: the pointer's type reads the variable's bytes. So `INT` as `WORD` and `BYTE` as `BOOL` work, beside the pairs in the table above.

`--allow-ref-type-punning` allows it. The `twincat` dialect enables the flag too, since TwinCAT programs use the same idiom, and an argument to a call is judged by the same rule as an assignment. Arithmetic is refused as in option A.

To honour every same-size pair, a store through a pointer has to leave the variable held the way its own type holds it. So `ADR` records how its variable is held, in a few of the bits a reference does not use, and the store follows that. A read keeps the bytes of the pointer's type and extends them as that type does, as a read of a union member does.

| | |
|---|---|
| **OSCAT patterns** | The part of the 44 that views a value as another type of the same size, such as a `REAL` as a `DWORD`. The counts above do not separate that part. A pointer to a string's bytes, a `BYTE` pointer used as a `DWORD` pointer, and a pointer kept in a `DWORD` stay errors. The one array with other bounds is accepted. |
| **`MEMCPY`** | Cannot be supported: only elementary values have bytes, and a pointer does not know its variable's size. |
| **Bounds checks** | No change, for the same reason as option A. |
| **Bytecode verifier** | R0303 compares sizes instead of types. |
| **Other backends** | Small. The pairs follow from the bytes of a value, so every backend gives the same result. A backend that holds each type at its own width needs only a load and a store of the pointer's type. |
| **Size** | Medium: how a reference records its variable, the load and the store through a pointer in each backend, the `twincat` dialect, the check of a call's arguments, and documentation. |

## Option C: a pointer with a byte offset

A pointer holds **which variable** it was taken from and **an address** in it. Arithmetic changes the address and never the variable. A third part, the call, is for a variable that [lives only during a call](#a-pointer-to-a-variable-that-lives-only-during-a-call).

```
 63            48 47            32 31                              0
+----------------+----------------+---------------------------------+
|      call      |    variable    |        32-bit address           |
+----------------+----------------+---------------------------------+
```

The compiler lists in an *object table* each variable whose address the program takes: where it is stored, how many bytes it has, how its bytes map to storage, and, for a variable that lives only during a call, which function it belongs to. Taking the address of a `VAR_IN_OUT` takes the address of the caller's variable, so the variables passed there are listed too.

A whole array or structure is one entry. `ADR(a[i])` and `ADR(s.x)` name that entry, at the address of the element or the field. So a pointer may move between the elements and fields of one variable, and never out of it. A field of a function block is a variable of its own.

The compiler also gives each entry a range of 32-bit addresses. The ranges do not overlap, and at least one unused address lies between two of them, so the address one past the end of a variable is never the start of another. The table is what a pointer needs in order to know its limits.

`NULL` has address 0 and names no variable. Adding to it changes the address, but it still names no variable, so an access through it always traps.

### What operations mean

- `p + n` and `p - n` add bytes to the address. The result may lie outside the variable; using it for an access traps.
- `p - q` is a `DWORD`, the difference of the addresses.
- `p = q`, `p < q` and the like compare the addresses.
- A pointer assigned to a `DWORD`, or compared with one, gives its 32-bit address. So `last := p + n` with `last` a `DWORD`, then `p <= last`, works.
- A `DWORD` assigned to a pointer is refused. The number no longer says which variable it came from, so an access could not be checked.
- `p^` of an elementary type reads or writes that type's bytes at the address. It traps unless all of them are in the variable.
- `p^` of a structure type, and `p^.x`, read or write the bytes of the structure, or of its field, at the address. So a structure can be laid over a buffer of bytes.
- `p^` of a string type needs a string variable of the same encoding, and traps on any other. It reads from the address to the string's end. A store stops where the variable's capacity ends, as an ordinary store to a string does.
- `ADR(a[i])` is the address of the element, and `p[i]` is `(p + i * SIZEOF(T))^`, as in CODESYS and TwinCAT ([issue 2532](https://github.com/ironplc/ironplc/issues/2532)).
- `MEMCPY(dest, src, n)` copies `n` bytes, and traps unless the `n` bytes at each address lie inside one variable. `MEMSET` and `MEMCMP` are checked the same way. They are library functions, and [TcUnit support](tcunit-support.md) lists `MEMCPY` among those its compatibility libraries need. This design gives them the bytes and the limits; how they are declared is a separate design.
- A `PVOID` is a pointer with no type. It can be passed, compared, and assigned to and from any pointer, and it cannot be followed. [ADR and POINTER TO](adr-and-pointer-to.md) left the name out until a library needed it, and a function that copies from any pointer does.

A pointer to an array longer than its variable, such as `POINTER TO ARRAY[0..32000] OF BYTE`, becomes safe, because an index past the variable's real end traps. An argument to a call follows the same rules as an assignment, since most of these pointers are passed to functions.

### How the bytecode VM gives a variable its bytes

The VM holds every array element and structure field in an 8-byte slot ([ADR-0026](../adrs/0026-structure-memory-layout.md)). There are two ways to give such a variable the bytes above:

| | Translate on access | Store packed |
|---|---|---|
| **What changes** | An access through a pointer, and a copy, map each byte to the slot that holds it. Storage and every other access stay as they are | Arrays and structures are stored as their bytes: ADR-0026's packed layout, which is option D of ADR-0073. Every load and store of an element or a field changes |
| **Run-time cost** | Paid by accesses through a pointer and by copies only | A byte access is direct, and an array of `BYTE` takes an eighth of the memory |
| **A variable in a slot of its own** | Its bytes are read from the slot and written back into it | Still translated, or moved into memory when its address is taken |
| **A union with a string or array member** | That union alone is stored as its bytes | Follows from the layout |
| **Padding in a structure** | Has no storage | Is stored, so a write to it has to be skipped |
| **Size** | Within option C | A change to every array and structure path, beside option C |

A program gives the same results either way, because the bytes are the same. This design translates on access.

How a string is stored does not change. Its characters are already bytes, one after another, behind a header that holds its length. The zero is not stored: a read of the byte after the text gives 0, and a write through a pointer first puts a zero there, then updates the length in the header. So writing a zero shortens the string, and writing over the zero lengthens it to the next one. Writing anything but zero in the last of the `n + 1` bytes traps, since the string would have no end. Stores that do not go through a pointer never look past the length, so they stay as they are.

| | |
|---|---|
| **OSCAT patterns** | The arithmetic (48), the comparisons (7), the array bounds (1), and of the 44 every one that does not turn a `DWORD` back into a pointer. The counts above do not show whether any does. |
| **`MEMCPY`** | A checked copy of bytes. The bytes of strings, arrays and structures are also the rule ADR-0073 needs for the union members it leaves for later. |
| **Bounds checks** | Stronger than in A and B, where a pointer is checked only against the program's storage as a whole. Each access is checked against its own variable. An array index is checked against the pointer's bounds and then against the variable. A new trap reports an access outside the variable; it is a fault in the program, so it is a `V4` code. |
| **Bytecode verifier** | R0303 cannot hold, because the type behind a pointer is known only at run time; the run-time check replaces it. The verifier gains the checks that make the table safe to rely on: each entry lies inside the storage it names, and each pointer instruction names a known type. The table needs those checks when a program is loaded, even if no other verifier rule runs then. |
| **Other backends** | The largest cost. The lowered program needs operations for pointer addition, difference and comparison, for a load and a store of a type through a pointer, and for a copy of bytes, each with the one meaning above. Every backend must trap on the same accesses, so a bare machine address is not enough: it carries the variable's limits beside the address, or uses the same table. It must also give each value the bytes above, whatever its own layout is. |
| **Size** | Large: the analyzer, the lowered program and lowering, code generation, the container format (a new version, with the table), the VM, the debugger's view of a pointer, the layout of structures, and documentation. |

One cost falls on programs that use no arithmetic: an access through any pointer looks up the table. It has not been measured.

## One type of reference or two

Options A and B leave a reference what it is. Option C does not, and the choice it forces is not about pointers alone. `REF_TO INT` and `POINTER TO INT` are one type, and [ADR-0069](../adrs/0069-a-references-kind-is-part-of-its-type.md) (proposed) keeps them one while leaving open "whether CODESYS pointers ever need a kind of their own". So a `REF_TO INT` can be assigned a `POINTER TO INT` that arithmetic has moved.

1. **One type.** Every reference has option C's form. What a program may do with one is still decided by the flags: without `--allow-ref-arithmetic` and `--allow-ref-type-punning` a program cannot move a reference or view another type through it. Every reference in such a program names a variable, an element or a field of its own type, so the run-time check cannot fail and a backend may leave it out. The cost is that R0303 is replaced for every reference, standard ones included.
2. **A pointer type of its own.** Only `POINTER TO` has a byte offset. `REF_TO` and `REFERENCE TO` stay typed references to a whole variable, and R0303 holds for them. The cost is a second kind of reference, which amends ADR-0069, and rules between the two: a reference converts to a pointer freely, and a pointer converts to a reference only with a run-time check that it names the start of a variable of that type. The `rusty` dialect allows arithmetic on `REF_TO`, so there `REF_TO` would be the pointer kind.

**Recommendation: one type.** It needs no rules between two kinds, and a program that uses no pointer arithmetic keeps the guarantee it has today, by what its flags allow instead of by a second type.

## Comparison

| | A. Refuse | B. Same size | C. Byte offset |
|---|---|---|---|
| OSCAT errors it can remove, of the 100 not about a call's variables | 0 | Some of the 44, and the 1 about array bounds | Up to 100 |
| Walk a string by pointer | No | No | Yes |
| `REAL` as `DWORD` | No | Yes | Yes |
| Copy bytes with `MEMCPY`, as TcUnit does | No | No | Yes |
| Access outside the variable | Does not compile, or the array index traps | Does not compile, or the array index traps | Traps |
| A pointer used after its call returns | Compile-time rule only | Compile-time rule only | Can trap |
| Verifier rule R0303 | Holds | Compares sizes | Replaced by a run-time check, for every reference |
| Work for each other backend | None | A load and a store of the pointer's type | Pointer operations, limits, and the bytes of each value |
| Container format | Same | Same layout; a reference gains bits | New version |
| Size | Small | Medium | Large |

**Recommendation: option C, with one type of reference and bytes translated on access.** Most of what OSCAT needs is walking a buffer byte by byte, and TcUnit needs to copy bytes between variables; neither A nor B gives any of that. B is the place to stop if neither is a goal. The rule that stops the corruption is part of every option, and C widens what it accepts without undoing it.

## A pointer to a variable that lives only during a call

This is a separate choice, and 32 of the 132 OSCAT errors depend on it under every option.

A function's inputs, outputs and local variables exist only during the call, and so do a method's, and any `VAR_TEMP`. P2029 refuses `ADR` of a function's input. `--allow-ref-stack-variables`, which `codesys` and `rusty` enable, turns that check off. Two needs pull apart: [issue 2122](https://github.com/ironplc/ironplc/issues/2122) shows that P2029 misses a function's locals, a method's variables and `VAR_IN_OUT`, and asks for more to be refused, while OSCAT takes the address of an input and uses it before the function returns.

The danger is not taking the address but using it after the call. On the bytecode VM such a pointer reads whatever a later call left there; on a backend with a real stack it reads freed memory. So the options are:

1. **Refuse the address**, and extend that to the variables issue 2122 lists. Simple and safe. The 32 errors stay.
2. **Refuse letting it escape**, at compile time. `ADR` of such a variable is allowed, and the pointer may be held only in a variable that also lives only during the call. Storing it in the result, an output, a `VAR_IN_OUT`, a global, a field, or through another pointer is P2029. So is passing it to a function that itself lets that parameter escape. The analyzer must follow a pointer through assignments and calls, and refuses a program when it cannot tell. It also refuses a function that returns the address of its own `VAR_IN_OUT`, which REQ-PTR-codegen-531 requires today.
3. **Check when the pointer is used**, at run time. This needs option C. A function, method or body whose variables have their address taken counts its calls. `ADR` of such a variable puts the count in the pointer, and an access traps unless that same call is still running. So the pointer works in the function and in everything it calls, and traps once the function has returned. Comparing or copying the pointer never traps; only following it does.
4. **Allow it unchecked**, which is what the flag does today. A pointer used after the call is wrong without any message.

**Recommendation: the flag chooses between refusing and checking, and nothing turns the check off.**

- Without the flag: 1, as issue 2122 asks. That covers `ADR` of a `VAR_IN_OUT`, so REQ-PTR-codegen-531 then holds only with the flag.
- With the flag: 3 under option C, and 2 under option A or B.
- The `twincat` dialect enables the flag, as `codesys` and `rusty` do.

Issue 2122 and OSCAT then no longer conflict. The first is the rule without the flag, and OSCAT compiles with the flag and is checked.

Under 3:

- The compiler still reports (P2029) the two cases the CODESYS page warns against, where one statement shows them: the address stored in the function's result or an output, and the address stored in a global variable.
- `ADR` of a `VAR_IN_OUT` names the caller's variable and lasts as long as that does. So the third gap in issue 2122 is closed by the check, and REQ-PTR-codegen-531 stands.
- The lowered program relies on a reference never outliving what it names ([Lowered Program](lowered-program.md)). That becomes: a reference is never followed after what it names is gone. A backend that keeps a call's variables on a stack makes the check before the access.
- A mistake is found when the program runs, not when it compiles.
- The count has 16 bits, so a pointer kept across exactly 65,536 calls of its function passes the check again. It then names the running call's own variable, so the access is still to a variable that exists.

## Open questions

The rules of the chosen option get requirement IDs when it is chosen; this comparison has none.

- Whether OSCAT or TcUnit turns a `DWORD` back into a pointer. Option C refuses it. The address ranges would also allow finding the variable from the address, at the cost that a program could then reach any variable whose address it computes.
- How the 44 mismatched pointers divide between same-size pairs, string bytes, wider or narrower views, and pointers kept in a `DWORD`.
- What TcUnit copies with `MEMCPY`, and what its `ANY` parameters need from a pointer.
- What the vendors' compilers do with `ADR` of a function's input. The pages do not say; compiling a small program with each would.
- Which packing limit the `codesys` dialect uses when a structure has no `pack_mode`.
- Whether a value written one byte at a time into an enumeration or a subrange should trap before the last byte is written.
- What a `BOOL` gives in CODESYS and TwinCAT when its byte holds a value other than 0 or 1, which ADR-0073 also asks.
