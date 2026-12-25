# CODESYS V3 `.library` File Format

A `.library` file is a source library saved by CODESYS V3 or TwinCAT 3. It holds
the full Structured Text of every POU, data type, global variable list and
interface in the library. This document describes how to read that source.

It describes a file format that IronPLC does not define, as observed in files,
so it carries no requirement markers.

## Provenance

The format has no public specification that we found. This description comes
only from examining openly published library files, and comparing them with the
published source of the same libraries. No vendor software was disassembled or
decompiled, and no vendor library was used.

| File | Entries read | Compared with |
|---|---|---|
| OSCAT Basic 3.31 ([sagatowski/alltwincat.com-oscat-basic][oscat331]) | 1198 | — |
| `TC_lib_v0-0-0-1.library` ([RWTH-EBC/AixOCAT][aixocat]) | 90 | — |
| Five builds of OSCAT Basic 1.0.0 (AixOCAT) | 6002 | — |
| `oscat.library` 1.0.1, 1.0.2 (AixOCAT) | 2652 | AixOCAT `.TcPOU`, `.TcDUT`, `.TcGVL` files |
| `TcUnit.library` 1.2.0.0, 1.3.0.0, 1.3.1 ([tcunit/TcUnit][tcunit] releases) | 1328 | TcUnit's source at each release's tag |

Every one of the 11,270 entries decodes with no byte left over. The declaration
and body text is identical to the published source for all 634 TcUnit objects,
and for 619 of the 621 objects in `oscat.library` 1.0.2. The two that differ,
`CTRL_PID` and `FB_PID`, have extra parameters and logic in the published source.
The comparison treats a declaration or body that holds only blank lines as empty.

[oscat331]: https://github.com/sagatowski/alltwincat.com-oscat-basic
[aixocat]: https://github.com/RWTH-EBC/AixOCAT
[tcunit]: https://github.com/tcunit/TcUnit

## Container

The file is an ordinary ZIP archive. Nothing in it is encrypted. All entries are
at the top level:

| Entry | Content |
|---|---|
| `__shared_data_storage_string_table__.auxiliary` | Every string the objects use |
| `__shared_data_storage_schema_table__.auxiliary` | The field layout of every object |
| `<guid>.meta` | An object's name, kind and parent |
| `<guid>.object` | The same object's content |
| Other `*.auxiliary` | Compiler caches and IDE state; not needed to read source |

Each object has one `.meta` and one `.object` entry with the same GUID.

## Primitives

- **varint**: unsigned LEB128. Seven bits per byte, least significant group
  first; a set high bit means another byte follows.
- **string reference**: a varint index into the string table.
- Fixed-width integers are little-endian.

## String Table

```text
varint count
count × { varint index, varint byte_length, UTF-8 bytes }
```

Indices run from 0 without gaps. Each line of source is one string, without its
line ending, so a line that occurs many times is stored once.

## Schema Table

```text
varint count
count × {
    varint schema_id
    string reference          type GUID
    varint field_count
    field_count × { string reference name, type }
}
```

Schema ids run from 1 without gaps. Several schemas can share a type GUID: a
field's type records what the value was when it was saved, so an object whose
field is null has a different schema from one whose field is set. The set of
fields also varies between product versions. A reader must look fields up by name
and must not assume an order or a fixed set.

### Types

A **type** is one byte. When its high bit is set, a string reference follows it
that names the .NET type or interface GUID.

| Code | Type | Value encoding |
|---|---|---|
| `0x00` | null | One byte, `0x00` |
| `0x01` | bool | One byte, 0 or 1 |
| `0x02` | byte | One byte |
| `0x08` | 32-bit integer | Four bytes |
| `0x0A` | 64-bit integer | Eight bytes, signed |
| `0x0E` | string | String reference |
| `0x0F` | object | Object (below) |
| `0x80` | GUID or enumeration | String reference to its text form |
| `0x81` | array | varint count, element type, then the values |
| `0x83` | list | varint count, element type, then the values |
| `0x84` | list of mixed types | varint count, then a type and a value for each element |
| `0x85` | map | varint count, key type, value type, then key and value pairs |
| `0x86` | map with mixed values | varint count, key type, then a key, a value type and a value for each entry |

An empty array, list or map still has its element, key and value types, which are
`0x00`.

An **object** is a varint schema id followed by the value of each field, in the
schema's order, with no separators.

The codes seen follow the order of C#'s built-in types: `bool`, `byte`, `sbyte`,
`char`, `decimal`, `double`, `float`, `int`, `uint`, `long`, `ulong`, `short`,
`ushort`, `string`, `object`. That suggests what the missing codes `0x03` to
`0x0D` mean, but no file examined uses them.

## Entries

`.meta` and `.object` entries share one layout:

| Offset | Size | Content |
|---|---|---|
| 0 | 16 | `02 20 09 28` then twelve zero bytes (GUID `28092002-0000-0000-0000-000000000000`) |
| 16 | 4 | Length of the rest of the entry, unsigned 32-bit |
| 20 | 1 | `0x0F`, the type of the root value |
| 21 | — | The root object |

For example, this `.meta` entry from `TC_lib_v0-0-0-1.library`:

```text
02 20 09 28 00 00 00 00 00 00 00 00 00 00 00 00   format GUID
12 00 00 00                                       18 bytes follow
0f 01                                             object, schema 1
00                                                Guid = string 0
01                                                ParentGuid = string 1 (all zeros: none)
02                                                Name = string 2, "Project Information"
00 00 00                                          Properties = empty map
03                                                TypeGuid = string 3
00                                                EmbeddedTypeGuids = null
ea cb b2 ec 23 30 d5 08                           Timestamp
```

`Timestamp` counts 100 ns units from 0001-01-01.

## Objects

A `.meta` entry's `TypeGuid` gives the kind of object:

| `TypeGuid` | Kind | Source fields in the `.object` entry |
|---|---|---|
| `6f9dac99-8de1-4efc-8465-68ac443b7d08` | Program, function or function block | `Interface`, `Implementation` |
| `2db5746d-d284-4425-9f7f-2663a34b0ebc` | Data type | `Interface` |
| `ffbfa93a-b94d-45fc-a329-229860183b1d` | Global variable list | `Interface` |
| `6654496c-404d-479a-aad2-8551054e5f1e` | Interface | `Interface` |
| `f8a58466-d7f6-439f-bbb8-d4600e41d099` | Method of a function block | `Interface`, `Implementation` |
| `f89f7675-27f1-46b3-8abb-b7da8e774ffd` | Method of an interface | `Interface` |
| `5a3b8626-d3e9-4f37-98b5-66420063d91e` | Property | `Interface` |
| `792f2eb6-721e-4e64-ba20-bc98351056db` | Property accessor; `IsGet` tells get from set | `Interface`, `Implementation` |
| `738bea1e-99bb-4f04-90bb-a7a567e74e3a` | Folder | — |
| `085afe48-c5d8-4ea5-ab0d-b35701fa6009` | Project information | `Properties`: `Title`, `Version`, `Company`, … |
| `adb5cb65-8e1d-4a00-b70a-375ea27582f3` | Library manager | `Items`: the libraries this one references |
| `8753fe6f-4a22-4320-8103-e553c4fc8e04` | Project settings | `OptionData`: a UTF-16 XML document, as bytes |

### Source Text

`Interface` holds the declaration and `Implementation` the body, split as
TwinCAT splits `<Declaration>` and `<Implementation>` in a `.TcPOU` file. The
declaration has no `END_FUNCTION_BLOCK` or similar closing keyword.

Both fields reach their text the same way: `TextDocument`, then `TextLines`, an
array of lines, each with a `Text` string. Joining the lines with a line feed
gives the source. A line's `Id` is the number TwinCAT writes in a `.TcPOU` file's
`<LineIds>`.

An implementation in Structured Text has the type GUID
`3b83b776-fb25-43b8-99f2-3c507c9143fc`. A reader must check this GUID, because
the body of another language would have another type.

### Hierarchy

- A method, property or accessor names its owner in the `.meta` entry's
  `ParentGuid`. Every other object has the all-zero GUID there.
- An object in a folder has a `Properties` entry with the key
  `829a18f2-c514-4f6e-9634-1df173429203`. Its `ParentObjects` map holds the
  folder's GUID as the value. Folders nest the same way.

### Library References

Each item in the library manager is one of two types:

| Type GUID | Kind | Fields |
|---|---|---|
| `4723ebe7-5bfc-43c6-be6b-5097002ef6b4` | Placeholder | `PlaceholderName`, `DefaultResolution`, `Namespace` |
| `51a11660-6c0d-4598-8c08-419c5845ea1f` | Fixed reference | `Name`, `Namespace` |

`DefaultResolution` and `Name` have the form
`Tc2_Standard, * (Beckhoff Automation GmbH)`: title, version and company.

## Not Established

No file examined contains any of the following, so this document says nothing
about how they are stored:

- bodies in Ladder Diagram, Function Block Diagram, Sequential Function Chart or
  Continuous Function Chart;
- actions and transitions;
- values of the types `0x03` to `0x07`, `0x09` and `0x0B` to `0x0D`, or a
  `0x08` value other than zero, which would show whether it is signed.

`.compiled-library` files were not examined.
