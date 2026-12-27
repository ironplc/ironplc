# Design: Pointers and the Bytes of a Value

status: approved
date: 2026-12-26

## Overview

CODESYS and TwinCAT treat a pointer as a byte address. A program may point a `POINTER TO BYTE` at a `STRING`, add 1 to it to reach the next character, and compare it with a `DWORD`:

```iecst
PROGRAM main
VAR
   s : STRING(10) := 'abc';
   p : POINTER TO BYTE;
   b : BYTE;
END_VAR
p := ADR(s);
b := p^;        (* 16#61, the 'a' *)
p := p + 1;
p^ := 16#41;    (* s is now 'aAc' *)
END_PROGRAM
```

[ADR and POINTER TO](adr-and-pointer-to.md) makes a pointer the number of a whole variable ([ADR-0017](../adrs/0017-unified-data-region.md), [ADR-0046](../adrs/0046-flat-variable-table-for-function-calls.md)). An access through it reads or writes the variable as if it had the pointer's type, and adding to it gives another variable. So that design has to refuse this program: a `STRING` is not stored as a `BYTE` is.

This document gives a pointer the meaning the program expects, and keeps every access inside the variable the pointer names. Three decisions shape it:

- **A pointer names a variable and a byte in it** ([ADR-0090](../adrs/0090-a-pointer-names-a-variable-and-a-byte-in-it.md)). Arithmetic moves the byte and never changes the variable, so walking a string and copying bytes with `MEMCPY` work.
- **Every access through a pointer or reference is checked when it runs**, against the variable it names ([ADR-0089](../adrs/0089-every-access-through-a-reference-is-checked-when-it-runs.md)). One that does not fit traps, and nothing turns the check off.
- **A pointer to a variable that lives only during a call is checked when it is followed** ([ADR-0091](../adrs/0091-a-pointer-to-a-calls-variable-is-checked-when-it-is-followed.md)).

Two things stand between a program and another variable's memory:

- **[The rule](#the-rule).** The compiler binds a pointer only to a variable that an access through it can fit, and refuses anything else.
- **[The check](#the-check).** When the program runs, every access through a pointer is checked against the variable the pointer names. The check does not rely on the rule.

So **an access through a pointer never reads or writes anything but the variable the pointer names**: the compiler refuses what the declared types show, and the rest traps.

Which variable a pointer names is a separate matter, and in two cases it is not the one the program means: a pointer used after the call whose variable it names ([below](#a-pointer-to-a-variable-that-lives-only-during-a-call)), and a pointer to a field of a function block, which names a copy that every instance shares ([issue 2120](https://github.com/ironplc/ironplc/issues/2120)). This design does not change the second.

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

So the design is judged by OSCAT's five patterns and by what TcUnit does. TcUnit has four of the five, with a method's input where OSCAT has a function's, and without the array with other bounds. It copies bytes from one variable to another as well.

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

## The rule

**A pointer or reference may be bound to a variable only when an access through it can fit the variable.** Anything else is refused (P2032), whichever flags are on.

- Without `--allow-ref-type-punning`, what the reference refers to and the variable have the same type.
- With it, a pointer may also be bound to a variable of another type when both types have [bytes](#the-bytes-of-a-value). [The check](#the-check) then judges each access by its bytes.
- A pointer to a string is bound only to a string of the same encoding, of any length.
- A pointer to a function block is bound to an instance of that block, or of a block that extends it, as a `VAR_IN_OUT` is (REQ-IC-analyzer-152).
- A pointer or reference is viewed only as a pointer to the same type, at every level. Viewing a pointer as a pointer to another type lets a program store a reference that names a variable of another type ([issue 2527](https://github.com/ironplc/ironplc/issues/2527)).

An access through a pointer of another type reads and writes the variable's bytes, and a store leaves the variable held the way its own type holds it. So an `INT` holding -1 read through a `POINTER TO WORD` gives `16#FFFF`, and `16#FF` written into a `BOOL` variable stores `TRUE`.

[Implicit Conversions](implicit-conversions.md#references) holds the rule's requirements. It allows fewer pairs than this: only types the bytecode VM holds identically, because there a store through a pointer writes the slot the way the pointer's type holds it, and it binds a pointer to a function block only to that block. The bytes of a value replace the first limit, and the second goes.

### One judgement for every store

The rule is one relation, and every way of storing a reference asks it: an assignment, an initial value, `REF=`, the result of a function or method, and an output (`fb(q => p)`). A way of storing a reference that does not ask it can write to another variable, even where type punning is off, so any way added later asks it too.

An argument to a call asks it too, since most of these pointers are passed to functions. That replaces the stricter check that a pointer argument has exactly the parameter's type (P4026).

## The check

The compiler asks the rule once, where a reference is stored. If that were all, one store that does not ask it, or one flag that sets it aside, would let an access reach another variable with nothing to stop it. [ADR-0005](../adrs/0005-safety-first-design-principle.md) asks for more than that of the VM: where a design relies on the compiler always producing correct output, prefer one that the VM can check for itself. So a check stands behind the rule:

**Every access through a pointer or reference is checked when it runs, against the variable the reference names. An access that does not fit that variable traps.**

- **Against the variable itself.** The check compares what the access says it reads or writes with what the program file records about the variable: where it is stored, where it ends, and how it is held. It does not take the reference's declared type as a description of the variable, and it does not depend on any store having asked the rule. A value that no `ADR` or `REF` made, used as a reference, names a variable on record or none, and is checked like any other.
- **For every reference.** A `POINTER TO`, a `REF_TO` and a `REFERENCE TO` are checked, and so are the references the compiler makes for itself, such as a `VAR_IN_OUT` argument. The check is made where a reference is followed, whoever made the reference.
- **Always.** No flag, dialect or option turns the check off, and it is not left out on the strength of the rule.

### What fits

The check asks the question the rule asks. The rule asks it of two declared types, where a reference is stored. The check asks it of the access and the variable, where the reference is followed.

**An access fits when every byte it reads or writes is a byte of the variable.** A string, and a value that has no bytes, are accessed only as [the operations](#what-operations-mean) allow.

So an index through a pointer to an array is checked against the variable's own elements as well as against the bounds of the pointer's type, and a store to a string stops at the variable's own capacity (REQ-RT-vm-002).

The rule also refuses what is only a matter of the language: two types with different names, where type punning is off. The check cannot see a type's name and does not need to. It refuses every access that would give a value the variable does not hold, or would write outside it.

### What the check needs

- **A record of each variable.** The program file lists, in an *object table*, each variable a reference can name: where it is stored, where it ends, and how it is held, down to each element and field. That is every variable whose address the program takes, and every variable the compiler refers to by a reference of its own. Taking the address of a `VAR_IN_OUT` takes the address of the caller's variable, so the variables passed there are listed too. A whole array or structure is one entry. [Bytecode Container Format](bytecode-container-format.md#object-table) gives the table's layout in the program file.
- **A reference that names its entry.** A reference says which entry it names, and which place in it: the variable itself, an element, or a field. A slot number, or an offset into storage, says nothing about the variable there, so the bytecode VM finds the entry that lists that slot, or the run that holds that byte.
- **An access that says what it reads or writes.** Each instruction that follows a reference states how the value it reads or writes is held. On the bytecode VM that is the [form](bytecode-instruction-set.md#indirect-access) an instruction carries, or the array descriptor it names.
- **A table that is checked when the program is loaded.** Each entry lies inside the storage it names, and describes it by types the program file declares. The check is only as good as the table, so these checks are made at load even if no other [verifier rule](bytecode-verifier-rules.md) runs then.

On the bytecode VM the instructions that follow a reference are `LOAD_INDIRECT` and `STORE_INDIRECT`, `LOAD_ARRAY_DEREF` and `STORE_ARRAY_DEREF`, `STR_LOAD_ARRAY_DEREF` and `STR_STORE_ARRAY_DEREF`, and `COPY_REGION_DEREF`. Each makes the check, and so does any instruction added later that follows a reference, or that turns one into the base other instructions work from. The bytecode backend also reads a scalar output of a call through a reference ([Lowered Program](lowered-program.md)), so that read is checked, and the output is listed.

### What the bytecode VM checks

The VM finds the variable a reference names in the object table, and compares the access with what the table records of that variable. It takes nothing on the word of the instruction but the form the instruction states, which it compares too.

It takes nothing on the word of the storage either. A slot that holds the offset of a variable's run, and the header of a string, are bytes any store can change, so the table decides where a variable is, and how wide and how long its strings are.

**REQ-PMM-vm-001** `LOAD_INDIRECT` reads, and `STORE_INDIRECT` writes, the value a reference names when the variable holds one value there, in the form the instruction states.

**REQ-PMM-vm-002** An access through a reference that names no variable on the object table traps with V4012, and reads and writes nothing: a slot the table does not list, a slot of another program instance, a byte of the data region that no listed run holds, and a value that is neither kind of reference.

**REQ-PMM-vm-003** `LOAD_INDIRECT` and `STORE_INDIRECT` trap with V4013, and read and write nothing, when the variable does not hold one value of the stated form at the byte the reference names: a value of another width or sign, a reference where a number is, a byte inside a value, and any byte of a string.

**REQ-PMM-vm-004** `LOAD_ARRAY_DEREF` and `STORE_ARRAY_DEREF` reach the 8-byte slot `index` slots after the byte the reference names. The index is checked against the instruction's descriptor first (V4005), and the slot is then checked against the variable as REQ-PMM-vm-003 checks a value.

**REQ-PMM-vm-005** `STR_LOAD_ARRAY_DEREF` and `STR_STORE_ARRAY_DEREF` reach a string only where the variable holds a string of the descriptor's encoding at the element's byte, and trap with V4013 otherwise. They read and write no more code units than the variable's own string holds.

**REQ-PMM-vm-006** `COPY_REGION_DEREF` writes only whole values of the variable, from the byte the reference names, and traps with V4013 otherwise: a copy longer than what is left of the variable, one that ends inside a value, and one whose destination is a variable in a slot.

**REQ-PMM-vm-007** The null reference traps with V4004 at each of these instructions.

**REQ-PMM-vm-008** A form byte that names no form traps with V9023.

**REQ-PMM-vm-009** The slot of a variable that is an array, a structure or a string holds the offset of the variable's run. A reference to that slot names the variable only when the offset is where the object table lists a run of the same held type, and traps with V4012 otherwise.

**REQ-PMM-vm-010** `STR_LOAD_ARRAY_DEREF` and `STR_STORE_ARRAY_DEREF` trap with V4013, and read and write nothing, when the header of the string they reach does not state the encoding the object table records for it.

**REQ-PMM-vm-011** `COPY_REGION_DEREF` writes a string of the variable only from bytes that start with the header of a string of the same encoding and capacity, no longer than that capacity, and traps with V4013 otherwise.

### What the compiler lists

The bytecode backend lists a variable where it makes a reference to it, so the table holds the variables a reference can name and no others.

**REQ-PMM-codegen-020** A variable a reference is made to is listed: a variable in a slot by its slot, with how it is held, and a string variable by its run of the data region. An array or a structure is listed by its slot and by its run, which for a variable of a function block is the run in every instance of the block.

**REQ-PMM-codegen-021** A reference to an element of an array, or to a field of a structure, lists the run of the whole array or structure. For a variable of a function block, that is the variable's run in every instance of the block.

**REQ-PMM-codegen-022** A variable passed to a `VAR_IN_OUT` parameter is listed, and so is the variable of a callee whose scalar output a call reads.

**REQ-PMM-codegen-023** A variable that no reference is made to is not listed.

**REQ-PMM-codegen-024** `LOAD_INDIRECT`, `STORE_INDIRECT`, `LOAD_ARRAY_DEREF` and `STORE_ARRAY_DEREF` state the form of the type the lowered program gives the value: its width, its sign when it is narrower than 32 bits, or that it is a reference.

**REQ-PMM-codegen-025** A program the compiler accepts runs as it did before the check: a reference bound to a variable that is held the same way reads and writes it.

**REQ-PMM-codegen-026** An output or the result of a function or method is listed as the value its own variable holds. The lowered program makes it a reference to the caller's place, and the bytecode backend keeps the value in the variable.

### What it costs

- **The container format** has a new version, for the table and for what an instruction states.
- **Each access through a reference** looks up its entry and compares, in every program. A program that only passes a `VAR_IN_OUT` argument pays it too. The cost has not been measured.
- **Every backend** traps on the same accesses. A bare machine address is not enough: a backend carries the variable's limits, and how it is held, beside the address, or uses the same table.

### The trap

An access that does not fit traps with a code of its own (V4013), and so does a reference that names no entry (V4012). A null reference keeps its code (V4004).

A program the compiler accepts can walk a pointer out of its variable, so an access that does not fit is a fault in the program, a `V4` code. A reference that names no entry is a `V4` code too. The maintainer decided so on 2026-12-27: it is reported as a fault in the program, whatever made the reference. At the instructions that follow a reference it takes the place of V9005 and V9008, which a made-up reference reached before ([issue 2527](https://github.com/ironplc/ironplc/issues/2527)). V9005 and V9008 still report a variable or an offset that an instruction names itself.

### What the check does not answer

The check says whether an access fits the variable a reference names. It does not say whether that is the variable the program means: the two cases in the [overview](#overview) are separate, and [a variable that lives only during a call](#a-pointer-to-a-variable-that-lives-only-during-a-call) has a check of its own.

It also does not judge an access that uses no reference. An instruction that names its variable and its type itself is as the compiler wrote it, and checking that is what bytecode verification ([ADR-0006](../adrs/0006-bytecode-verification-requirement.md)) is for.

## What a pointer is

A reference says **which variable** it names. The place in that variable is **an address**, which arithmetic can change. Arithmetic never changes the variable. A third part, the call, is for a variable that [lives only during a call](#a-pointer-to-a-variable-that-lives-only-during-a-call).

```
 63            48 47            32 31                              0
+----------------+----------------+---------------------------------+
|      call      |    variable    |        32-bit address           |
+----------------+----------------+---------------------------------+
```

The [object table](#what-the-check-needs) holds two more things for each entry: how many bytes the variable has and how they map to storage, and a range of 32-bit addresses. The ranges do not overlap, and at least one unused address lies between two of them, so the address one past the end of a variable is never the start of another.

`ADR(a[i])` and `ADR(s.x)` name the entry of the whole array or structure, at the address of the element or the field. So a pointer may move between the elements and fields of one variable, and never out of it. A field of a function block is a variable of its own.

`NULL` has address 0 and names no variable. Adding to it changes the address, but it still names no variable, so an access through it always traps.

**There is one kind of reference.** A `POINTER TO`, a `REF_TO` and a `REFERENCE TO` all have this form. What a program may do with one is decided by the flags: without `--allow-ref-arithmetic` and `--allow-ref-type-punning` a program cannot move a reference or view another type through it. Every reference in such a program names a variable, an element or a field of its own type, so the check finds nothing to refuse there. It is made all the same.

The `twincat` dialect enables both flags, as `codesys` and `rusty` do. TcUnit is compiled with that dialect and needs both.

### What operations mean

- `p + n` and `p - n` add bytes to the address. The result may lie outside the variable; using it for an access traps.
- `p - q` is a `DWORD`, the difference of the addresses.
- `p = q`, `p < q` and the like compare the addresses.
- A pointer assigned to a `DWORD`, or compared with one, gives its 32-bit address. So `last := p + n` with `last` a `DWORD`, then `p <= last`, works, and `p = 0` is true of `NULL` and of no other pointer.
- A `DWORD` assigned to a pointer is refused. The number no longer says which variable it came from, so an access could not be checked.
- `p^` of an elementary type reads or writes that type's bytes at the address. It traps unless all of them are in the variable.
- `p^` of a structure type, and `p^.x`, read or write the bytes of the structure, or of its field, at the address. So a structure can be laid over a buffer of bytes.
- `p^` of a string type needs a string variable of the same encoding, and traps on any other. It reads from the address to the string's end. A store stops where the variable's capacity ends, as an ordinary store to a string does.
- `p^` of a function block type calls the instance or one of its methods, or reaches one of its variables. It needs an instance of that block, or of a block that extends it, and traps on any other. The compiler binds such a pointer to those instances and no others ([the rule](#the-rule)). TcUnit's runner reaches every test suite this way, through a pointer to the block they all extend. That block's body is empty, so TcUnit needs the call to run the body of the instance's own block. Which body such a call runs is the second phase of [ADR-0041](../adrs/0041-staged-method-and-interface-dispatch.md), which is not decided.
- `ADR(a[i])` is the address of the element, and `p[i]` is `(p + i * SIZEOF(T))^`, as in CODESYS and TwinCAT ([issue 2532](https://github.com/ironplc/ironplc/issues/2532)).
- `MEMCPY(dest, src, n)` copies `n` bytes, and traps unless the `n` bytes at each address lie inside one variable. `MEMSET` and `MEMCMP` are checked the same way. They are library functions, and [TcUnit support](tcunit-support.md) lists `MEMCPY` among those its compatibility libraries need. This design gives them the bytes and the limits; how they are declared is a separate design.
- A `PVOID` is a pointer with no type. It can be passed, compared, and assigned to and from any pointer, and it cannot be followed. [ADR and POINTER TO](adr-and-pointer-to.md) left the name out until a library needed it, and a function that copies from any pointer does.

A pointer to an array longer than its variable, such as `POINTER TO ARRAY[0..32000] OF BYTE`, is safe, because an index past the variable's real end traps.

### How the bytecode VM gives a variable its bytes

The VM holds every array element and structure field in an 8-byte slot ([ADR-0026](../adrs/0026-structure-memory-layout.md)), and that does not change. An access through a pointer, and a copy, map each byte to the slot that holds it. Storage and every other access stay as they are, so only accesses through a pointer and copies pay for the translation.

| | |
|---|---|
| **A variable in a slot of its own** | Its bytes are read from the slot and written back into it |
| **An array or a structure** | Each byte maps to the slot of the element or field it belongs to |
| **A union with a string or array member** | That union alone is stored as its bytes |
| **Padding in a structure** | Has no storage |

How a string is stored does not change. Its characters are already bytes, one after another, behind a header that holds its length. The zero is not stored: a read of the byte after the text gives 0, and a write through a pointer first puts a zero there, then updates the length in the header. So writing a zero shortens the string, and writing over the zero lengthens it to the next one. Writing anything but zero in the last of the `n + 1` bytes traps, since the string would have no end. Stores that do not go through a pointer never look past the length, so they stay as they are.

### What this gives, and what it costs

| | |
|---|---|
| **OSCAT patterns** | The arithmetic (48), the comparisons (7), the array bounds (1), and of the 44 every one that does not turn a `DWORD` back into a pointer. The counts above do not show whether any does. |
| **`MEMCPY`** | A checked copy of bytes. The bytes of strings, arrays and structures are also the rule ADR-0073 needs for the union members it leaves for later. |
| **Bytecode verifier** | The proposed rule R0303, which says that a reference's type matches its variable's, cannot hold: the type behind a pointer is known only at run time. The run-time check stands alone. |
| **Other backends** | Beside the check, the lowered program needs operations for pointer addition, difference and comparison, for a load and a store of a type through a pointer, and for a copy of bytes, each with the one meaning above. A backend must also give each value the bytes above, whatever its own layout is. |

## A pointer to a variable that lives only during a call

A function's inputs, outputs and local variables exist only during the call, and so do a method's, and any `VAR_TEMP`. A pointer to one that is followed after the call reads whatever a later call left there on the bytecode VM, and freed memory on a backend with a real stack. So the danger is not taking the address but using it after the call.

Programs take these addresses. OSCAT takes the address of a function's input and uses it before the function returns. TcUnit does the same with a method's input, output, local variable and result, and with a property's value. It also gives some of these addresses to the inputs of a library block. The inputs keep them after the method returns, and each call gives the block the addresses that call uses.

`--allow-ref-stack-variables` chooses between refusing the address and checking its use ([ADR-0091](../adrs/0091-a-pointer-to-a-calls-variable-is-checked-when-it-is-followed.md)):

- **Without the flag, `ADR` of such a variable is P2029.** That includes the variables [issue 2122](https://github.com/ironplc/ironplc/issues/2122) lists: a function's local variables, a method's variables, and a `VAR_IN_OUT`. So REQ-PTR-codegen-531, which lets a function return the address of its own `VAR_IN_OUT`, holds only with the flag.
- **With the flag, the address may be taken, and following it is checked**, beside [the check](#the-check). The object table says which function such a variable belongs to. A function, method or body whose variables have their address taken counts its calls. `ADR` of such a variable puts the count in the pointer, and an access traps unless that same call is still running. So the pointer works in the function and in everything it calls, and traps once the function has returned. Comparing or copying the pointer never traps; only following it does.
- **The `twincat` dialect enables the flag**, as `codesys` and `rusty` do.

With the flag:

- The compiler still reports (P2029) the two cases the CODESYS page warns against, where one statement shows them: the address stored in the function's result or an output, and the address stored in a global variable.
- `ADR` of a `VAR_IN_OUT` names the caller's variable and lasts as long as that does.
- The lowered program relies on a reference never outliving what it names ([Lowered Program](lowered-program.md)). That becomes: a reference is never followed after what it names is gone. A backend that keeps a call's variables on a stack makes the check before the access.
- A mistake is found when the program runs, not when it compiles.
- The count has 16 bits, so a pointer kept across exactly 65,536 calls of its function passes the check again. It then names the running call's own variable, so the access is still to a variable that exists.

## Open questions

A rule of this document gets its requirement ID together with its conformance test. [The check](#the-check) has them; the other rules do not yet.

- What the check costs when a program runs. Every access through a reference pays it, and it has not been measured.
- Whether a backend that compiles a program to machine code may leave out a check it can prove never fails, as a compiler removes a bounds check on an array. The bytecode VM makes every check.
- What the `pValue` of an `ANY` argument names, and how long it lasts, above all when the argument is not a variable.
- What the bytes of a string after its first zero read as. Writing over the zero lengthens the string to the next one, so these bytes decide how long it becomes. TcUnit appends to a string that way, and copies a string by the size of its variable.
- Whether OSCAT turns a `DWORD` back into a pointer, which this design refuses. TcUnit does not. The address ranges would also allow finding the variable from the address, at the cost that a program could then reach any variable whose address it computes.
- How OSCAT's 44 mismatched pointers divide between same-size pairs, string bytes, wider or narrower views, and pointers kept in a `DWORD`.
- What the vendors' compilers do with `ADR` of a function's input. The pages do not say; compiling a small program with each would.
- Which packing limit the `codesys` dialect uses when a structure has no `pack_mode`.
- Whether a value written one byte at a time into an enumeration or a subrange should trap before the last byte is written.
- What a `BOOL` gives in CODESYS and TwinCAT when its byte holds a value other than 0 or 1, which ADR-0073 also asks.
