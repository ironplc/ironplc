# Spec: Bytecode Container Format

## Overview

This spec defines the binary container format for IronPLC bytecode files. The container packages compiled bytecode with metadata and type information — and, once ADR-0007 is implemented, cryptographic signatures — into a single file that the VM loads before execution.

The format builds on:

- **[ADR-0006](../adrs/0006-bytecode-verification-requirement.md)**: Bytecode verification as a requirement — the VM must verify or signature-validate bytecode before execution
- **[ADR-0007](../adrs/0007-dual-signature-integrity-model.md)**: Dual-signature integrity model — content and debug sections have independent signatures
- **[Bytecode Instruction Set](bytecode-instruction-set.md)**: The instruction set this container packages
- **[Debugger Support](debugger-support.md)**: Debugger architecture that consumes the debug section defined here

## Design Goals

1. **Fail-fast resource check** — the VM reads a fixed-size header and immediately knows whether it has enough RAM/flash to run the program, before allocating anything
2. **Streamable** — sections appear in a fixed order so the VM can process the file in a single forward pass
3. **Strippable** — the debug section can be removed without invalidating the content signature
4. **Self-describing** — the file contains all metadata the verifier needs; no external symbol tables or separate configuration files

## File Layout

**REQ-CF-container-004** All multi-byte values are little-endian, matching the instruction set encoding.

**REQ-CF-container-010** Sections appear in this fixed order: file header, content signature, debug signature (optional), task table, type section (optional), constant pool, code section, debug section (optional).

**REQ-CF-container-011** Each section begins at the byte where the previous present section ends, with no padding; with no signature sections present, the task table therefore begins at offset 256, immediately after the header.

**REQ-CF-container-012** A section that is absent has both its directory offset and its directory size equal to zero.

```
┌─────────────────────────────────────────┐  offset 0
│ File Header (256 bytes, fixed size)     │
├─────────────────────────────────────────┤  offset 256
│ Content Signature Section (planned)     │
├─────────────────────────────────────────┤
│ Debug Signature Section (planned,       │
│   optional)                             │
├─────────────────────────────────────────┤
│ Task Table Section                      │
├─────────────────────────────────────────┤
│ Type Section (optional)                 │
├─────────────────────────────────────────┤
│ Constant Pool Section                   │
├─────────────────────────────────────────┤
│ Code Section                            │
├─────────────────────────────────────────┤
│ Debug Section (optional)                │
└─────────────────────────────────────────┘
```

The task table format is defined in [Task Support Design](61131-task-support.md).

> **Status — signature sections.** The content and debug signature sections that ADR-0007 defines are planned and not yet emitted or read; their directory entries are written as zero, so today the task table is the first section after the header. The hashes those signatures would sign — `content_hash` and `debug_hash` — are computed and checked (see [Content Hash Scope](#content-hash-scope)). See [Content Signature Section](#content-signature-section) and the Implementation Status in [ADR-0007](../adrs/0007-dual-signature-integrity-model.md).

## File Header

**REQ-CF-container-001** The header is exactly 256 bytes.

The VM reads this in a single read and decides whether to proceed.

The header is organized into four logical regions:

1. **Identification** (bytes 0-7): magic, version, profile, flags
2. **Hashes** (bytes 8-135): content, reserved (formerly source_hash), debug, layout hashes
3. **Section directory** (bytes 136-191): offset/size pairs for each section. The directory lists the type section before the task table, which is the order the fields were allocated, not the file order (see [File Layout](#file-layout))
4. **Runtime parameters** (bytes 192-217): stack/memory budgets, counts, I/O image sizes

Per-file source integrity lives in the debug section's `SOURCE_FILE_TABLE` (tag 6), not in this header. The 32-byte slot at bytes 40-71 was formerly a single combined `source_hash` (SHA-256); it is now reserved and must be zero. The slot is preserved to keep the header layout stable; future revisions may reuse those bytes if a new top-level hash is ever needed.

**REQ-CF-container-005** The header field layout is as follows, totaling 256 bytes.

| Requirement | Offset | Field | Type | Description |
|-------------|--------|-------|------|-------------|
| **REQ-CF-container-002** | 0 | magic | u32 | `0x49504C43` ("IPLC" in ASCII) |
| **REQ-CF-container-003** | 4 | format_version | u16 | Container format version (currently 8; bumped to 2 from 1 by ADR-0033 opcode-encoding migration, then to 3 by ADR-0035 WSTRING string-header/constant-pool encoding tags, then to 4 by ADR-0054 explicit array element stride, then to 5 by retiring the BCD and `STRING_TO_*` builtin func_ids from before [behavior policies](behavior-policies.md), then to 6 by ADR-0087, under which the `LTIME` debug type tag counts nanoseconds, then to 7 by ADR-0089, for the object table that ends the type section, then to 8 by ADR-0089, for the form each instruction that follows a reference to a value states) |
| | 6 | profile | u8 | Reserved for future VM profile definitions; must be zero |
| **REQ-CF-container-007** | 7 | flags | u8 | Bit 0: has system uptime variables (`FLAG_HAS_SYSTEM_UPTIME`), which occupy variable slots 0 and 1, so a container setting it must declare at least two variables (rejected at load with trap `V9019` otherwise); Bit 1: has debug section (`FLAG_HAS_DEBUG_SECTION`); Bit 2: has type section (`FLAG_HAS_TYPE_SECTION`); Bit 3: has the time of day variable (`FLAG_HAS_SYSTEM_TIME_OF_DAY`), in slot 2 when bit 0 is set and in slot 0 otherwise, which must be declared likewise; bits 4–7 reserved. No bit indicates a signature section (see below) |
| | 8 | content_hash | [u8; 32] | BLAKE3 over the masked header, task table, type section, constant pool and code section (see Content Hash Scope). All zeros means no hash was computed |
| | 40 | reserved_hash_slot | [u8; 32] | Reserved (formerly `source_hash`); must be zero. Per-file source integrity is now in the debug section's `SOURCE_FILE_TABLE` (tag 6). |
| | 72 | debug_hash | [u8; 32] | BLAKE3 over debug section (all zeros if no debug section, or if no hash was computed) |
| | 104 | layout_hash | [u8; 32] | BLAKE3 over the memory layout signature (see Layout Hash and Online Change). **Planned** — currently written as all zeros |
| | 136 | sig_section_offset | u32 | Offset of content signature section (0 if absent) |
| | 140 | sig_section_size | u32 | Size of content signature section |
| | 144 | debug_sig_offset | u32 | Offset of debug signature section (0 if absent) |
| | 148 | debug_sig_size | u32 | Size of debug signature section |
| | 152 | type_section_offset | u32 | Offset of type section (0 if stripped) |
| | 156 | type_section_size | u32 | Size of type section |
| | 160 | task_section_offset | u32 | Offset of task table section (0 if absent; see [Task Support Design](61131-task-support.md)) |
| | 164 | task_section_size | u32 | Size of task table section |
| | 168 | const_section_offset | u32 | Offset of constant pool section |
| | 172 | const_section_size | u32 | Size of constant pool section |
| | 176 | code_section_offset | u32 | Offset of code section |
| | 180 | code_section_size | u32 | Size of code section |
| | 184 | debug_section_offset | u32 | Offset of debug section (0 if absent) |
| | 188 | debug_section_size | u32 | Size of debug section |
| | 192 | max_stack_depth | u16 | Maximum operand stack depth across all functions |
| | 194 | max_call_depth | u16 | Maximum call nesting depth, counting the entry frame. Must be `>= 1`; codegen always writes at least `1`. A value of `0` is invalid (field not computed) and is rejected at load with trap `V9017`. |
| | 196 | num_variables | u16 | Total variable table entries (including compiler-generated hidden variables) |
| | 198 | data_region_bytes | u32 | Total size of the mutable data region in bytes (compiler-summed across all variable-length variables: strings, arrays, FB instances) — see [ADR-0017](../adrs/0017-unified-data-region.md) |
| | 202 | num_temp_bufs | u16 | Number of temporary buffers for string operations |
| | 204 | max_temp_buf_bytes | u32 | Size of the largest temporary buffer in bytes |
| | 208 | num_functions | u16 | Number of function entries in the code section |
| | 210 | num_fb_types | u16 | Number of FB type descriptors in the type section |
| | 212 | input_image_bytes | u16 | Total input process image size in bytes (%I) |
| | 214 | output_image_bytes | u16 | Total output process image size in bytes (%Q) |
| | 216 | memory_image_bytes | u16 | Total memory region size in bytes (%M) |
| **REQ-CF-container-006** | 218 | reserved | [u8; 38] | Reserved for future use; must be zero |

**REQ-CF-container-013** Flag bit 1 (`FLAG_HAS_DEBUG_SECTION`, `0x02`) is set if and only if the container carries a debug section.

**REQ-CF-container-014** Flag bit 2 (`FLAG_HAS_TYPE_SECTION`, `0x04`) is set if and only if the container carries a type section.

**REQ-CF-container-015** Flag bits 3–7 are reserved and written as zero; a signature section's presence is given by its directory entry alone, not by a flag bit.

**REQ-CF-container-016** A container with no signature sections has `sig_section_offset`, `sig_section_size`, `debug_sig_offset` and `debug_sig_size` all zero.

**REQ-CF-codegen-025** The compiler does not yet compute `layout_hash`; it writes it as zeros, and a reader must not validate it. Tracked by the Implementation Status in [ADR-0007](../adrs/0007-dual-signature-integrity-model.md) and [issue #1583](https://github.com/ironplc/ironplc/issues/1583).

**REQ-CF-codegen-026** Every container the compiler writes carries a nonzero `content_hash` and, when it has a debug section, a nonzero `debug_hash`, each reproducible from the section bytes the compiler wrote (see [Content Hash Scope](#content-hash-scope)).

**REQ-CF-codegen-035** `num_variables` counts every variable-table slot the program takes, a scratch slot, a function block's copy slots and the slots of its `VAR_TEMP` included, so the table holds at most 65,535 slots, numbered `0` to `65,534` (`0xFFFF` names no variable); the compiler reports a program that needs more as P9997 rather than writing a container.

### Resource Budget Calculation

The VM uses the resource summary fields to compute the total RAM requirement before allocating:

```
ram_required =
    (max_stack_depth × slot_size)               // operand stack
  + (max_call_depth × frame_size)               // call stack
  + (num_variables × variable_slot_size)         // variable table (slot table)
  + data_region_bytes                            // unified data region (strings, arrays, FB instances)
  + (num_temp_bufs × max_temp_buf_bytes)         // temporary string buffers
  + input_image_bytes                            // input process image snapshot
  + output_image_bytes                           // output staging buffer
  + memory_image_bytes                           // memory region (%M)
```

If `ram_required` exceeds available RAM, the VM rejects the program at load time with a clear error, before allocating anything.

String buffers use a length-prefix format with no null terminator. The length prefix is the sole indicator of string extent. See the [Runtime Execution Model](runtime-execution-model.md) for the full memory budget and string buffer lifecycle.

## Content Signature Section

> **Status: planned, not implemented.** No compiler emits this section and no VM reads one; `sig_section_offset` and `sig_section_size` are always zero. [ADR-0006](../adrs/0006-bytecode-verification-requirement.md) and [ADR-0007](../adrs/0007-dual-signature-integrity-model.md) record the gap in their Implementation Status sections; [issue #1583](https://github.com/ironplc/ironplc/issues/1583) tracks the work. The format below is the design the implementation will follow.

Present when `sig_section_offset` is nonzero. Once implemented, the PLC will reject bytecode without a content signature (ADR-0006, ADR-0007).

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | algorithm | u8 | 0=Ed25519, 1=ECDSA-P256 |
| 1 | key_id_length | u8 | Length of key identifier (0–64) |
| 2 | key_id | [u8; N] | Key identifier (N = key_id_length); used to select the verification key |
| 2+N | signature | [u8; 64] | Signature over `content_hash` from the file header |

The `key_id` is an opaque identifier that the VM uses to look up the corresponding public key from its key store. The key store configuration is a deployment concern outside this spec.

## Debug Signature Section

Planned, not implemented — the same status as the content signature section; `debug_sig_offset` and `debug_sig_size` are always zero.

Present when `debug_sig_offset` is nonzero, which requires a debug section (`flags` bit 1). Same format as the content signature section, but signs `debug_hash` instead of `content_hash`. May use a different algorithm or key than the content signature.

## Type Section

Present when `flags` bit 2 is set. Required for on-device verification (ADR-0006). May be stripped for constrained targets using the signature fallback.

The type section describes the aggregate types a program uses. The interpreter reads the array descriptors (element stride and bounds) and the user FB descriptors (body dispatch) at runtime; the FB type descriptors are for the verifier. The [object table](#object-table) is the record that [ADR-0089](../adrs/0089-every-access-through-a-reference-is-checked-when-it-runs.md) requires for checking an access through a reference.

**REQ-CF-container-018** The type section starts with three sub-tables in this order, each prefixed by a u16 count: FB type descriptors, array descriptors, user FB descriptors.

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | num_fb_types | u16 | Number of FB type descriptors |
| 2 | fb_types | [FbTypeDescriptor; num_fb_types] | Variable size each (see below) |
| varies | num_arrays | u16 | Number of array descriptors |
| varies | arrays | [ArrayDescriptor; num_arrays] | 12 bytes each |
| varies | num_user_fb_types | u16 | Number of user FB descriptors |
| varies | user_fb_types | [UserFbDescriptor; num_user_fb_types] | 8 bytes each |
| varies | object_table | ObjectTable | Variable size (see [Object Table](#object-table)) |

### FB Type Descriptors

Each FB type descriptor defines the field layout for a function block type.

**REQ-CF-container-021** Each FB type descriptor is a 4-byte header followed by `num_fields` FieldEntry records:

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | type_id | u16 | Unique type ID (matches FB_CALL operand) |
| 2 | num_fields | u8 | Number of fields |
| 3 | reserved | u8 | Reserved; must be zero |
| 4 | fields | [FieldEntry; num_fields] | Field descriptors |

**REQ-CF-container-008** Each FieldEntry is 4 bytes (fixed size):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | field_type | u8 | Field type (same encoding as VarEntry.var_type) |
| 1 | reserved | u8 | Reserved; must be zero |
| 2 | field_extra | u16 | For STRING/WSTRING: max length in characters. For FB_INSTANCE: nested fb_type_id. For other types: 0. |

The verifier (planned) checks that every FB_STORE_PARAM/FB_LOAD_PARAM `field` index is within `num_fields` for the target FB type.

Type IDs and field indices are compiler-assigned. The compiler must produce deterministic assignments across compilations using the ordering rules in [Deterministic Ordering](#deterministic-ordering).

### Array Descriptors

Each array descriptor defines the element type, total element count and element stride for one array shape. The compiler normalizes all array indices to 0-based before emitting `LOAD_ARRAY`/`STORE_ARRAY`, so the descriptor stores a flat element count rather than per-dimension bounds. Original IEC 61131-3 bounds are preserved in the debug section.

**REQ-CF-container-019** Each ArrayDescriptor is 12 bytes (fixed size):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | element_type | u8 | Element type (same encoding as VarEntry.var_type) |
| 1 | reserved | u8 | Reserved; must be zero |
| 2 | total_elements | u32 | Total number of elements across all dimensions |
| 6 | element_extra | u16 | For STRING/WSTRING elements: max length. For FB elements: fb_type_id. |
| 8 | element_stride | u32 | Byte distance between the starts of consecutive elements (ADR-0054) |

`element_stride` is the element's own size, except for a STRING/WSTRING that each element of an array of structures holds in the same place, such as a STRING field of the element, where it is the size of one structure. The reader rejects a STRING/WSTRING stride smaller than one element (elements would overlap) and, for every other element type, any stride other than one 8-byte slot, because `LOAD_ARRAY`/`STORE_ARRAY` always step by one slot.

The VM reads these descriptors at runtime to size array elements and bound array accesses. The verifier (planned) checks that every LOAD_ARRAY/STORE_ARRAY descriptor index references a valid array descriptor and that the descriptor's `element_type` is valid.

The descriptor carries neither the declared bounds nor a structure element type, and two arrays of the same size share one descriptor, so it cannot serve a debugger. The debug section's ARRAY_TYPE sub-table (tag 10, [Variable Inspection Model](variable-inspection-model.md) §1.4) carries those, and a codegen test keeps the two consistent.

### User FB Descriptors

Each user FB descriptor maps a user-defined `FUNCTION_BLOCK` type to the compiled function that implements its body, the variable-table offset where its fields are mapped, and the number of data-region fields in an instance.

**REQ-CF-container-020** Each UserFbDescriptor is 8 bytes (fixed size):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | type_id | u16 | FB type ID (matches FB_CALL operand) |
| 2 | function_id | u16 | Function ID of the compiled FB body |
| 4 | var_offset | u16 | Variable-table offset where the instance's fields are mapped |
| 6 | num_fields | u8 | Number of data-region fields in an instance |
| 7 | reserved | u8 | Reserved; must be zero |

### Object Table

The object table records variables a reference can name: where each is stored, and how it is held, down to each element and field ([Pointers and the Bytes of a Value](pointer-memory-model.md#what-the-check-needs)). A whole array or structure is one object.

**REQ-CF-container-046** The object table follows the user FB descriptors, and is three lists in this order: held types prefixed by a u16 count, slot objects prefixed by a u16 count, and run objects prefixed by a u32 count.

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | num_held_types | u16 | Number of held types |
| 2 | held_types | [HeldType; num_held_types] | Variable size each (see below) |
| varies | num_slot_objects | u16 | Number of slot objects |
| varies | slot_objects | [SlotObject; num_slot_objects] | 4 bytes each |
| varies | num_run_objects | u32 | Number of run objects |
| varies | run_objects | [RunObject; num_run_objects] | 8 bytes each |

A type section always ends with an object table. One with nothing to record is the three counts, each zero.

#### Held types

A held type says how one value is held in storage. Objects, arrays and structures name a held type by its index in the list.

**REQ-CF-container-047** A held type starts with a `kind` byte: 0 = scalar, 1 = reference, 2 = string, 3 = array, 4 = structure. A type section with any other kind is rejected with `ContainerError::InvalidHeldType`.

| Kind | Layout after the kind byte | Bytes on disk | Size of a value |
|------|----------------------------|---------------|-----------------|
| 0 scalar | `form` (u8) | 2 | 8: one slot |
| 1 reference | reserved (u8) | 2 | 8: one slot |
| 2 string | `char_width` (u8), `max_length` (u16) | 4 | The 6-byte string header, then `max_length` code units of `char_width` bytes |
| 3 array | reserved (u8), `element` (u16), `count` (u32), `stride` (u32) | 12 | `count` × `stride` |
| 4 structure | reserved (u8), `num_fields` (u16), `size` (u32), then `num_fields` fields of `offset` (u32), `held_type` (u16) | 8 + 6 × `num_fields` | `size` |

An array has `count` elements of the held type `element`, each `stride` bytes after the one before. A structure's field starts `offset` bytes from the start of the structure.

**REQ-CF-container-048** The `form` of a scalar is: 0 = BOOL, 1 = S8, 2 = U8, 3 = S16, 4 = U16, 5 = B32, 6 = B64. A type section with any other form is rejected with `ContainerError::InvalidHeldType`.

A form says how the value fills its slot. A value narrower than 32 bits is extended by its own type's sign, so S8 and U8 differ, and S16 and U16. A 32-bit value of any type is B32, and a 64-bit value of any type is B64.

#### Objects

**REQ-CF-container-049** A slot object is 4 bytes: `var_index` (u16), then `held_type` (u16). A run object is 8 bytes: `data_offset` (u32), `held_type` (u16), then 2 reserved bytes.

A slot object is a slot of the variable table. When its held type is a scalar or a reference, the slot holds the value. When it is a string, an array or a structure, the slot holds the offset of the variable's run of the data region, and the table lists that run too, as a run object of the same held type: the VM follows a reference to the slot only to a run the table lists ([REQ-PMM-vm-009](pointer-memory-model.md#what-the-bytecode-vm-checks)).

A run object is a run of the data region. It starts at `data_offset`, and its size is the size of a value of its held type.

#### Checking the table

A check made against the table is only as good as the table, so a table is checked against the container that carries it. `ObjectTable::validate` makes the check, given the header's `num_variables` and `data_region_bytes`, and reports the first defect it finds.

**REQ-CF-container-050** A held type that names an element or a field type whose index is not lower than its own is a defect, so held types cannot form a cycle.

**REQ-CF-container-051** An array with no elements, with a `stride` smaller than the size of its element, or with a size that does not fit in 32 bits, is a defect.

**REQ-CF-container-052** A structure with a field that starts before the end of the field ahead of it, or that ends past the structure's `size`, is a defect.

**REQ-CF-container-053** A slot object or a run object that names a held type the table does not have is a defect.

**REQ-CF-container-054** A slot object whose `var_index` is not higher than that of the slot object ahead of it, or is not lower than `num_variables`, is a defect. So no slot has two objects.

**REQ-CF-container-055** A run object that starts before the end of the run object ahead of it, or that ends past `data_region_bytes`, is a defect. So no two runs overlap.

**REQ-CF-vm-001** The VM rejects a container whose object table has a defect when it loads the container, before any code runs, with `Trap::InvalidObjectTable` (V9022).

### Variable Table (planned, not emitted)

> **Status.** The type section carries no variable table today: the load-time verifier that would consume it (ADR-0006) does not exist, and the interpreter uses compiler-assigned indices directly. The layout below is retained because [Layout Hash and Online Change](#layout-hash-and-online-change) is defined over it.

The variable table describes the type of each variable slot. The verifier uses types to check that LOAD_VAR/STORE_VAR opcodes use the correct typed variant.

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | count | u16 | Number of variable entries (must match header `num_variables`) |
| 2 | entries | [VarEntry; count] | Variable descriptors |

Each VarEntry (4 bytes, fixed size):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | var_type | u8 | Type encoding (see below) |
| 1 | flags | u8 | Bit 0: is array (see array descriptors) |
| 2 | extra | u16 | For STRING/WSTRING: max length. For FB_INSTANCE: fb_type_id. For arrays: array descriptor index. |

**REQ-CF-container-009** The `var_type` / `field_type` encoding is: 0=I32, 1=U32, 2=I64, 3=U64, 4=F32, 5=F64, 6=STRING, 7=WSTRING, 8=FB_INSTANCE, 9=TIME, 10=SLOT. The SLOT type represents a heterogeneous structure field slot (8-byte slot for flattened struct layouts).

Variable indices are compiler-assigned. The compiler must produce deterministic indices across compilations using the ordering rules in [Deterministic Ordering](#deterministic-ordering) to ensure that the same source program (with only logic changes) produces compatible bytecode.

### Function Signatures (planned, not emitted)

> **Status.** Not emitted; same reason as the variable table.

Each function signature describes the parameter and return types for a function.

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | function_id | u16 | Function ID (matches CALL operand) |
| 2 | num_params | u8 | Number of parameters |
| 3 | return_type | u8 | Return type (same encoding as var_type); 0xFF = void |
| 4 | param_types | [u8; num_params] | Parameter types |

## Constant Pool Section

The constant pool stores literal values referenced by LOAD_CONST_* instructions.

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | count | u16 | Number of constant entries |
| 2 | entries | [ConstEntry; count] | Constant values |

**REQ-CF-container-024** Each ConstEntry is a 4-byte header followed by exactly `size` value bytes:

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | const_type | u8 | 0=I32, 1=U32, 2=I64, 3=U64, 4=F32, 5=F64, 6=STRING_LITERAL, 7=WSTRING_LITERAL |
| 1 | char_width | u8 | Per-code-unit byte width for string entries: 1=STRING (Latin-1), 2=WSTRING (UTF-16LE); 0 for non-string entries. `const_type` remains authoritative for the encoding (ADR-0035). |
| 2 | size | u16 | Size of value in bytes (4, 8, or variable for strings; u16 to accommodate string literals exceeding 255 bytes) |
| 4 | value | [u8; size] | Little-endian value bytes for primitives. For strings: the raw character bytes (Latin-1 for STRING, UTF-16LE for WSTRING) with no length prefix; `size` is the only length. |

The verifier (planned) checks that every LOAD_CONST_* index is within `count` and that the constant type matches the opcode variant (e.g., LOAD_CONST_I32 references a type-0 entry).

## Code Section

The code section contains the bytecode for all functions and FB bodies.

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | function_directory | [FuncEntry; num_functions] | Directory of function entry points |
| varies | bytecode_bodies | [u8; ...] | Concatenated bytecode bodies |

**REQ-CF-container-022** Each FuncEntry is 16 bytes (fixed size):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | function_id | u16 | Function ID |
| 2 | code_offset | u32 | Offset from start of bytecode_bodies |
| 6 | code_length | u32 | Length of this function's bytecode in bytes |
| 10 | max_stack_depth | u16 | Maximum operand stack depth for this function |
| 12 | num_locals | u16 | Number of local variable slots |
| 14 | num_params | u16 | Number of parameter slots the function receives |

**REQ-CF-container-023** `bytecode_bodies` begins immediately after the directory, so a function's body starts at `code_section_offset + 16 × num_functions + code_offset` in the file.

**REQ-CF-codegen-036** The compiler lists each function in `function_directory` at the index equal to its `function_id`, so a reader finds function `n`, the one a `CALL`, `METHOD_CALL` or `FB_CALL` naming `n` runs, at entry `n`.

The per-function `max_stack_depth` allows the verifier to check stack bounds per-function. The header's `max_stack_depth` is the maximum across all functions.

## Debug Section

Present when `flags` bit 1 is set. Can be stripped without invalidating the content signature. Will have its own signature (the planned debug signature section).

The debug section uses a **tagged sub-table** layout. A directory at the start lists every sub-table by type tag and byte size. A reader skips unknown tags by size, so future sub-tables (e.g., LD rung maps, FBD network maps) can be added without breaking existing readers.

### Section Layout

```
┌──────────────────────────────────────────────────────────────┐
│ Debug Section Header                                          │
│   sub_table_count: u16                                       │
│   directory: [SubTableEntry; sub_table_count]                │
├──────────────────────────────────────────────────────────────┤
│ Sub-table payloads (concatenated, in directory order)         │
│   payload[0]: [u8; directory[0].size]                        │
│   payload[1]: [u8; directory[1].size]                        │
│   ...                                                         │
│   payload[N-1]: [u8; directory[N-1].size]                    │
└──────────────────────────────────────────────────────────────┘
```

Each SubTableEntry (8 bytes):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | tag | u16 | Sub-table type identifier (see tag registry below) |
| 2 | _reserved | u16 | Must be zero |
| 4 | size | u32 | Size of this sub-table's payload in bytes |

To find the data for sub-table at directory index `i`, compute:

```
payload_offset = 2 + (8 × sub_table_count) + sum(directory[0..i].size)
```

### Tag Registry

| Tag | Name | Status | Description |
|-----|------|--------|-------------|
| 0 | SOURCE_TEXT | v1 | Embedded source text (UTF-8) |
| 1 | LINE_MAP | v1 | Bytecode offset → source line/column mappings |
| 2 | VAR_NAME | v1 | Variable names with scope and type metadata. Format version 4 replaces `iec_type_tag` with a type reference and adds the static `data_offset`; see [Variable Inspection Model](variable-inspection-model.md) §1.2 |
| 3 | FUNC_NAME | v1 | Function/POU name mappings |
| 4 | STRING_LAYOUT | implemented; retired in format version 4 | String variable layout: var_index → (data_offset, max_length) (`compiler/container/src/debug_section.rs`). Folded into VAR_NAME by [Variable Inspection Model](variable-inspection-model.md); the tag is not reused |
| 5 | COMPOSITE_TYPE | in development (format version 4) | Structure and function block type layouts: fields with names, sections, byte offsets and type references. Subsumes the earlier FB_FIELD_NAME plan. See [Variable Inspection Model](variable-inspection-model.md) §1.3 |
| 6 | SOURCE_FILE | v1 | Source file table: `(path, BLAKE3 content hash)` per file. `LineMapEntry.file_id` indexes into this table. |
| 7 | LD_RUNG_MAP | reserved | Ladder Diagram rung ID → bytecode mappings |
| 8 | FBD_NETWORK_MAP | reserved | Function Block Diagram network/element mappings |
| 9 | ENUM_DEF | implemented | Enumeration type → ordinal-ordered value names (`compiler/container/src/debug_section.rs`). Format version 4 sorts entries by type name so they can be indexed |
| 10 | ARRAY_TYPE | in development (format version 4) | Array type layouts: element type reference, element stride and declared bounds per dimension. See [Variable Inspection Model](variable-inspection-model.md) §1.4 |
| 11 | READ_ONLY_VAR | implemented | Variables nothing outside the program may write, each with the reason (`compiler/container/src/debug_section.rs`). A section without it records nothing of which variables are read-only, which is not an empty table. See [Value-Level Variable Access](vm-variable-access.md) §3.1 |
| 12 | ENUM_VALUE | implemented | The value each member of an enumeration holds, for a type whose members do not all hold their positions (`compiler/container/src/debug_section.rs`). See [Enumeration Code Generation](enumeration-codegen.md) §7 |
| 13 | TASK_NAME | implemented | Task-table index → the task's name as the source declares it (`compiler/container/src/debug_section.rs`). See Tag 13 below |
| 14–65535 | — | reserved | Future use |

**Rules:**
- Each tag may appear **at most once** in the directory. A reader that encounters a duplicate tag discards the debug section.
- Tags may appear in **any order**. Readers must not assume a specific ordering.
- A reader that encounters an unknown tag **skips it** using the `size` field. This is the core extensibility mechanism.
- A required tag that is missing is treated as an empty table (count = 0).

### Sub-table Payload Formats

Each sub-table payload starts with its own item count, followed by the items. This is self-contained — the payload is parseable without the directory (the directory provides the size for skip-ability, but the count provides the item count for parsing).

Each name in the payloads below is written as a one-byte length followed by the name's UTF-8 bytes, so a name holds at most 255 bytes. These are a variable's name and type name (Tag 2), a function's name (Tag 3), an enumeration's type name and member names (Tags 9 and 12) and a task's name (Tag 13). A source file's path (Tag 6) has a two-byte length.

**REQ-CF-container-045** `DebugSection::long_names` yields each name of a variable, a type, a function, an enumeration, an enumeration member or a task that the section holds and that is longer than 255 bytes of UTF-8, in the order the section writes them.

**REQ-CF-codegen-046** The compiler refuses with P9997 a program for which it would write a name longer than 255 bytes into the debug section, so that it never writes a debug section that does not read back.

Garret decided on 2026-12-24 that such a program is refused rather than the length growing, and that the length grows only if TcUnit needs longer names. None of TcUnit 1.3.1's names comes close: the longest is 73 bytes, a function block's name in TcUnit's own tests, and the longest in the library is 54. Growing the length changes the format version.

**Tag 0 — SOURCE_TEXT:**

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | text | [u8; size] | UTF-8 source text (the entire payload is the text; size comes from the directory) |

**Tag 1 — LINE_MAP:**

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | count | u16 | Number of entries |
| 2 | entries | [LineMapEntry; count] | 10 bytes each |

Each LineMapEntry (10 bytes):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | function_id | u16 | Function containing this mapping |
| 2 | bytecode_offset | u16 | Offset within the function's bytecode |
| 4 | file_id | u16 | Index into the SOURCE_FILE_TABLE (tag 6); identifies which source file the line/column refer to. `0` in containers without a source file table. |
| 6 | source_line | u16 | Source line number (1-based) |
| 8 | source_column | u16 | Source column number (1-based, 0 = unknown) |

**Tag 2 — VAR_NAME:**

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | count | u16 | Number of entries |
| 2 | entries | [VarNameEntry; count] | Variable size each |

Each VarNameEntry (variable size, format version 3; format version 4 replaces `iec_type_tag` with a three-byte type reference and inserts a `data_offset: u32` before `name_length` — see [Variable Inspection Model](variable-inspection-model.md) §1.2, which is the authoritative layout once it lands):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | var_index | u16 | Variable table index |
| 2 | function_id | u16 | Owning function ID (0xFFFF = global scope) |
| 4 | var_section | u8 | IEC 61131-3 variable section (see encoding below) |
| 5 | iec_type_tag | u8 | Numeric type tag for value interpretation (see encoding below) |
| 6 | name_length | u8 | Length of variable name in bytes |
| 7 | name | [u8; name_length] | UTF-8 variable name |
| 7+N | type_name_length | u8 | Length of type name in bytes |
| 8+N | type_name | [u8; type_name_length] | UTF-8 type name (e.g., "DINT", "REAL", "TON") |

var_section encoding:

| Value | IEC 61131-3 Section |
|-------|---------------------|
| 0 | VAR |
| 1 | VAR_TEMP |
| 2 | VAR_INPUT |
| 3 | VAR_OUTPUT |
| 4 | VAR_IN_OUT |
| 5 | VAR_EXTERNAL |
| 6 | VAR_GLOBAL |

iec_type_tag encoding:

| Value | IEC Type | Interpretation |
|-------|----------|----------------|
| 0 | BOOL | Non-zero = TRUE, zero = FALSE |
| 1 | SINT | Signed 8-bit integer |
| 2 | INT | Signed 16-bit integer |
| 3 | DINT | Signed 32-bit integer |
| 4 | LINT | Signed 64-bit integer |
| 5 | USINT | Unsigned 8-bit integer |
| 6 | UINT | Unsigned 16-bit integer |
| 7 | UDINT | Unsigned 32-bit integer |
| 8 | ULINT | Unsigned 64-bit integer |
| 9 | REAL | IEEE 754 single-precision float |
| 10 | LREAL | IEEE 754 double-precision float |
| 11 | BYTE | Unsigned 8-bit, display as hex |
| 12 | WORD | Unsigned 16-bit, display as hex |
| 13 | DWORD | Unsigned 32-bit, display as hex |
| 14 | LWORD | Unsigned 64-bit, display as hex |
| 15 | STRING | Latin-1 string |
| 16 | WSTRING | UTF-16 string |
| 17 | TIME | Duration: a signed count of milliseconds |
| 18 | LTIME | Long duration: a signed count of nanoseconds ([ADR-0087](../adrs/0087-ltime-counts-nanoseconds-and-its-sign-is-a-behavior-policy.md)) |
| 19 | DATE | Calendar date |
| 20 | LDATE | Long calendar date |
| 21 | TIME_OF_DAY | Time of day |
| 22 | LTOD | Long time of day |
| 23 | DATE_AND_TIME | Date and time |
| 24 | LDT | Long date and time |
| 25 | STRUCT | Slot holds the data-region offset of the contents, not a value |
| 26 | ARRAY | As STRUCT; includes an array of structures |
| 27 | FB_INSTANCE | As STRUCT |
| 28 | BIT | As BOOL ([ADR-0072](../adrs/0072-bit-is-an-elementary-type-with-debug-tag-28.md)) |
| 29 | LTIME_UNSIGNED | Long duration: an unsigned count of nanoseconds (ADR-0087) |
| 30 | TIME_UNSIGNED | Duration: an unsigned count of milliseconds ([ADR-0088](../adrs/0088-time-sign-is-a-behavior-policy.md)) |
| 255 | OTHER | Fallback; use type_name for display |

Tags 25-27 mark a variable whose slot holds a data-region offset rather than
its value, so a reader knows not to display the slot. They are distinct from
`OTHER` because a variable tagged `OTHER` may hold its value in its slot. A
subrange variable is not tagged `OTHER`: it carries its base type's tag
(REQ-SR-023), so it renders at its base type's width and signedness. See [Variable Value Rendering](variable-value-rendering.md).
Format version 4 retires them: the type reference's `kind` says what the slot
holds, and the COMPOSITE_TYPE and ARRAY_TYPE tables say what is at the offset
([Variable Inspection Model](variable-inspection-model.md) §1.1).

New tag values are additive: a reader that does not recognise one falls back to
the same display it would have used for `OTHER`, so adding a tag does not
require a format version bump.

**Tag 3 — FUNC_NAME:**

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | count | u16 | Number of entries |
| 2 | entries | [FuncNameEntry; count] | Variable size each |

Each FuncNameEntry (variable size):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | function_id | u16 | Function ID from the code section |
| 2 | name_length | u8 | Length of function name in bytes |
| 3 | name | [u8; name_length] | UTF-8 POU name (e.g., "MAIN", "MotorControl") |

**Tag 4 — STRING_LAYOUT (retired in format version 4; a `VarNameEntry` of kind `STRING` carries the same offset and length):**

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | count | u16 | Number of entries |
| 2 | entries | [StringLayoutEntry; count] | 8 bytes each |

Each StringLayoutEntry (8 bytes):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | var_index | u16 | Variable-table index of the string variable |
| 2 | data_offset | u32 | Offset of the string's bytes within the data region |
| 6 | max_length | u16 | Declared maximum length of the string |

**Tag 5 — COMPOSITE_TYPE (in development):** defined in [Variable Inspection Model](variable-inspection-model.md) §1.3. The earlier FB_FIELD_NAME plan for this tag, kept below for the record, is subsumed by it and will not be implemented.

**Tag 5 — FB_FIELD_NAME (superseded):**

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | count | u16 | Number of entries |
| 2 | entries | [FieldNameEntry; count] | Variable size each |

Each FieldNameEntry (variable size):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | type_id | u16 | FB type ID |
| 2 | field_index | u8 | Field index within the FB type descriptor |
| 3 | name_length | u8 | Length of field name in bytes |
| 4 | name | [u8; name_length] | UTF-8 field name (e.g., "IN", "PT", "Q", "ET") |

**Tag 10 — ARRAY_TYPE (in development):** defined in [Variable Inspection Model](variable-inspection-model.md) §1.4.

**Tag 11 — READ_ONLY_VAR:** defined in [Value-Level Variable Access](vm-variable-access.md) §3.1.

**Tag 6 — SOURCE_FILE:**

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | count | u16 | Number of entries |
| 2 | entries | [SourceFileEntry; count] | Variable size each |

Each SourceFileEntry (variable size):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | path_length | u16 | Length of path in bytes (u16, not u8 — absolute paths can exceed 255 bytes) |
| 2 | path | [u8; path_length] | UTF-8 path identifying the source file (typically absolute or workspace-relative; format is whatever the compiler driver records) |
| 2+N | content_hash | [u8; 32] | BLAKE3-256 of the file's source bytes as the parser saw them (no normalization). All-zero means "no hash available" — debuggers should treat this as drift-check disabled, not drift detected. |

Position in the table is the entry's `file_id`: the first entry is `file_id = 0`, the second is `file_id = 1`, etc. `LineMapEntry.file_id` is an index into this table.

**Tag 9 — ENUM_DEF:**

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | count | u16 | Number of entries |
| 2 | entries | [EnumDefEntry; count] | Variable size each |

Each EnumDefEntry (variable size):

| Offset | Field | Type | Description |
|--------|-------|------|-------------|
| 0 | type_name_length | u8 | Length of the enum type name in bytes |
| 1 | type_name | [u8; type_name_length] | UTF-8 enum type name (e.g., "Color") |
| 1+N | value_count | u16 | Number of value names |
| 3+N | values | [EnumValueName; value_count] | Member names in declaration order. A member holds its position unless Tag 12 records another value for it |

Each EnumValueName (variable size): `name_length: u8` followed by `name: [u8; name_length]` (e.g., "RED", "GREEN", "BLUE").

**Tag 12 — ENUM_VALUE:** defined in [Enumeration Code Generation](enumeration-codegen.md) §7.

**Tag 13 — TASK_NAME:**

A task-table entry has no name field ([Task Table Format](61131-task-support.md#task-table-format)), so a host that reads only a container (`ironplcvm`, the debugger, MCP) cannot otherwise name a task. Names are for display, so they live with the other names, in the debug section. A reader that does not know Tag 13 skips it, so adding it changes neither the format version nor `content_hash`; stripping the debug section removes the names.

**REQ-CF-container-040** The TASK_NAME payload is a `count: u16` followed by `count` TaskNameEntry items.

**REQ-CF-container-041** Each TaskNameEntry is `task_index: u16`, the task's position in the task table counting from 0, followed by `name_length: u8` and `name: [u8; name_length]`, the UTF-8 name.

**REQ-CF-container-042** A debug section that records no task names has no Tag 13 sub-table, and reading a debug section without one yields no task names.

**REQ-CF-codegen-043** The compiler writes one TaskNameEntry for each task in the task table that the source names, with the task's task-table index and its name as written in the `TASK` declaration.

**REQ-CF-codegen-044** The implicit task of a program declared without a `CONFIGURATION` has no name, so the compiler writes no TaskNameEntry for it.

### Malformed Debug Section Handling

If the directory is malformed (e.g., a sub-table's size extends past the section boundary, or a duplicate tag appears), the entire debug section is silently discarded (non-fatal). A reader that does not find a particular tag treats that sub-table as empty (count = 0). This provides forward compatibility: older containers (with fewer tags) work with newer debuggers, and newer containers (with extra tags) work with older debuggers.

See [Debugger Support](debugger-support.md) for the full debugger architecture including the VM debug engine, DAP server, and VS Code integration.

## Loading Sequence

> **Status.** Of the sequence below, steps 1–3 are implemented by the container reader, steps 7–9 and 13b–13d by `Container::read_from` (steps 8–9 also by `ContainerRef::from_slice`), and step 12 by `VmBuffers::from_container`; the VM additionally rejects a zero `max_call_depth` with trap `V9017` at start. Steps 4–6, 10–11 and 13a are planned: there is no signature to verify, so an all-zero `content_hash` is accepted unchecked and the VM loads any container whose hash, if present, matches. See the Implementation Status in [ADR-0006](../adrs/0006-bytecode-verification-requirement.md) and [ADR-0007](../adrs/0007-dual-signature-integrity-model.md), tracked by [issue #1582](https://github.com/ironplc/ironplc/issues/1582) and [issue #1583](https://github.com/ironplc/ironplc/issues/1583).

**REQ-CF-container-026** A header whose magic is not `0x49504C43` is rejected with `ContainerError::InvalidMagic`.

**REQ-CF-container-027** A header whose `format_version` is not the reader's `FORMAT_VERSION` is rejected with `ContainerError::UnsupportedVersion`.

The VM loads a bytecode container in this order:

```
1. Read file header (256 bytes)
2. Validate magic number ("IPLC")
3. Check format_version is supported
4. Compute RAM requirement from resource summary
5. If RAM insufficient → reject with "insufficient resources" error
6. Verify content signature:
   a. Read content signature section
   b. Look up public key by key_id
   c. Verify signature over content_hash
   d. If invalid → reject with "signature verification failed" error
7. Read type + constant + code sections
8. Compute BLAKE3 over masked header + task table + type + constant + code sections
9. Compare computed hash to content_hash in header
    If mismatch → reject with "content hash mismatch" error
10. If on-device verification is enabled:
    a. Run bytecode verifier using type section metadata
    b. If verification fails → reject with specific verifier error
11. Mark bytecode memory as read-only (if platform supports it)
12. Allocate runtime resources (stack, variable table, buffers)
13. If debug section present and debug signature present:
    a. Verify debug signature over debug_hash
    b. Compute BLAKE3 over debug section
    c. Compare to debug_hash in header
    d. If valid → load debug info; if invalid → discard debug info (non-fatal)
14. Begin execution
```

Steps 6–9 are the minimum for constrained targets (signature fallback). Step 10 adds on-device verification for capable targets. The [object table](#checking-the-table) is checked on every target, before any code runs, whether or not step 10 is taken. Step 13 is optional — invalid debug info is discarded, not fatal.

## Content Hash Scope

The content hash covers everything that determines how the program executes, in file order: the file header (masked as described below), the task table, the type section, the constant pool and the code section. It does **not** cover:

- The hash fields and section directory within the header (the header contains the hash, so hashing it verbatim would be circular; the directory only locates bytes that are hashed directly)
- The signature sections (signatures are over the hash, not the other way around)
- The debug section (independently hashed and signed)

The header is covered so that a changed `format_version`, `profile`, flag or runtime parameter — any of which changes how the same code section is interpreted — is caught, and the task table so that a changed schedule is. The header image that is hashed is the 256 header bytes with `content_hash` (bytes 8–39), `debug_hash` (bytes 72–103) and the section directory (bytes 136–191) zeroed and `FLAG_HAS_DEBUG_SECTION` cleared. Zeroing the directory rather than only the debug entry means a signature section can be inserted before the task table — shifting every later offset — without invalidating the hash it signs, and a debug strip changes only masked bytes.

Per-file source integrity lives in the debug section's `SOURCE_FILE_TABLE` (tag 6): each entry carries a BLAKE3 hash over the exact source bytes the parser saw, so a debugger can detect drift between an `.iplc` and the user's working copy on a per-file basis. The header has no top-level `source_hash` field — the debug section's `debug_hash` (BLAKE3 over the whole debug section) transitively protects every per-file hash.

Note: The content signature signs the content_hash value, and the VM verifies that the content_hash in the header matches the actual hash of the content (step 9 in the loading sequence). To make the binding explicit: `content_hash = BLAKE3(masked_header || task_table_bytes || type_section_bytes || const_section_bytes || code_section_bytes)`.

**REQ-CF-container-028** `content_hash` is the BLAKE3 digest of the masked header image followed by the task table, type section, constant pool and code section bytes in file order, each section located by its directory entry; an absent type section contributes no bytes.

**REQ-CF-container-034** The masked header image is the 256 header bytes with `content_hash`, `debug_hash` and the section directory (bytes 136–191) zeroed and `FLAG_HAS_DEBUG_SECTION` cleared; every other header byte is covered as written.

**REQ-CF-container-029** `debug_hash` is the BLAKE3 digest of the debug section bytes, and all zeros when the container has no debug section.

**REQ-CF-container-030** A reader recomputes the content hash over the header and the sections it located and rejects a container whose nonzero `content_hash` differs with `ContainerError::ContentHashMismatch`, before parsing any section.

**REQ-CF-container-031** An all-zero `content_hash` means no hash was computed; a reader accepts such a container without a content hash check.

**REQ-CF-container-032** A reader discards a debug section whose bytes do not reproduce a nonzero `debug_hash`; the container otherwise loads, so a modified debug section cannot stop execution.

**REQ-CF-container-033** Removing the debug section (truncating the file at its offset and zeroing its directory entry, `debug_hash` and flag bit) leaves `content_hash` valid.

The all-zero form exists for containers assembled without a writer that hashes — hand-built test fixtures and files that predate hashing. The compiler never writes it (REQ-CF-codegen-026). Until the content signature exists, an unhashed container is indistinguishable from an unsigned one and is accepted for the same reason: there is no trust anchor to reject it against. Once signatures land, the all-zero form will fail signature verification like any other unsigned container.

## Deterministic Ordering

The compiler must assign all numeric indices (variable indices, FB type IDs, field indices, function IDs) in a deterministic order derived from the source program's declarations. This ensures that two compilations of the same program — differing only in logic — produce identical type sections and variable tables, which in turn produce identical `layout_hash` values.

### Ordering rules

| Item | Sort key | Tie-breaking |
|------|----------|-------------|
| Global variables | Qualified name (lexicographic, UTF-8 byte order) | N/A (names must be unique) |
| Program-local variables | Program name, then variable name | N/A |
| FB type descriptors | Qualified type name (lexicographic) | N/A (type names must be unique) |
| Fields within an FB type | Declaration order in source | N/A (declaration order is deterministic) |
| Function signatures | Qualified function name (lexicographic) | N/A |
| Array descriptors | Order of first referencing variable | N/A |
| Constant pool entries | Order of first reference in bytecode | N/A |

The compiler assigns indices 0, 1, 2, ... in the sorted order. Because the sort key is derived entirely from the source declarations (names and types), adding or removing a variable, FB type, or field changes the indices of subsequent items. This is intentional — any structural change invalidates the `layout_hash`, forcing a full restart rather than silently reinterpreting memory.

### What counts as a "logic-only" change

A change is logic-only (and produces a matching `layout_hash`) if and only if:
- No variables are added, removed, renamed, or retyped
- No FB types are added, removed, or have their fields changed
- No array bounds are changed
- Function bodies, constant values, and control flow may change freely

## Layout Hash and Online Change

The `layout_hash` in the file header enables safe online change (hot reloading) of bytecode without restarting the VM or losing variable state.

### Hash computation

The layout hash is computed as:

```
layout_hash = BLAKE3(
    num_variables (u16, LE) ||
    for each variable in index order:
        var_type (u8) || flags (u8) || extra (u16, LE) ||
    num_fb_types (u16, LE) ||
    for each FB type in type_id order:
        num_fields (u8) ||
        for each field in field index order:
            field_type (u8) || field_extra (u16, LE) ||
    num_arrays (u16, LE) ||
    for each array descriptor in index order:
        element_type (u8) || total_elements (u32, LE) ||
        element_extra (u16, LE) || element_stride (u32, LE)
)
```

The hash covers all information that determines memory layout. It excludes code, constants, and debug info — those can change freely without affecting variable memory.

### Online change protocol

When the VM receives new bytecode while running:

```
1. Read new file header
2. Compare new layout_hash to current layout_hash
3. If hashes match:
   a. Verify new bytecode (signature + optional verifier)
   b. At the end of the current scan cycle (after OUTPUT_FLUSH):
      - Swap code section to new bytecode
      - Keep all variable, FB instance, and process image memory intact
      - Resume execution with new code on next scan cycle
4. If hashes differ:
   a. Reject the online change with "layout incompatible" error
   b. The operator must perform a full stop-load-start sequence
```

The swap occurs at a safe point (between scan cycles) to ensure the program never executes a mix of old and new code within a single scan.

### Why compiler-determined ordering is sufficient

This design relies on the compiler producing deterministic output rather than embedding names in the container for runtime matching. This is the right trade-off because:

- **Logic-only changes are the common case** — most PLC online changes modify function bodies while keeping the same variables and FB types
- **All-or-nothing is simple and safe** — if any declaration changes, the hash changes, and the VM requires a full restart; there is no partial migration that could silently corrupt data
- **Smaller container format** — no variable names, type names, or field names in the type section; names belong in the debug section
- **Simpler runtime** — one 32-byte hash comparison replaces O(n) name matching and per-item layout checking

Per-variable migration (adding a variable while preserving others) is an advanced feature that can be added later if needed by extending the type section with optional name metadata.

## Versioning

The `format_version` field allows future changes to the container format. The VM must reject versions it does not support. The current version is 8 (`FORMAT_VERSION`; see the header table for the history), and the reader rejects any other value.

Rules for version increments:
- Adding new optional sections → minor version (backward compatible)
- Changing header layout or section semantics → major version (not backward compatible)

Version history:

| Version | Change |
|---------|--------|
| 1 | This spec as first written |
| 2 | Opcode encoding by class and type ([ADR-0033](../adrs/0033-opcode-encoding-by-class-and-type.md)) |
| 3 | WSTRING string header and constant-pool encoding tags ([ADR-0035](../adrs/0035-length-and-encoding-prefixed-string-layout.md)) |
| 4 (in development) | Debug section: `VarNameEntry` carries a type reference and static `data_offset`; STRING_LAYOUT retired; COMPOSITE_TYPE and ARRAY_TYPE added ([Variable Inspection Model](variable-inspection-model.md)) |
