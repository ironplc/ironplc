# Design: Pointers and the Bytes of a Value

status: proposed
date: 2026-12-26

## Overview

CODESYS and TwinCAT treat a pointer as a byte address. A program may point a `POINTER TO BYTE` at a `STRING`, add 1 to it to reach the next character, and compare it with a `DWORD`. In IronPLC a pointer names a whole variable ([ADR and POINTER TO](adr-and-pointer-to.md), [ADR-0017](../adrs/0017-unified-data-region.md), [ADR-0046](../adrs/0046-flat-variable-table-for-function-calls.md)), and an access through it reads or writes the variable as if it had the pointer's type. When the two types are stored differently, such an access would give a value the variable does not hold, or write outside it, so IronPLC does not let the pointer be bound:

```iecst
PROGRAM main
VAR
   s : STRING(10) := 'abc';
   p : POINTER TO BYTE;
   b : BYTE;
END_VAR
p := ADR(s);    (* refused: a STRING is not stored as a BYTE is *)
b := p^;        (* would read the string's header, not 'a' *)
p^ := 16#41;    (* would leave s no longer a valid string *)
END_PROGRAM
```

This document gives the rule that refuses it and the run-time check that stands behind the rule, and compares three options for what a pointer may do beyond them:

- **A. Refuse.** A pointer refers to a variable of its own type. Anything else is reported as not supported.
- **B. Same size.** A pointer may also view a variable as another elementary type of the same size, such as a `REAL` as a `DWORD`.
- **C. Byte offset.** A pointer names a variable and a byte in it, so arithmetic, walking a string and copying bytes with `MEMCPY` work.

Two things hold under every option:

- **[The rule](#the-rule-every-option-needs).** The compiler binds a pointer only to a variable that is held as the pointer's type is, and refuses anything else.
- **[The check](#the-check-every-option-needs).** When the program runs, every access through a pointer is checked against the variable the pointer names, and one that does not fit traps. The check does not rely on the rule, and nothing turns it off.

So **an access through a pointer never reads or writes anything but the variable the pointer names**: the compiler refuses it, and where the compiler misses it, it traps.

**Option C is chosen.** TcUnit needs what only C gives ([Comparison](#comparison)). Options A and B stay in this document as the alternatives it was chosen over.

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

TcUnit 1.3.1, which the TwinCAT work aims to run without changing it ([TcUnit support](tcunit-support.md)), is compiled with the `twincat` profile. Its library, read at tag `1.3.1`, does this with pointers:

| What TcUnit does | Where |
|---|---|
| Walks a string, and an array of bytes, one byte at a time. A `POINTER TO BYTE` is set from `ADR`, moved with `p := p + 1` and `ADR(s) + n`, read until a zero byte, written through, and ended with a zero byte | The buffer its XML report is built in |
| Indexes a pointer (`p[i]`), and compares one with `0` | That buffer, and the comparison of two `ANY` values byte by byte |
| Gives the address of a value of any elementary type, or of a string, where a `POINTER TO BYTE` is expected | Every typed assertion |
| Copies bytes with `MEMCPY`: an elementary value, or a string by the size of its variable, into a local variable or into a member of a union | The assertions, and the union ADR-0073 describes |
| Copies a structure declared with `{attribute 'pack_mode' := '1'}` into an array of bytes and back, through a library block given `ADR` and `SIZEOF` of each | Its message queue, with `FB_MemRingBuffer` of `Tc2_Utilities` |
| Takes the address of a method's input, output, local variable and result, of a function's result, and of a property's value, and uses it before the call returns | The assertions, the buffer, file access, and the message queue |
| Keeps the address of a function block's own variable in another function block, which follows it in later calls. The pointer names that instance's variable only where a function block's variables are used in place ([issue 2120](https://github.com/ironplc/ironplc/issues/2120)) | The buffer |
| Keeps a `POINTER TO` a function block in a global array, filled from `THIS` in the block that every test suite extends. It compares two such pointers, calls methods through them, and calls the block itself through them | Its runner |

Every pointer TcUnit stores comes from `ADR`, `THIS`, another pointer, the `pValue` of an `ANY`, or arithmetic on one of these. It does not turn a number into a pointer, subtract one pointer from another, or use `PVOID`.

So an option is judged by OSCAT's five patterns and by what TcUnit does. TcUnit has four of the five, with a method's input where OSCAT has a function's, and without the array with other bounds. It copies bytes from one variable to another as well.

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

**A pointer or reference may be bound to a variable only when what it refers to and the variable are held the same way.** Anything else is refused (P2032), whichever flags are on. `--allow-ref-type-punning` lets two named types differ within that limit; without it they must be the same. [Implicit Conversions](implicit-conversions.md#references) says which types are held the same way, and holds the requirements.

By their bytes, any two elementary types of the same size could view each other. The bytecode VM cannot honour every such pair. It holds an elementary value in a 64-bit slot, and extends an 8-bit or 16-bit value by its own type's sign. A store through a pointer writes the slot the way the pointer's type holds it. Options B and C change that: the store follows the way the variable is held, which [the check](#the-check-every-option-needs) reads. Until then the rule allows only the pairs that are held identically. An `INT` holding -1 read through a `POINTER TO WORD` would give a `WORD` larger than `16#FFFF`, and `16#FF` written into a `BOOL` a value that is equal to neither `TRUE` nor `FALSE`.

A pointer or reference is viewed only as a pointer to the same type, at every level. Viewing a pointer as a `DWORD`, or as a pointer to another type, lets a program store a reference that names no variable, or one that names a variable of another type ([issue 2527](https://github.com/ironplc/ironplc/issues/2527)).

### One judgement for every store

The rule is one relation, and every way of storing a reference asks it: an assignment, an initial value, `REF=`, the result of a function or method, and an output (`fb(q => p)`). A way of storing a reference that does not ask it can write to another variable, even where type punning is off, so any way added later asks it too.

An argument to a call needs exactly the parameter's type (P4026), which is stricter.

## The check every option needs

The compiler asks the rule once, where a reference is stored. If that were all, one store that does not ask it, or one flag that sets it aside, would let an access reach another variable with nothing to stop it. [ADR-0005](../adrs/0005-safety-first-design-principle.md) asks for more than that of the VM: where a design relies on the compiler always producing correct output, prefer one that the VM can check for itself. So a check stands behind the rule:

**Every access through a pointer or reference is checked when it runs, against the variable the reference names. An access that does not fit that variable traps.**

- **Against the variable itself.** The check compares what the access says it reads or writes with what the program file records about the variable: where it is stored, where it ends, and how it is held. It does not take the reference's declared type as a description of the variable, and it does not depend on any store having asked the rule. A value that no `ADR` or `REF` made, used as a reference, names a variable on record or none, and is checked like any other.
- **For every reference.** A `POINTER TO`, a `REF_TO` and a `REFERENCE TO` are checked, and so are the references the compiler makes for itself, such as a `VAR_IN_OUT` argument. The check is made where a reference is followed, whoever made the reference.
- **Always.** No flag, dialect or option turns the check off, and it is not left out on the strength of the rule.

### What fits

The check asks the question the rule asks. The rule asks it of two declared types, where a reference is stored. The check asks it of the access and the variable, where the reference is followed. Each option widens the two together:

| Option | An access fits when |
|---|---|
| A. Refuse | What it reads or writes lies inside the variable, and is held there the way the access's type is held. |
| B. Same size | As in A. An elementary value may also be read or written as another elementary type of the same size, and a store then leaves it held the variable's way. |
| C. Byte offset | Every byte it reads or writes is a byte of the variable. A string, and a value that has no bytes, are accessed only as [the operations](#what-operations-mean) allow. |

So an index through a pointer to an array is checked against the variable's own elements as well as against the bounds of the pointer's type, and a store to a string stops at the variable's own capacity (REQ-RT-vm-002).

The rule also refuses what is only a matter of the language: two types with different names that are held alike, where type punning is off. The check cannot see a type's name and does not need to. It refuses every access that would give a value the variable does not hold, or would write outside it.

### What the check needs

- **A record of each variable.** The program file lists, in an *object table*, each variable a reference can name: where it is stored, where it ends, and how it is held, down to each element and field. That is every variable whose address the program takes, and every variable the compiler refers to by a reference of its own. Taking the address of a `VAR_IN_OUT` takes the address of the caller's variable, so the variables passed there are listed too. A whole array or structure is one entry.
- **A reference that names its entry.** A reference says which entry it names, and which place in it: the variable itself, an element, or a field. Today a reference is a slot number or an offset into storage, which says nothing about the variable there.
- **An access that says what it reads or writes.** Each instruction that follows a reference states how the value it reads or writes is held. Today `LOAD_INDIRECT` and `STORE_INDIRECT` state nothing.
- **A table that is checked when the program is loaded.** Each entry lies inside the storage it names, and describes it by types the program file declares. The check is only as good as the table, so these checks are made at load even if no other [verifier rule](bytecode-verifier-rules.md) runs then.

On the bytecode VM the instructions that follow a reference are `LOAD_INDIRECT` and `STORE_INDIRECT`, `LOAD_ARRAY_DEREF` and `STORE_ARRAY_DEREF`, `STR_LOAD_ARRAY_DEREF` and `STR_STORE_ARRAY_DEREF`, and `COPY_REGION_DEREF`. Each makes the check, and so does any instruction added later that follows a reference, or that turns one into the base other instructions work from. The bytecode backend also reads a scalar output of a call through a reference ([Lowered Program](lowered-program.md)), so that read is checked, and the output is listed.

### What it costs

- **The container format** has a new version under every option, for the table and for what an instruction states.
- **Each access through a reference** looks up its entry and compares, in every program. A program that only passes a `VAR_IN_OUT` argument pays it too. The cost has not been measured.
- **Every backend** traps on the same accesses. A bare machine address is not enough: a backend carries the variable's limits, and how it is held, beside the address, or uses the same table.

### The trap

An access that does not fit traps with a code of its own, and so does a reference that names no entry. A null reference keeps its code (V4004).

Under option C a program the compiler accepts can reach the trap, so there it is a fault in the program. Under options A and B the rule refuses every such program, so reaching the trap means that the compiler let something through, or that the program file is not as the compiler wrote it. Which class of code reports that is an [open question](#open-questions).

### What the check does not answer

The check says whether an access fits the variable a reference names. It does not say whether that is the variable the program means: the two cases in the [overview](#overview) are separate, and what to do about [a variable that lives only during a call](#a-pointer-to-a-variable-that-lives-only-during-a-call) is a choice of its own.

It also does not judge an access that uses no reference. An instruction that names its variable and its type itself is as the compiler wrote it, and checking that is what bytecode verification ([ADR-0006](../adrs/0006-bytecode-verification-requirement.md)) is for.

## Option A: refuse

`--allow-ref-type-punning` and `--allow-ref-arithmetic` are removed, and a pointer refers only to a variable of its own type. The messages for a pointer to another type (P2032), arithmetic (P2033) and ordering (P2035) say that IronPLC does not support it, since the program is valid for the product it was written for.

| | |
|---|---|
| **OSCAT patterns** | None. |
| **`MEMCPY`** | Cannot be supported: no value has bytes. |
| **Run-time check** | The check every option needs, and no more. The rule keeps a pointer's type and bounds inside its variable's, so no access fails the check in a program the rule accepts. |
| **Bytecode verifier** | The proposed rule R0303, which says that a reference's type matches its variable's, can hold for every program. It is a second check beside the run-time one, which does not depend on it. |
| **Other backends** | The check, and nothing beyond it. A reference is always a typed address of a whole variable, an element or a field. |
| **Size, beside the check** | Small: the dialects' flags, the store relation in the analyzer, the messages, and documentation. |

It also stops programs that work today, such as a `REAL` read as a `DWORD`.

## Option B: same size

A pointer may view an elementary variable as another elementary type of the same size, and an array of one as an array of the other. An access means what an access to a union member means: the pointer's type reads the variable's bytes. So `INT` as `WORD` and `BYTE` as `BOOL` work, beside the pairs the rule allows.

`--allow-ref-type-punning` allows it. The `twincat` dialect enables the flag too, since TwinCAT programs use the same idiom, and an argument to a call is judged by the same rule as an assignment. Arithmetic is refused as in option A.

To honour every same-size pair, a store through a pointer has to leave the variable held the way its own type holds it. The check already reads how the variable is held, and the store follows that. A read keeps the bytes of the pointer's type and extends them as that type does, as a read of a union member does.

| | |
|---|---|
| **OSCAT patterns** | The part of the 44 that views a value as another type of the same size, such as a `REAL` as a `DWORD`. The counts above do not separate that part. A pointer to a string's bytes, a `BYTE` pointer used as a `DWORD` pointer, and a pointer kept in a `DWORD` stay errors. The one array with other bounds is accepted. |
| **`MEMCPY`** | Cannot be supported beyond one elementary value: nothing else has bytes. |
| **Run-time check** | As in option A, with the same-size pairs added to what fits. |
| **Bytecode verifier** | As in option A, with R0303 comparing sizes instead of types. |
| **Other backends** | Small, beside the check. The pairs follow from the bytes of a value, so every backend gives the same result. A backend that holds each type at its own width needs only a load and a store of the pointer's type. |
| **Size, beside the check** | Medium: the load and the store through a pointer in each backend, the `twincat` dialect, the check of a call's arguments, and documentation. |

## Option C: a pointer with a byte offset

Under every option a reference says **which variable** it names. Here the place in that variable is **an address**, which arithmetic can change. Arithmetic never changes the variable. A third part, the call, is for a variable that [lives only during a call](#a-pointer-to-a-variable-that-lives-only-during-a-call).

```
 63            48 47            32 31                              0
+----------------+----------------+---------------------------------+
|      call      |    variable    |        32-bit address           |
+----------------+----------------+---------------------------------+
```

The [object table](#what-the-check-needs) gains two things for each entry: how many bytes the variable has and how they map to storage, and a range of 32-bit addresses. The ranges do not overlap, and at least one unused address lies between two of them, so the address one past the end of a variable is never the start of another.

`ADR(a[i])` and `ADR(s.x)` name the entry of the whole array or structure, at the address of the element or the field. So a pointer may move between the elements and fields of one variable, and never out of it. A field of a function block is a variable of its own.

`NULL` has address 0 and names no variable. Adding to it changes the address, but it still names no variable, so an access through it always traps.

### What operations mean

- `p + n` and `p - n` add bytes to the address. The result may lie outside the variable; using it for an access traps.
- `p - q` is a `DWORD`, the difference of the addresses.
- `p = q`, `p < q` and the like compare the addresses.
- A pointer assigned to a `DWORD`, or compared with one, gives its 32-bit address. So `last := p + n` with `last` a `DWORD`, then `p <= last`, works, and `p = 0` is true of `NULL` and of no other pointer.
- A `DWORD` assigned to a pointer is refused. The number no longer says which variable it came from, so an access could not be checked.
- `p^` of an elementary type reads or writes that type's bytes at the address. It traps unless all of them are in the variable.
- `p^` of a structure type, and `p^.x`, read or write the bytes of the structure, or of its field, at the address. So a structure can be laid over a buffer of bytes.
- `p^` of a string type needs a string variable of the same encoding, and traps on any other. It reads from the address to the string's end. A store stops where the variable's capacity ends, as an ordinary store to a string does.
- `p^` of a function block type calls the instance or one of its methods, or reaches one of its variables. It needs an instance of that block, or of a block that extends it, and traps on any other. TcUnit's runner reaches every test suite this way, through a pointer to the block they all extend. That block's body is empty, so TcUnit needs the call to run the body of the instance's own block. Which body such a call runs is the second phase of [ADR-0041](../adrs/0041-staged-method-and-interface-dispatch.md), which is not decided.
- `ADR(a[i])` is the address of the element, and `p[i]` is `(p + i * SIZEOF(T))^`, as in CODESYS and TwinCAT ([issue 2532](https://github.com/ironplc/ironplc/issues/2532)).
- `MEMCPY(dest, src, n)` copies `n` bytes, and traps unless the `n` bytes at each address lie inside one variable. `MEMSET` and `MEMCMP` are checked the same way. They are library functions, and [TcUnit support](tcunit-support.md) lists `MEMCPY` among those its compatibility libraries need. This design gives them the bytes and the limits; how they are declared is a separate design.
- A `PVOID` is a pointer with no type. It can be passed, compared, and assigned to and from any pointer, and it cannot be followed. [ADR and POINTER TO](adr-and-pointer-to.md) left the name out until a library needed it, and a function that copies from any pointer does.

A pointer to an array longer than its variable, such as `POINTER TO ARRAY[0..32000] OF BYTE`, becomes safe, because an index past the variable's real end traps. An argument to a call follows the same rules as an assignment, since most of these pointers are passed to functions.

**Recommendation: the `twincat` dialect enables `--allow-ref-type-punning` and `--allow-ref-arithmetic`, as `codesys` and `rusty` do.** TcUnit is compiled with that dialect and needs both. The check is what makes that safe: an access the flags allow still cannot reach another variable.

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
| **Run-time check** | The check every option needs, made of bytes. Here a program the compiler accepts can fail it, by its own arithmetic: an access through a pointer that has walked past the end of its variable traps. That is a fault in the program, so the trap is a `V4` code. |
| **Bytecode verifier** | R0303 cannot hold, because the type behind a pointer is known only at run time. The run-time check stands alone. |
| **Other backends** | The largest cost. Beside the check, the lowered program needs operations for pointer addition, difference and comparison, for a load and a store of a type through a pointer, and for a copy of bytes, each with the one meaning above. A backend must also give each value the bytes above, whatever its own layout is. |
| **Size, beside the check** | Large: the analyzer, the lowered program and lowering, code generation, the VM's accesses by byte, the debugger's view of a pointer, the layout of structures, and documentation. |

## One type of reference or two

The check changes what every reference holds, under every option: it names an entry of the object table. Option C goes further, since arithmetic can move a pointer, and the choice that forces is not about pointers alone. `REF_TO INT` and `POINTER TO INT` are one type, and [ADR-0069](../adrs/0069-a-references-kind-is-part-of-its-type.md) (proposed) keeps them one while leaving open "whether CODESYS pointers ever need a kind of their own". So a `REF_TO INT` can be assigned a `POINTER TO INT` that arithmetic has moved.

1. **One type.** Every reference has option C's form. What a program may do with one is still decided by the flags: without `--allow-ref-arithmetic` and `--allow-ref-type-punning` a program cannot move a reference or view another type through it. Every reference in such a program names a variable, an element or a field of its own type, so the check finds nothing to refuse there. It is made all the same. The cost is that R0303 cannot hold for any reference, standard ones included.
2. **A pointer type of its own.** Only `POINTER TO` has a byte offset. `REF_TO` and `REFERENCE TO` stay typed references to a whole variable, an element or a field, checked as in option A, and R0303 can hold for them. The cost is a second kind of reference, which amends ADR-0069, and rules between the two: a reference converts to a pointer freely, and a pointer converts to a reference only with a run-time check that it names the start of a variable of that type. The `rusty` dialect allows arithmetic on `REF_TO`, so there `REF_TO` would be the pointer kind.

**Recommendation: one type.** It needs no rules between two kinds, and a program that uses no pointer arithmetic keeps the guarantee the rule gives it, by what its flags allow instead of by a second type.

## Comparison

Every option carries the rule and the check, and with the check the object table, a new version of the container format, and a test on each access through a reference. The table compares what each option adds.

| | A. Refuse | B. Same size | C. Byte offset |
|---|---|---|---|
| OSCAT errors it can remove, of the 100 not about a call's variables | 0 | Some of the 44, and the 1 about array bounds | Up to 100 |
| Walk a string by pointer | No | No | Yes |
| `REAL` as `DWORD` | No | Yes | Yes |
| Copy bytes with `MEMCPY`, as TcUnit does | No | No | Yes |
| An access that does not fit its variable | Does not compile; traps if the compiler misses it | Does not compile; traps if the compiler misses it | Traps |
| Verifier rule R0303, beside the run-time check | Can hold | Can hold, comparing sizes | Cannot hold |
| Work for each other backend, beside the check | None | A load and a store of the pointer's type | Pointer operations, and the bytes of each value |
| Size, beside the check | Small | Medium | Large |

**Option C is chosen.** TcUnit walks a buffer byte by byte and copies bytes between variables, and most of what OSCAT needs is the same. Neither A nor B gives any of that. The rule and the check are part of each option, and C widens what they accept without undoing them. A and B do not save the object table or the new container version, which the check needs under any option. They save the pointer operations and the bytes of each value.

Within option C, this document recommends one type of reference, and bytes translated on access.

## A pointer to a variable that lives only during a call

This is a separate choice, and 32 of the 132 OSCAT errors depend on it under every option.

A function's inputs, outputs and local variables exist only during the call, and so do a method's, and any `VAR_TEMP`. P2029 refuses `ADR` of a function's input. `--allow-ref-stack-variables`, which `codesys` and `rusty` enable, turns that check off. Two needs pull apart: [issue 2122](https://github.com/ironplc/ironplc/issues/2122) shows that P2029 misses a function's locals, a method's variables and `VAR_IN_OUT`, and asks for more to be refused, while OSCAT takes the address of an input and uses it before the function returns.

TcUnit does the same with a method's input, output, local variable and result, and with a property's value. It also gives some of these addresses to the inputs of a library block. The inputs keep them after the method returns, and each call gives the block the addresses that call uses.

The danger is not taking the address but using it after the call. On the bytecode VM such a pointer reads whatever a later call left there; on a backend with a real stack it reads freed memory. So the options are:

1. **Refuse the address**, and extend that to the variables issue 2122 lists. Simple and safe. The 32 errors stay, and TcUnit does not compile.
2. **Refuse letting it escape**, at compile time. `ADR` of such a variable is allowed, and the pointer may be held only in a variable that also lives only during the call. Storing it in the result, an output, a `VAR_IN_OUT`, a global, a field, or through another pointer is P2029. So is passing it to a function that itself lets that parameter escape. The analyzer must follow a pointer through assignments and calls, and refuses a program when it cannot tell. It also refuses a function that returns the address of its own `VAR_IN_OUT`, which REQ-PTR-codegen-531 requires today. And it refuses TcUnit, which stores the address of a method's local variable in an input of a library block.
3. **Check when the pointer is used**, at run time, beside [the check every option needs](#the-check-every-option-needs). The object table says which function such a variable belongs to, and the reference carries a count, so every option can do it. A function, method or body whose variables have their address taken counts its calls. `ADR` of such a variable puts the count in the pointer, and an access traps unless that same call is still running. So the pointer works in the function and in everything it calls, and traps once the function has returned. Comparing or copying the pointer never traps; only following it does.
4. **Allow it unchecked**, which is what the flag does today. A pointer used after the call is wrong without any message.

**Recommendation: the flag chooses between refusing and checking, and nothing turns the check off.**

- Without the flag: 1, as issue 2122 asks. That covers `ADR` of a `VAR_IN_OUT`, so REQ-PTR-codegen-531 then holds only with the flag.
- With the flag: 3. TcUnit compiles only under 3 and 4, and 4 checks nothing.
- The `twincat` dialect enables the flag, as `codesys` and `rusty` do.

Issue 2122 and OSCAT then no longer conflict. The first is the rule without the flag, and OSCAT compiles with the flag and is checked.

Under 3:

- The compiler still reports (P2029) the two cases the CODESYS page warns against, where one statement shows them: the address stored in the function's result or an output, and the address stored in a global variable.
- `ADR` of a `VAR_IN_OUT` names the caller's variable and lasts as long as that does. So the third gap in issue 2122 is closed by the check, and REQ-PTR-codegen-531 stands.
- The lowered program relies on a reference never outliving what it names ([Lowered Program](lowered-program.md)). That becomes: a reference is never followed after what it names is gone. A backend that keeps a call's variables on a stack makes the check before the access.
- A mistake is found when the program runs, not when it compiles.
- The count has 16 bits, so a pointer kept across exactly 65,536 calls of its function passes the check again. It then names the running call's own variable, so the access is still to a variable that exists.

## Open questions

This document has no requirement IDs. The check and the rules of option C get them once the choices this document recommends, and the questions below that change a rule, are settled.

- Which class the code of [the trap](#the-trap) belongs to under options A and B. A `V9` code reports a fault of the compiler or the VM, and a `V4` code a fault in the program. [Issue 2527](https://github.com/ironplc/ironplc/issues/2527) asks the same of V9005, which a made-up reference reaches today. Under option C the question is about a reference that names no entry, which no program the compiler accepts can make.
- What the check costs when a program runs. Every access through a reference pays it, and it has not been measured.
- Whether a backend that compiles a program to machine code may leave out a check it can prove never fails, as a compiler removes a bounds check on an array. The bytecode VM makes every check.
- Whether a pointer to a function block may be bound to an instance of a block that extends it. The rule refuses it (REQ-IC-analyzer-156), while a `VAR_IN_OUT` accepts such an instance (REQ-IC-analyzer-152). TcUnit's own library does not need the binding, since it stores `THIS`, but the check has to accept such an instance either way.
- What the `pValue` of an `ANY` argument names, and how long it lasts, above all when the argument is not a variable.
- What the bytes of a string after its first zero read as. Writing over the zero lengthens the string to the next one, so these bytes decide how long it becomes. TcUnit appends to a string that way, and copies a string by the size of its variable.
- Whether OSCAT turns a `DWORD` back into a pointer. TcUnit does not. Option C refuses it. The address ranges would also allow finding the variable from the address, at the cost that a program could then reach any variable whose address it computes.
- How the 44 mismatched pointers divide between same-size pairs, string bytes, wider or narrower views, and pointers kept in a `DWORD`.
- What the vendors' compilers do with `ADR` of a function's input. The pages do not say; compiling a small program with each would.
- Which packing limit the `codesys` dialect uses when a structure has no `pack_mode`.
- Whether a value written one byte at a time into an enumeration or a subrange should trap before the last byte is written.
- What a `BOOL` gives in CODESYS and TwinCAT when its byte holds a value other than 0 or 1, which ADR-0073 also asks.
