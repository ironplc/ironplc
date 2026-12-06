# A TwinCAT GVL's Name Is a Namespace for Its Variables

status: proposed
date: 2026-12-06

## Context and Problem Statement

TwinCAT stores each global variable list (GVL) as a `.TcGVL` object. The
object's `Name` attribute names the list, and its `<Declaration>` holds
one or more `VAR_GLOBAL` blocks. Program code reaches a variable of the
list through that name:

```
{attribute 'qualified_only'}
VAR_GLOBAL CONSTANT
    cLimit : INT := 5;
END_VAR
```

```
PROGRAM MAIN
VAR
    a : INT := GVL.cLimit;
END_VAR
```

TwinCAT 4024.66 accepts this ([issue 2589](https://github.com/ironplc/ironplc/issues/2589)).
IronPLC rejected it with P4038, because it discarded every `.TcGVL` file:
the reader returned an empty library for one. No variable of a GVL could be
reached in any form, by `GVL.cLimit` or by `cLimit`, in an initializer or
in a statement.

Reading the variables is not enough on its own. A top-level `VAR_GLOBAL`
block in a `.st` file declares into the library-wide global scope, where a
variable is reached by its bare name. Where do a GVL's variables go?

## Decision Drivers

* **A ported program means what it meant.** A name reaches the declaration
  TwinCAT reaches with it, and nothing TwinCAT rejects is accepted
  ([ADR-0036](0036-no-ironplc-dialect.md)).
* **Two GVLs may declare the same name.** `GVL_IO.bStart` and
  `GVL_HMI.bStart` are different variables, and a project that has both is
  valid.
* **One answer to which declaration a name means**
  ([ADR-0066](0066-name-resolution-is-an-analyzer-function.md)).
* **A new kind of scope is a compile error wherever scopes are told
  apart**, not a case a pass silently skips (`ironplc_dsl::scope`).

## Considered Options

* A named list in a scope of its own
* The list's variables as top-level globals, with `GVL.x` as another way to
  write `x`
* The list's constants in a side table that only the initializer fold reads

## Decision Outcome

Chosen option: "A named list in a scope of its own", because it is the only
option in which the list's name is what reaches its variables.

* **`LibraryElementKind::GlobalVariableList`** holds the list: its name and
  the variables of all its `VAR_GLOBAL` blocks, in order. `ironplc-sources`
  builds one from each `.TcGVL`, naming it by the `Name` attribute. A GVL
  without the attribute, or whose declaration holds anything other than
  `VAR_GLOBAL` blocks, is malformed (P0009).
* **The list is a scope** (`#[recurse(scope)]`). Its variables are declared
  in the list's scope, which no other declaration is nested in, so none of
  them lands in the library-wide global scope. There is no default GVL.
* **A variable of the list is reached through the list's name**:
  `GVL.cLimit`.
* **A list is a `VAR_GLOBAL` outside a `CONFIGURATION`**, and a strict
  edition rejects it as it does a top-level block (P4028).

The bare name (`cLimit`) does not reach a variable of a list, whether or
not the list is `{attribute 'qualified_only'}`. TwinCAT may resolve it for
a list without the attribute; that has not been observed, and IronPLC does
not interpret pragmas yet. The maintainer accepted that such a use reports
P4007 or P4038 until a report shows what TwinCAT does.

### Consequences

* Good, because two lists may declare the same name without a repeated
  declaration being reported.
* Good, because a strict edition still tells a TwinCAT user which of a
  project's constructs another toolchain would reject
  ([ADR-0012](0012-accept-vendor-dialect-files-as-is.md)).
* Bad, because every pass that matches on library elements handles one more
  kind.
* Bad, because a project's GVLs are now checked. A TwinCAT project whose
  GVLs hold something IronPLC rejects reports it, where it passed before
  because the GVLs were never read. The maintainer accepted this.

### Confirmation

`ironplc-sources` tests read a `.TcGVL` into a named list, and the
initializer fold's tests resolve `GVL.cLimit` to its value, alone, in an
expression and for an alias type, while the bare name and another list's
name do not. A CLI test checks a TwinCAT project that does the same.

### Implementation Status

Landed: reading a `.TcGVL` as a named list, and a constant of a list
reached through the list's name in a variable initializer or a `TYPE`
default.

Not landed:

* A variable of a list in a statement (`a := GVL.nVar;`) is reported as
  undefined (P4007), and lowering gives a list's variables no storage
  ([issue 2710](https://github.com/ironplc/ironplc/issues/2710)).
* A variable of a list that is not a constant is not an initializer
  (`a : INT := GVL_V.nVar;` reports P4038). TwinCAT accepts it
  ([issue 2711](https://github.com/ironplc/ironplc/issues/2711)).
* A constant of a list in a type (`ARRAY[0..GVL.cLimit] OF INT`) is a
  syntax error. TwinCAT accepts it
  ([issue 2712](https://github.com/ironplc/ironplc/issues/2712)).
* The bare name, as above.

## Pros and Cons of the Options

### A named list in a scope of its own

* Good, because the list's name reaches its variables, as in TwinCAT.
* Good, because two lists may declare the same name.
* Bad, because it adds a library element and a scope kind that every pass
  matching on either has to handle.

### The list's variables as top-level globals, with `GVL.x` as another way to write `x`

This is what a `.st` file's top-level `VAR_GLOBAL` gets, with qualified
access added on.

* Good, because it is the smallest change: most passes already handle
  top-level globals.
* Bad, because two lists that declare the same name report a repeated
  declaration (P4014), which TwinCAT accepts.
* Bad, because the bare name reaches the variable of a `qualified_only`
  list, which TwinCAT rejects.

### The list's constants in a side table that only the initializer fold reads

* Good, because it fixes the constant initializer and changes nothing else.
* Bad, because it is a second model of a GVL, held by one pass, that the
  first model would have to replace as soon as a statement needs a GVL
  variable.
