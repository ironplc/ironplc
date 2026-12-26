# CODESYS V3 `.library` File Format

A `.library` file is a source library saved by CODESYS V3 or TwinCAT 3. It holds
the full Structured Text of every POU, data type, global variable list and
interface in the library. This document describes how to read that source.

It describes a file format that IronPLC does not define, as observed in files,
so it carries no requirement markers.

## Provenance

This description was derived by examining example files, because no public
specification of the format was found. It does not come from vendor
documentation. No vendor software was disassembled or decompiled, no vendor
library was opened, and no other decoder for the format was consulted.

### Files Examined

Twelve files, from three public repositories. *Core* is the version of the
CODESYS core that `profile.auxiliary` in the file names. Which product, CODESYS
V3 or TwinCAT 3, saved a given file is not established.

| | File | Core | SHA-256 |
|---|---|---|---|
| A | OSCAT Basic 3.31 | 3.5.12.0 | `3f8578c11f9511c031c6da77c552a7949760f7ed65fe3111053ef2cc476f903a` |
| B | `TC_lib_v0-0-0-1.library` | 3.5.8.3 | `76d8c4c0751101b62c153fbb50f84bf17880c9043a05161e2b5bbeb23dc5399d` |
| C1 | OSCAT Basic 1.0.0, `oscat basic/1.0.0/oscat_basic.library` | 3.5.10.6 | `cc9aad01203733dc4536f478b2f860c4643e18a077b35dae57a3531f28d37594` |
| C2 | OSCAT Basic 1.0.0, `oscatbasic/1.0.0/oscat basic.library` | 3.5.10.6 | `19fdb7df05c058ebda15fad516fd13865fcec4f7047e74c7830dea724c9a79c8` |
| C3 | OSCAT Basic 1.0.0, `oscatbasic/1.0.0/oscat_basic.library` | 3.5.10.6 | `159fc38f8b197de3d2ad472b1f5d253704a14e0d068ba3a426574c5892bd6ca0` |
| C4 | OSCAT Basic 1.0.0, `oscatbasic/1.0.0/oscat_basic_333.library` | 3.5.10.8 | `63c25b3babe21497911f4dbe231e6a8ac4370e4b1c5053a4651757516ba5a49c` |
| C5 | OSCAT Basic 1.0.0, `oscatbasic/1.0.0/oscatbasic.library` | 3.5.10.8 | `3444d9800e5593a4a4e9d45dc49cc221596e66799cbbec13da29ec99fb5648f7` |
| D1 | `oscat.library` 1.0.1 | 3.5.13.1 | `7c8c56cce708baaad553e785dbbcba6a6abbe06623562c2bc56fc562ce9c8624` |
| D2 | `oscat.library` 1.0.2 | 3.5.13.1 | `60488a674064e8798c5f826f8c73188049b08c74a0d8a163aac0cc2e48843a7d` |
| E1 | `TcUnit.library` 1.2.0.0 | 3.5.13.2 | `ed37b45e906c58b23384829959585378c1aa0cc0bbd2c79a6f835ab9716f5cb6` |
| E2 | `TcUnit.library` 1.3.0.0 | 3.5.13.3 | `a467549a5a44c352b3e4344328b1ad6f8f245e3af841664149dc2e095afb6dd4` |
| E3 | `TcUnit.library` 1.3.1 | 3.5.13.3 | `cc6bc05699ba4ebfadee2a3fdc37da565435bb27f75c446c37bc259cf2ef8868` |

- A is `oscat_basic_331_codesys3.library` in
  [sagatowski/alltwincat.com-oscat-basic][oscat331] at commit `4175d245f96c`. Its
  README says it was modified so that TwinCAT finds the libraries it references.
- B is under `AixOCAT/WiloPumpFunctions/` in [RWTH-EBC/AixOCAT][aixocat] at
  commit `580100c2eb28`.
- C1 to C5, D1 and D2 are in the same commit, under
  `Examples/HeatSupplyCircle/HeatingSupplySystem/ProgrammHalle/_Libraries/`, in
  the folders of the two institutes that publish them.
- E1 to E3 are assets of the [tcunit/TcUnit][tcunit] releases, whose tags are the
  commits `df90eadd6444`, `1577b790bb40` and `fac42a5ee404`.

[tcunit]: https://github.com/tcunit/TcUnit
[oscat331]: https://github.com/sagatowski/alltwincat.com-oscat-basic
[aixocat]: https://github.com/RWTH-EBC/AixOCAT

### Results

Every `.meta` and `.object` entry, and both shared tables, of all twelve files
decode with no byte left over.

| File | Objects | Entries | Objects with source | Compared with | Identical |
|---|---|---|---|---|---|
| A | 599 | 1198 | 563 | AixOCAT's `OSCAT/` sources, another version | 513 |
| B | 45 | 90 | 29 | No published source | — |
| C1 to C5, each | 600 (C5: 601) | 1200 (C5: 1202) | 565 | AixOCAT's `OSCAT/` sources, another version | 553 |
| D1 | 663 | 1326 | 621 | AixOCAT's `OSCAT/` sources, another version | 618 |
| D2 | 663 | 1326 | 621 | AixOCAT's `OSCAT/` sources | 619 |
| E1 | 216 | 432 | 206 | TcUnit's source at the release's tag | 206 |
| E2 | 224 | 448 | 214 | TcUnit's source at the release's tag | 214 |
| E3 | 224 | 448 | 214 | TcUnit's source at the release's tag | 214 |
| Total | 5635 | 11,270 | 5293 | | |

*Objects with source* are the POUs, methods, properties, accessors, data types,
global variable lists and interfaces. *Identical* means that the declaration and
the body equal the published text character for character, including trailing
blanks and blank lines, with line endings read as line feeds.

- **E1 to E3** match completely: 634 of 634. No object is present on only one
  side, and every object's folder is the directory of its published file.
- **D2** differs in `CTRL_PID` and `FB_PID`, where the published source has more
  parameters and logic. One of its folders also has another name.
- **D1** differs in the same two and in one line of `FT_PID`.
- **A and C1 to C5** are other versions of the library than the sources, so
  differences are expected. In each of C1 to C5, 9 objects differ and 3 have no
  published counterpart; in A, 45 and 5. The differences examined are edits to
  the code, not errors in decoding.

### How Far to Trust Each Rule

| Grade | Meaning |
|---|---|
| *observed* | Seen in every examined file that has the thing described, with no exception. A statement with no grade is observed. |
| *seen in some* | Seen in at least one examined file, while others that could show it do not, or differ. |
| *inferred* | Not shown by an examined file. A conclusion drawn from what is. |

Methods, properties, accessors and interfaces occur only in E1 to E3, which are
three releases of one library, so the rules about them rest on narrower evidence
than the rest.

## Container

The file is an ordinary ZIP archive that starts with `50 4b 03 04`.

- Every entry uses compression method 8 (Deflate). No entry is encrypted, uses
  a data descriptor or has an extra field; all general-purpose flags are zero.
- The archive comment is `Automatically generated by CoDeSys.`
- All entries are at the top level. There are no directories and no path
  separators in names.
- Entry names are ASCII and lower case. No name occurs twice, even when case is
  ignored.
- Each object's `.meta` entry comes directly before its `.object` entry. The
  shared tables come after all of the objects that need them, so a reader must
  locate entries by name through the central directory.

| Entry | Content |
|---|---|
| `__shared_data_storage_string_table__.auxiliary` | Every string the objects use |
| `__shared_data_storage_schema_table__.auxiliary` | The field layout of every object |
| `<guid>.meta` | An object's name, kind and owner |
| `<guid>.object` | The same object's content |
| Other `*.auxiliary` | Not needed to read source; the set varies between files |

`<guid>` is 32 lower-case hexadecimal digits in groups of 8, 4, 4, 4 and 12,
separated by hyphens, with no braces. The set of GUIDs with a `.meta` entry
equals the set with an `.object` entry.

## Primitives

- **varint**: unsigned LEB128. Seven bits per byte, least significant group
  first; a set high bit means another byte follows. The longest seen is three
  bytes, and none uses more bytes than it needs. All counts, indices and
  schema ids are varints. That a value fits in 32 bits is *inferred*.
- **string reference**: a varint index into the string table, counted from 0.
- Fixed-width integers are little-endian.

| Value | varint |
|---|---|
| 0 | `00` |
| 127 | `7f` |
| 128 | `80 01` |
| 3372 | `ac 1a` |

## String Table

```text
varint count
count × { varint index, varint byte_length, bytes }
```

Each index from 0 to `count` - 1 occurs once, but **not always in ascending
order**: file A starts at 1 and has 0 later. A reader must store each string at
the index written beside it, not at its position in the table. No string occurs
twice. There is no terminator, and the entry has no header and nothing after the
last string.

The text encoding is UTF-8, and `byte_length` counts bytes, not characters. Files
A to D2 have strings outside ASCII, all of them valid UTF-8. No string starts
with a byte order mark.

Each line of source is one string without its line ending, so a line that occurs
many times is stored once. Tabs and trailing blanks are kept. Strings that are
not source lines can contain line endings (*seen in some*: the library's
description contains CR LF in E1 to E3).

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

Schema ids run from 1 without gaps, in ascending order. Because string indices do
not, a reader should store schemas by their id too. The entry has no header and
nothing after the last schema. A schema can be listed that no object uses (*seen
in some*).

The type GUID identifies what the object is; the schema id is only a number
within this file. Several schemas can share a type GUID: a field's type records
what the value was when it was saved, so an object whose field is null has a
different schema from one whose field is set. The set of fields also varies
between files (*seen in some*: E2 and E3 have fields that E1 lacks), and a field
can have another type (the library manager's `Items` is `0x83` in A to D2 and
`0x84` in E1 to E3). A reader must identify an object by its type GUID,
look fields up by name, assume neither an order nor a fixed set, and accept any
list type where it expects a list.

### Types

A **type** is one byte. When its high bit is set, a string reference follows it.
The string names a .NET type (`System.Guid`) or is a GUID in braces that
identifies a vendor type. A reader does not need the name to decode the value,
but must consume the reference.

| Code | Type | Value encoding | Evidence |
|---|---|---|---|
| `0x00` | null | One byte, `0x00` | observed |
| `0x01` | bool | One byte, 0 or 1 | observed |
| `0x02` | byte | One byte | observed |
| `0x08` | 32-bit integer | Four bytes | *seen in some* (E2, E3), and only the value 0 |
| `0x0A` | 64-bit integer | Eight bytes | observed |
| `0x0E` | string | String reference | observed |
| `0x0F` | object | Object (below) | observed |
| `0x80` | GUID or enumeration | String reference to its text form | observed |
| `0x81` | array | varint count, element type, then the values | observed |
| `0x83` | list | varint count, element type, then the values | observed; its elements are always `0x0F` or there are none |
| `0x84` | list of mixed types | varint count, then a type and a value for each element | *seen in some* (E1 to E3), never empty |
| `0x85` | map | varint count, key type, value type, then key and value pairs | observed |
| `0x86` | map with mixed values | varint count, key type, then a key, a value type and a value for each entry | observed, never empty |

- An element, key or value type is a full type: when its high bit is set, a
  string reference follows it here too.
- A null field still occupies its one byte.
- An empty `0x81`, `0x83` or `0x85` value still has its element, or key and
  value, types. They are `0x00`.
- That `0x08` and `0x0A` are signed is *inferred* from the numbering below. No
  negative value was seen, and no source text depends on it. Values of `0x0A`
  above 2^32 were seen.
- A GUID value has the same form as in entry names. An enumeration value is the
  member's name, such as `Standard`.

An **object** is a varint schema id followed by the value of each field, in the
schema's order, with no separators. An object inside a value names its own
schema, so the elements of one array can have different schemas.

The codes below `0x80` match a numbering of C#'s built-in types in the order
`bool`, `byte`, `sbyte`, `char`, `decimal`, `double`, `float`, `int`, `uint`,
`long`, `ulong`, `short`, `ushort`, `string`, `object`. From that order it is
*inferred* what `0x03` to `0x07`, `0x09` and `0x0B` to `0x0D` would mean, but no
examined file uses them and their encodings are not established.

These values show the encodings. Each assumes that string 10 is `System.Guid`:

| Bytes | Type in the schema | Value |
|---|---|---|
| `00` | `00` | null |
| `ac 1a` | `0e` | string 3372 |
| `02 00 00 00 00 00 00 00` | `0a` | 2 |
| `02 80 0a 05 06` | `81 0a` | array of 2 GUIDs: strings 5 and 6 |
| `03 02 ff fe 3c` | `81 07` | array of 3 bytes: `ff fe 3c` |
| `00 00` | `81 0a` | empty array |
| `00 00 00` | `85 07` | empty map |
| `01 80 0a 80 0a 05 06` | `85 07` | map with 1 entry: GUID string 5 to GUID string 6 |
| `02 0e 04 01 01 05 0e 06` | `86 07` | map with 2 entries: string 4 to true, string 5 to string 6 |

## Entries

`.meta` and `.object` entries share one layout:

| Offset | Size | Content |
|---|---|---|
| 0 | 16 | `02 20 09 28` then twelve zero bytes |
| 16 | 4 | Number of bytes after this field, unsigned 32-bit |
| 20 | 1 | `0x0F`, the type of the root value |
| 21 | — | The root object |

The entry ends exactly where the root object does. That the length is unsigned
is *inferred*.

## Objects

### The `.meta` Entry

The root object has the type GUID `81297157-7ec9-45ce-845e-84cab2b88ade`:

| Field | Type | Content |
|---|---|---|
| `Guid` | `0x80` | The object's GUID; equals the GUID in the entry's name |
| `ParentGuid` | `0x80` | The owner's GUID, or all zeros for none |
| `Name` | `0x0E` | The object's name |
| `Properties` | `0x85` or `0x86` | Map from a GUID to an object. The key equals the value's type GUID |
| `TypeGuid` | `0x80` | The kind of object; equals the type GUID of the `.object` entry's root |
| `EmbeddedTypeGuids` | `0x00` or `0x81` | Type GUIDs of the text and implementation objects inside the `.object` entry |
| `Timestamp` | `0x0A` | A time, in 100 ns units from 0001-01-01. In eleven files it is within a minute of the ZIP entries' own time; in A it goes back to 2011. The time zone is not established |

All seven fields are present in every `.meta` entry.

An object's GUID does not identify it across releases. It equals the `Id` in the
published source for every matching object of D1, D2 and E1, and for none of E2
and E3.

`Name` is in the language of the tool for objects that the author did not name:
the library manager is `Library Manager` in eleven files and
`Bibliotheksverwalter` in A. Identify those objects by `TypeGuid`.

### Kinds

`TypeGuid` gives the kind of object:

| `TypeGuid` | Kind | Seen | Source fields in the `.object` entry |
|---|---|---|---|
| `6f9dac99-8de1-4efc-8465-68ac443b7d08` | Program, function or function block | 4651 | `Interface`, `Implementation` |
| `2db5746d-d284-4425-9f7f-2663a34b0ebc` | Data type | 156 | `Interface` |
| `ffbfa93a-b94d-45fc-a329-229860183b1d` | Global variable list | 43 | `Interface` |
| `6654496c-404d-479a-aad2-8551054e5f1e` | Interface | 9 | `Interface` |
| `f8a58466-d7f6-439f-bbb8-d4600e41d099` | Method of a function block | 395 | `Interface`, `Implementation` |
| `f89f7675-27f1-46b3-8abb-b7da8e774ffd` | Method of an interface | 12 | `Interface` |
| `5a3b8626-d3e9-4f37-98b5-66420063d91e` | Property of a function block | 12 | `Interface` |
| `792f2eb6-721e-4e64-ba20-bc98351056db` | Property accessor | 15 | `Interface`, `Implementation` |
| `738bea1e-99bb-4f04-90bb-a7a567e74e3a` | Folder | 305 | — |
| `085afe48-c5d8-4ea5-ab0d-b35701fa6009` | Project information | 12 | — |
| `adb5cb65-8e1d-4a00-b70a-375ea27582f3` | Library manager | 12 | — |
| `8753fe6f-4a22-4320-8103-e553c4fc8e04` | Project settings | 12 | — |
| `a56744ff-693f-4597-95f9-0e1c529fffc2` | Not established. One object in C5, named `oscat_basic_333.tmc`; its `FileId` holds a file path | 1 | — |

- Every source field listed is present and not null in every object of its kind.
- Functions (3126) and function blocks (1525) share a kind, and no field tells
  them apart. The first keyword of the declaration does, after any comments and
  pragmas. No examined file has a program; that it has the same kind is
  *inferred*.
- An accessor's `IsGet` is true for get and false for set. Its `Name` is `Get`
  or `Set` to match.
- Each file has exactly one project information, library manager and project
  settings object.
- A `ChildObjectGuids` field on a function or function block is an empty list
  even when the object has methods. Use `ParentGuid` instead.

### Source Text

`Interface` holds the declaration and `Implementation` the body, split as
TwinCAT splits `<Declaration>` and `<Implementation>` in a `.TcPOU` file. The
path to the text is the same for both:

| Object | Type GUID | Field | Content |
|---|---|---|---|
| `Interface` | `a9ed5b7e-75c5-4651-af16-d2c27e98cb94` | `TextDocument` | Text document |
| `Implementation`, in Structured Text | `3b83b776-fb25-43b8-99f2-3c507c9143fc` | `TextDocument` | Text document |
| Text document | `f3878285-8e4f-490b-bb1b-9acbb7eb04db` | `TextLines` | Array of lines, `0x81` of `0x0F` |
| Line | `a5de0b0b-1cb5-4913-ac21-9d70293ec00d` | `Text` | The line, `0x0E` |

**Joining the lines.** Take the lines in array order and put one line feed
between each two, with none after the last. This reproduces the published text
exactly. A text that ends with a line ending has an empty last line. No `Text`
contains a CR or LF.

**Empty text.** An empty declaration or body is one line whose `Text` is the
empty string (*seen in some*: E1 to E3). An array with no lines was not seen; reading it as empty text is
*inferred*.

**Line ids.** A line also has an `Id`, an integer of 0 or more that is unique
within its text document. Ids are not always in line order, so a reader must not
sort by them. They are the numbers in a `.TcPOU` file's `<LineIds>`: an element
there with `Id` *n* and `Count` *c* stands for the *c* + 1 consecutive ids from
*n*. The ids of the body's lines equal that list, in order, for all 600 bodies
of D2 that match their published source. The TcUnit sources have no `<LineIds>`.

**Implementation language.** A reader must check the type GUID of the
`Implementation` object. Every body seen is Structured Text. That a body in
another language has another type GUID is *inferred*.

**What a declaration contains.** The text is what the author typed, including
comments and pragmas before the first keyword:

| Kind | Declaration starts with | Closing keyword in the text |
|---|---|---|
| Function, function block | `FUNCTION`, `FUNCTION_BLOCK` | No `END_FUNCTION` or `END_FUNCTION_BLOCK` |
| Method of either kind | `METHOD` | No `END_METHOD` |
| Property | `PROPERTY` | No `END_PROPERTY` |
| Interface | `INTERFACE` | No `END_INTERFACE` |
| Accessor | `VAR`, or the text is empty | `END_VAR` for each block |
| Data type | `TYPE` | `END_TYPE` |
| Global variable list | `VAR_GLOBAL` | `END_VAR` for each block |

A global variable list's own name is not in its text. It is only in the `.meta`
entry's `Name`. The same is true of whether an accessor is get or set.

### Owners

`ParentGuid` names the owner. The owner is always in the same file:

| Kind | Owner |
|---|---|
| Method of a function block | Function block |
| Method of an interface | Interface |
| Property | Function block |
| Accessor | Property |
| Every other kind, folders included | None: all zeros |

A function block's members are therefore the objects whose `ParentGuid` is its
`Guid`, and a property's accessors are found the same way. A property has one or
two accessors: a get, a set or both. No two objects with the same owner have the
same name, ignoring case.

Nothing in an owner lists its members or gives their order. In all 36 function
blocks with two or more methods and properties, the order of the members'
entries in the ZIP central directory equals their order in the published
`.TcPOU` file. An owner's entries come before its members'.

### Folders

An object in a folder has an entry in its `Properties` whose key and type GUID
are `829a18f2-c514-4f6e-9634-1df173429203`. That object has one field,
`ParentObjects`, a map with one entry. Its value is the folder's GUID. Its key
is `21af5390-2942-461a-bf89-951aaf6999f1` everywhere, which is also the
`StructuredViewGuid` of every folder.

Folders nest the same way. A folder without this property is at the top level.
Every object with source and no owner has it; that one without it would be at the
top level is *inferred*. Two folders in different places can
have the same name.
A member has no folder of its own; it is wherever its owner is. A folder's name
is its `Name`. Folders do not affect the meaning of the source.

### Build Properties

A `Properties` entry can also have the key
`24568a24-c491-472c-a21f-ee5d33859fab`. Its object has the fields
`ExcludeFromBuild`, `External`, `EnableSystemCall`, `LinkAlways` (booleans) and
`CompilerDefines` (a string). `MemoryReserveForOnlineChange` and `Undefines` are
*seen in some*. This entry was seen only on two global variable lists in each of
E1 to E3. Every one seen has `ExcludeFromBuild` false, `CompilerDefines`
empty and `LinkAlways` true. That an object with `ExcludeFromBuild` true is left
out of the library is *inferred* from the name.

### Project Information

`Properties` in the `.object` entry is a map from a string to a value of any
type. The keys are in no fixed order:

| Key | Value | Present |
|---|---|---|
| `Title`, `Company` | string | In every file |
| `Version` | Object of type `78562ae7-5a2e-4542-9033-c5c093009235`, whose `Version` field is a string | In every file |
| `Released` | bool | In every file |
| `Description` | string or null | In every file |
| `Author`, `DefaultNamespace`, `Placeholder`, `Project` | string or null | *seen in some* |

A version string has two to four parts: `3.31`, `1.3.1`, `1.2.0.0`. Other keys
occur. A reader should not require any key, because they are what the author
filled in (*inferred*).

### Library References

`Items` in the library manager is a list of the libraries this one references. It
can be empty (C2 to C5). Each item is one of two types:

| Type GUID | Kind | Fields |
|---|---|---|
| `4723ebe7-5bfc-43c6-be6b-5097002ef6b4` | Placeholder | `PlaceholderName`, `DefaultResolution`, `Namespace` |
| `51a11660-6c0d-4598-8c08-419c5845ea1f` | Fixed reference | `Name`, `Namespace` |

All of these fields are strings. `DefaultResolution` and `Name` have the form
`Tc2_Standard, * (Beckhoff Automation GmbH)`: title, version and company. The
version is `*` in every reference seen; that a specific version can appear there
is *inferred*.

An item's `Params` is null or an array of values for the referenced library's
parameters. It has elements only in B. Each is an object of type
`e38db981-1fbe-4d68-b5b0-d55ca6086daa` with a `Name`, a string, and an `Exp`, an
expression object. The only expressions seen are literals, of type
`88513019-926a-4125-ab4f-260cf5e4c63e`, whose `LongValue` holds the number and
whose `TypeClass` is `AnyInt` or `Bool`.

### Project Settings

`OptionData` is an array of bytes that holds a UTF-16 little-endian XML document
with a byte order mark. It is not needed to read source.

## Reading the Unexpected

Apart from the unknown object kind in C5, none of these conditions occurs in an
examined file, so the responses below are rules for a reader, not observations. A reader must report each problem it
meets with the entry it was in, and must never guess at a value. A problem in
one object does not stop the reading of others unless the table says so.

| Condition | Response |
|---|---|
| Not a ZIP archive, or the central directory is damaged | Not a readable library. Stop. |
| An entry that is encrypted, or uses a compression method the reader lacks | Report it. Treat the entry as missing. |
| Either shared table missing | Stop. No object can be read without both. |
| Two entries with the same name, ignoring case | Not established which one counts. Report it and use neither. For a shared table, stop. |
| A `.meta` entry with no `.object` entry, or the reverse | Report the object as incomplete. Do not use it. |
| An unrecognized entry name | Ignore it. The set of other entries varies. |
| An object entry whose first 16 bytes differ | Another format version may differ anywhere. Report the entry and do not decode it. |
| The length at offset 16 is not the number of bytes that follow | The entry is truncated or damaged. Report it and do not use the object. |
| Data ends inside a value, or bytes remain after the root object | As above. For a shared table, stop. |
| A varint of more than five bytes, or above 32 bits | Damaged data. As for truncation. |
| A count larger than the bytes left in the entry | Damaged data; every element takes at least one byte. As for truncation. Check this before reserving memory. |
| A string index or schema id that occurs twice in its table, or a string index of `count` or more | Not established which one counts. Stop. String indices out of ascending order are normal. |
| Text that is not valid UTF-8 | Do not replace characters silently. Report each object that uses the string. |
| A string index or schema id out of range | In an object entry, report it and do not use the object. In the schema table, stop. |
| An unknown type code in the schema table | If its high bit is set, consume a string reference (*inferred*), otherwise nothing. Objects that use the schema cannot be read, because the size of the value is unknown. Report those objects only. |
| An unknown type code inside an entry | The rest of the entry cannot be read. Report it and do not use the object. |
| A null or boolean byte with another value | Damaged data. As for truncation. |
| Objects nested very deeply | Set a limit and report an entry that passes it. The deepest path to source has four objects. |
| An unknown object kind (`TypeGuid`) | The entry still decodes, because the schema describes it. Report the kind and the object's name, because it may hold source, and leave it out. |
| `TypeGuid` differs from the type GUID of the `.object` root, or `Guid` from the entry's name | Report it and do not use the object. |
| A needed field missing, null or of another type | Report it and do not use the object. An unknown extra field is not a problem. |
| An `Implementation` with an unknown type GUID | The body is in a language this document does not describe. Report it. Do not treat the body as empty; the declaration is still usable. |
| `ParentGuid` that names no object, or an owner of the wrong kind, or a cycle | Report it and leave the object out. |
| An unknown key in `Properties` | Ignore it. |
| A folder reference that does not resolve, or a cycle of folders | Report it. The source is still usable. |

## Worked Example

This is a complete library with one function block, built by hand from the rules
above. It has only the fields a reader needs, so it is smaller than a saved
file. The four entries go in a ZIP archive in any order. It contains one
non-ASCII character, whose string is longer in bytes than in characters.

The string table has 29 strings, starting with its count, `1d`. Each is encoded
as the first row shows for string 2, `Latch`: index, byte length, bytes.

```text
02 05 4c 61 74 63 68                              string 2, 5 bytes: Latch
1b 00                                             string 27, 0 bytes: empty
1c 07 3b 20 2f 2f 20 c3 a9                        string 28, 7 bytes: ; // é
```

| Index | String | Index | String |
|---|---|---|---|
| 0 | `11111111-1111-4111-8111-111111111111` | 15 | `Properties` |
| 1 | `00000000-0000-0000-0000-000000000000` | 16 | `TypeGuid` |
| 2 | `Latch` | 17 | `EmbeddedTypeGuids` |
| 3 | `6f9dac99-8de1-4efc-8465-68ac443b7d08` | 18 | `Timestamp` |
| 4 | `81297157-7ec9-45ce-845e-84cab2b88ade` | 19 | `Implementation` |
| 5 | `3b83b776-fb25-43b8-99f2-3c507c9143fc` | 20 | `Interface` |
| 6 | `a9ed5b7e-75c5-4651-af16-d2c27e98cb94` | 21 | `TextDocument` |
| 7 | `f3878285-8e4f-490b-bb1b-9acbb7eb04db` | 22 | `TextLines` |
| 8 | `a5de0b0b-1cb5-4913-ac21-9d70293ec00d` | 23 | `Id` |
| 9 | `System.Guid` | 24 | `Text` |
| 10 | `{2c41fa04-1834-41c1-816e-303c7aa2c05b}` | 25 | `FUNCTION_BLOCK Latch` |
| 11 | `{a5de0b0b-1cb5-4913-ac21-9d70293ec00d}` | 26 | `VAR_INPUT x : BOOL; END_VAR` |
| 12 | `Guid` | 27 | (empty) |
| 13 | `ParentGuid` | 28 | `; // é` |
| 14 | `Name` | | |

The schema table:

```text
06                                                6 schemas
01 04 07                                          schema 1: type 81297157…, 7 fields
0c 80 09                                            Guid
0d 80 09                                            ParentGuid
0e 0e                                               Name
0f 85 0a                                            Properties
10 80 09                                            TypeGuid
11 00                                               EmbeddedTypeGuids
12 0a                                               Timestamp
02 03 02                                          schema 2: type 6f9dac99…, 2 fields
13 0f                                               Implementation
14 0f                                               Interface
03 06 01                                          schema 3: type a9ed5b7e…, 1 field
15 0f                                               TextDocument
04 05 01                                          schema 4: type 3b83b776…, 1 field
15 0f                                               TextDocument
05 07 01                                          schema 5: type f3878285…, 1 field
16 81 0b                                            TextLines
06 08 02                                          schema 6: type a5de0b0b…, 2 fields
17 0a                                               Id
18 0e                                               Text
```

`11111111-1111-4111-8111-111111111111.meta`:

```text
02 20 09 28 00 00 00 00 00 00 00 00 00 00 00 00   format GUID
12 00 00 00                                       18 bytes follow
0f 01                                             object, schema 1
00                                                Guid = string 0
01                                                ParentGuid = string 1: no owner
02                                                Name = string 2
00 00 00                                          Properties: 0 entries, key type 0x00, value type 0x00
03                                                TypeGuid = string 3
00                                                EmbeddedTypeGuids = null
00 40 e4 47 02 22 c1 08                           Timestamp: 2000-01-01 00:00:00
```

`11111111-1111-4111-8111-111111111111.object`:

```text
02 20 09 28 00 00 00 00 00 00 00 00 00 00 00 00   format GUID
32 00 00 00                                       50 bytes follow
0f 02                                             object, schema 2
04 05                                             Implementation: schema 4; TextDocument: schema 5
01 0f                                               TextLines: 1 of type 0x0F
06 03 00 00 00 00 00 00 00 1c                         schema 6: Id = 3, Text = string 28
03 05                                             Interface: schema 3; TextDocument: schema 5
03 0f                                               TextLines: 3 of type 0x0F
06 01 00 00 00 00 00 00 00 19                         schema 6: Id = 1, Text = string 25
06 02 00 00 00 00 00 00 00 1a                         schema 6: Id = 2, Text = string 26
06 04 00 00 00 00 00 00 00 1b                         schema 6: Id = 4, Text = string 27
```

The result is a function block `Latch` with no owner and no folder. Its
declaration is `FUNCTION_BLOCK Latch`, a line feed, `VAR_INPUT x : BOOL;
END_VAR` and a line feed. Its body is `; // é`, with no line feed.

These changes to the example give other cases:

| Change | Expected |
|---|---|
| Move the entry of string 0 to the end of the string table | No change to the result |
| Remove the last byte of the `.object` entry | The length at offset 16 does not match |
| Change the final `1b` of the `.object` entry to `1d` | String index out of range: there are 29 strings |
| Change `0f 02` at offset 20 of the `.object` entry to `0f 07` | Schema id out of range: there are 6 schemas |
| Change `17 0a` in schema 6 to `17 03` | Unknown type code; the object cannot be read |
| Use a string 5 with another GUID | Unknown implementation language; the declaration is still usable |
| Use a string 3 with another GUID | Unknown object kind |

## Not Established

No examined file contains any of the following, so this document does not say
how they are stored:

- bodies in Ladder Diagram, Function Block Diagram, Sequential Function Chart,
  Continuous Function Chart or Instruction List;
- actions and transitions;
- properties of an interface, and their accessors. A method of an interface has
  a different kind from a method of a function block, so these may too;
- programs;
- values of the types `0x03` to `0x07`, `0x09` and `0x0B` to `0x0D`, and the
  high-bit code `0x82`;
- empty values of the types `0x84` and `0x86`;
- library parameters whose value is not an integer or boolean literal;
- libraries saved with protected or hidden source.

`.compiled-library` files were not examined.
