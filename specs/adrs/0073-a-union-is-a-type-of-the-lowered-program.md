# A Union Is a Type of the Lowered Program

status: proposed
date: 2026-12-14

## Context and Problem Statement

CODESYS and TwinCAT declare a union as a named type whose members share
storage:

```
TYPE U : UNION i : INT; r : REAL; d : DWORD; END_UNION; END_TYPE
```

IronPLC parses and analyzes this under `--allow-union`
([union-types.md](../design/union-types.md)). The AST and the analyzer's
`SemanticType::Structure` carry a `MemberLayout`, `Sequential` or
`Overlapping`, and the analyzer sizes a union as its largest member. Lowering
stops there: a program that reaches a union reports P9999, and because
`check` runs lowering
([ADR-0058](0058-the-analyzer-decides-and-lowering-translates.md)), so does
`check`. TcUnit 1.3.1 declares one (`U_ExpectedOrActual`), which keeps
`check` from passing on it ([tcunit-support.md](../design/tcunit-support.md)).

Two facts about the bytecode backend shape the answer:

* **Every field takes one 8-byte slot**
  ([ADR-0026](0026-structure-memory-layout.md)), and every array element
  does too. So a union's members can share the union's first slot, but an
  `ARRAY[0..3] OF BYTE` member cannot lie over a `DWORD` member byte for byte:
  its elements are 8 bytes apart.
* **A store writes the whole slot.** The VM stores the 64-bit value on its
  stack, which holds an `INT` sign-extended. A store of `INT` -1 into a slot
  therefore sets all eight bytes. In a union, a later read of a `DINT` member
  would then give -1, where TwinCAT gives 16#0000FFFF over zeroed storage.

How does the lowered program represent a union, what does reading a member
mean after another member was written, and which unions are lowered now?

## Decision Drivers

* **The real target's behaviour**
  ([ADR-0036](0036-no-ironplc-dialect.md)): a union a program can read
  through any member, as TwinCAT's can, and which gives the value TwinCAT
  gives.
* **Every backend handles a union, and the compiler says where**
  ([backend-guide.md](../steering/backend-guide.md), "When the IR Changes"):
  each match over a type kind names every variant, so a kind added later
  fails to compile wherever it is not handled.
* **One meaning on every target**
  ([lowered-program.md](../design/lowered-program.md), §3.10): what a read
  gives is a rule of the lowered program, not something each backend decides.
* **Memory safety of the VM** ([ADR-0005](0005-safety-first-design-principle.md)):
  no member may let a program forge what the VM trusts, such as a string's
  header or a reference.
* **Keep within the slot layout** (ADR-0026), whose packed alternative is a
  larger change than unions need today.

## Considered Options

* **A** — A union is a type kind of its own in the lowered program,
  `TypeKind::Union`, whose members overlap from its first byte.
* **B** — `TypeKind::Structure` gains a `layout`, as the AST does.
* **C** — Lowering rewrites a union of scalars as an `LWORD`, and each member
  access as bit operations on it.
* **D** — A packed, byte-accurate layout for every type a union holds
  (ADR-0026's option B).

## Decision Outcome

Proposed option: **A — a union is a type kind of its own**, because it is the
only option where the compiler finds every place in lowering and every
backend that must handle a union, and it keeps the members a debugger shows.

* **The type.** The IR gains `TypeKind::Union { fields: Vec<Field> }`. Its
  fields have no section, as a structure's do. `Projection::Field` selects a
  member, and `TypeTable::fields` gives a union's members.
* **Meaning of a member.** §3.10 of the lowered-program design gains a rule:
  * A union's members all start at its first byte, and a union is as large as
    its largest member.
  * A member is stored as the little-endian bytes of its value as its type
    represents it. That is an integer or bit string in two's complement at
    its width, a real in IEEE 754 binary32 or binary64, a time or date as the
    count [ADR-0021](0021-time-32bit-ltime-64bit.md) and
    [ADR-0025](0025-datetime-unsigned-representation.md) give it, and a
    `BOOL` as one byte, 1 or 0.
  * Storing a member sets its bytes and leaves the union's other bytes as
    they were.
  * Reading a member gives the value its bytes hold. A `BOOL` member reads
    `TRUE` when its byte is not 0.
* **The bytecode backend's layout.** A union takes as many slots as its
  largest member, and every member starts at its first slot. The one place
  that gives a field's slot, `layout::field_slots`, gives 0 for each member
  of a union.
* **The bytecode backend's emission.** A store of a member narrower than
  8 bytes reads the slot, replaces the member's bytes, and writes the slot
  back. A read keeps the member's bytes, then sign-extends or zero-extends
  them to its type, or for a `BOOL` compares its byte with 0.
* **What is lowered now.** A union whose members are all `BOOL`, integers,
  bit strings, reals or times and dates. Every such member fits in 8 bytes,
  so every such union takes one slot, and its members overlap byte for byte
  as TwinCAT's do. A union with any other member still reports P9999:
  * A string member would let a store of another member overwrite the
    string's header, which the VM trusts. How a string member overlaps is a
    later decision.
  * An array or structure member's slots are 8 bytes apart, so its bytes do
    not overlap the other members' as TwinCAT's do (option D).
  * A reference or function block instance member would let a program forge
    a reference or an instance.
  * An enumeration or subrange member's read could give a value outside its
    type, which lowering's other rules assume cannot happen.
* **Starting value.** The union's storage starts zeroed, and the one member
  whose starting value is given, by the declaration or by its type's default,
  is then stored. A starting value that sets more than one member reports
  P9999 until the vendor rule is known (see below).

### Consequences

* Good, because a union of scalars, the kind TcUnit and the common
  `DWORD`-over-`REAL` idiom declare, compiles and runs with TwinCAT's
  results, on every backend that follows the rule.
* Good, because adding the kind makes every match over `TypeKind` in lowering
  and the bytecode backend fail to compile until it handles a union.
* Neutral, because a union's overlap follows each type's representation as it
  stands. Where that representation differs from TwinCAT's, as `LTIME`
  counting milliseconds does ([ADR-0021](0021-time-32bit-ltime-64bit.md)), a
  union shows the difference.
* Neutral, because the rule fixes the byte order as little-endian, the order
  of TwinCAT's targets. On a controller of the other byte order, a CODESYS
  union of members of different widths gives other values.
* Bad, because TcUnit's `U_ExpectedOrActual` holds string members, so it
  still reports P9999 until a later decision covers strings. TcUnit is also
  blocked on `POINTER TO`, `ADR` and `MEMCPY`, which it uses to fill the union.
* Bad, because a narrow member's store costs a read of the slot, and a read
  costs a mask and an extension, over a structure field's.

### Confirmation

* `lowered-program.md` gains the §3.10 rule as a requirement, proven by
  end-to-end programs that write one member and read another: `REAL` and
  `DWORD`, `INT` and `DINT` over a nonzero slot, `BYTE` and `WORD`, and a
  `BOOL` read of a byte other than 0 and 1.
* `union-types.md` gains the lowering and codegen requirements, including a
  union as a structure field, an array element, an input and a result, and
  P9999 for each member kind not lowered.
* `layout::field_slots` has a unit test that gives 0 for every member of a
  union.
* On acceptance, `union-types.md` stops listing union lowering as not
  implemented.

## Pros and Cons of the Options

### A — A type kind of its own

* Good, because each backend and lowering are made to handle it by the
  compiler.
* Good, because the members stay in the lowered program, so debug
  information shows them.
* Good, because it extends to the member kinds left out now, without a new
  representation.
* Bad, because it changes the IR, so every backend handles it in the same
  change (today, only the bytecode backend).

### B — A `layout` on `TypeKind::Structure`

* Good, because it mirrors the AST and the analyzer.
* Bad, because almost every match on a structure kind is written
  `TypeKind::Structure { .. }`, which ignores a new field silently, so the
  compiler would not find the places that must treat a union differently.

### C — Lowering rewrites a union as an `LWORD`

* Good, because the IR and the backends do not change.
* Bad, because the members disappear from the lowered program, so a debugger
  shows one `LWORD` instead of the members.
* Bad, because every place through a union, such as `s.u.i` or `a[n].r`,
  must be rewritten as bit operations on its container.
* Bad, because the IR has no operation that reinterprets a real's bits as an
  integer, so one would be added anyway.
* Bad, because it stops at 8 bytes: a union with a string or array member
  needs another representation.

### D — A packed layout for everything a union holds

* Good, because every member, an array of bytes included, overlaps byte for
  byte, as TwinCAT's `MEMCPY` into a union expects.
* Bad, because it is ADR-0026's packed layout for every type a union can hold,
  with loads and stores of each width at any byte offset: a larger change than
  unions of scalars need. It stays open for a later decision.

## More Information

### Vendor behaviour to confirm before accepting

* What TwinCAT and CODESYS do when a union's starting value sets more than
  one member, by the declaration (`u : U := (i := 1, r := 2.0)`) or by
  member defaults. Analysis accepts both today.
* What a `BOOL` member gives when its byte holds a value other than 0 or 1.

### Delivery

* A prefactor, under review: `layout::field_slots` gives each field's slot from one
  place ([#2846](https://github.com/ironplc/ironplc/pull/2846)).
* The core change: the IR kind, lowering, the bytecode backend, the §3.10
  rule, and the requirements and tests above.
* The `BIT` type is a separate change; a `BIT` member reports P9999 until it
  has its own rule.

### Relationship to other records

* Works within [ADR-0026](0026-structure-memory-layout.md): a union of
  scalars takes one slot, and option D is the packed layout ADR-0026 leaves
  for later.
* Follows [ADR-0058](0058-the-analyzer-decides-and-lowering-translates.md):
  analysis decides which declarations are unions; lowering translates them
  into the kind.
