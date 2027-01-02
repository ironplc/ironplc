# Base Set Authoring

How to add a base set for another product, or change one IronPLC bundles. A
base set is the standard functions and function blocks a program has with no
library reference; exactly one is selected for each compilation, by the profile
or by `--base-set`. The design is
[Base Sets and Library Definitions](../design/base-sets-and-library-definitions.md),
and the decisions behind it are ADR-0074, ADR-0075 and ADR-0078.

## Applies To

Anyone, human or AI, adding or changing a base set under
`compiler/base-sets/resources/`. Base sets are compiled into IronPLC; a user
cannot supply one, so a new product's base set is a change to this repository.

## Is a Base Set What the Product Needs?

A product's standard surface usually splits three ways. Put each name where it
belongs:

| What the product has | Where it goes |
|---|---|
| A name of IronPLC's standard function tables, with no library reference | The base set's `keep` list |
| Such a name, declared differently from IEC 61131-3 (other input names or types) | The `keep` list and a `[[function]]` entry |
| A vendor function or data type, with no library reference, whose name is not in the tables | An ST source of the base set |
| A vendor name whose argument's type selects one of the base set's own functions, as TwinCAT's `TO_STRING` selects a typed conversion | An `[[overload]]` entry (ADR-0094) |
| Names the product has only through a library reference | A library definition (when they are IronPLC's standard operations) or a compatibility library (ST) |

A product never gets names through its base set that it has only through a
library: TwinCAT's `LEN` and `TON` come from `Tc2_Standard`, so the `twincat`
base set does not keep them. Selecting a profile activates no library
(ADR-0075).

The exception is a library that is the product's own implementation of the IEC
61131-3 functions and is installed with the product, as RuSTy's `iec61131std`
is: its names belong in the base set.

## Step 1: Establish the Facts in a Clean-Room Spec

A base set reproduces a vendor's interface, so it is authored under Tier B of
the [Compatibility Library Authoring Policy](compatibility-library-authoring.md):
from the vendor's public documentation only, with a spec written first and
merged as its own non-squashed commit before the base set changes. Follow that
policy's allowed and forbidden inputs; do not restate them here.

Write the spec at `specs/design/library-interfaces/<product>-operators.md`.
[twincat-operators.md](../design/library-interfaces/twincat-operators.md) is
the model. It must answer:

1. **Which edition's tables to start from:** Edition 2, or Edition 3, which adds
   `ATAN2` and `CTU_INT`, `CTD_INT`, `CTUD_INT`.
2. **Which names of those tables the product has with no library reference.**
   List the ones it has, and list the ones its documentation does not name, so
   a reviewer can check both against the pages.
3. **How many inputs `CONCAT` and the comparisons `GT`, `GE`, `EQ`, `LE` and
   `LT` take:** two, or any number.
4. **Which of those names the product declares differently from IEC 61131-3**,
   with the declaration its documentation gives.
5. **Which vendor functions and data types it has with no library reference**
   whose names are not in the tables.
6. **Which names it has only through a library**, so the base set leaves them
   out.

Record each documentation page the spec cites, by URL. Behavior that differs
from IEC 61131-3 is not part of a declaration: note it for a behavior policy
(ADR-0049), not for the base set.

## Step 2: Write the Base Set

Create `compiler/base-sets/resources/<name>/base-set.toml`. The design's
*Base sets* section defines every key; in short:

```toml
name = "<name>"                 # as --base-set takes it
references = ["https://..."]    # the pages the spec cites; never empty
edition = 2                     # fact 1
extensible_concat = false       # fact 3
extensible_compare = false      # fact 3
sources = ["VENDOR_FN.st"]      # fact 5; omit for none
system_globals = ["uptime"]     # the compiler's globals the sources read; omit for none

keep = [                        # fact 2: every name, written out
    "ABS",
    # ...
]

[[function]]                    # fact 4: one per name declared differently
name = "TRUNC"
operation = "TRUNC"
returns = "DINT"
inputs = [{ name = "IN", type = "REAL" }]

[[overload]]                    # one per name its argument's type selects for
name = "TO_STRING"
implementations = ["BOOL_TO_STRING", "INT_TO_STRING"]  # every one written out
```

- **`keep`** lists every name, with no patterns, so the file is the complete
  list a reviewer checks against the spec. Generate it from the tables and the
  spec's rules, then commit the written-out list. Comment the file's head with
  what it leaves out and why.
- **A `[[function]]` entry** names a function the base set keeps, in a library
  definition's entry format, and runs one of IronPLC's operations. It is
  checked against that operation, so its input and return types must be types
  the operation takes there. When the vendor's declaration cannot be written
  this way, choose the nearest declaration that is, and record the gap in the
  spec, the design and the base set's reference page, as the `twincat` base
  set does for `EXPT`'s bit string arguments.
- **An ST source** follows ADR-0042 rules 2 and 3: a body that can be written in
  ST is ST, and a native capability is reached through a `__` intrinsic. It
  must not declare a name of the tables, kept or not (REQ-BSD-analyzer-020);
  a name the product declares differently is a `[[function]]` entry instead.
  Head each file with a comment naming the clean-room spec it was written from,
  and the non-affiliation statement.
- **An `[[overload]]` entry** (ADR-0094) names a vendor name and the base
  set's own functions it stands for: names it keeps and functions its ST
  sources declare. The argument's type selects one, exactly, with no
  conversion. List one implementation per input type: two spellings of one
  type, such as `DT_TO_STRING` and `DATE_AND_TIME_TO_STRING`, are one. The
  implementations take the same number of inputs, and the overload's own name
  is not a function the base set has. Its spec says what the vendor's
  overload does with an untyped literal and with a type no implementation
  takes, or that it is not established.

## Step 3: Register It

A new base set needs a name in code, and a profile when it is a new product:

- `compiler/base-sets/src/lib.rs`: a `BaseSetName` variant, and its arms in
  `ALL`, `as_str`, `description`, `file` and, for each ST source, `source`.
- `compiler/parser/src/options/profile.rs`: a `Profile` that selects it, with
  the product's dialect and behavior policies, when the product is new.
- `docs/extensions/profiles.json`: run `cd compiler && just docs-profiles`. The
  documentation [generates](doc-standards.md#generate-lists-of-profiles) every
  list of profiles and base sets from it.

`ironplcc profiles`, the MCP server's option list and the playground read
`BaseSetName::ALL`, so they need no change; their tests that list every name
do.

## Step 4: Test It

The existing tests cover every bundled base set without change. Run them, and
expect them to fail if the file is wrong:

- the file parses, with references and no name kept twice
  (REQ-BSD-base-sets-001);
- it keeps only names of its edition's tables (REQ-BSD-analyzer-006);
- every listed source is bundled, and declares no name of the tables
  (REQ-BSD-analyzer-020);
- every entry fits its operation and names a kept function
  (REQ-BSD-analyzer-021);
- every overload names functions the base set has, with agreeing input
  counts and differing input types (REQ-BSD-analyzer-028).

Add, in `compiler/analyzer/src/base_set/tests.rs`, a test that holds the keep
list to the spec's rules, as
`bundled_when_twincat_then_keeps_edition_2_names_twincat_documents_but_tc2_standards`
does, so a later edit to the file cannot drift from the spec. Add analysis
tests for each entry's declaration and for which implementation each
overload's argument selects, and an end-to-end test in
`compiler/codegen/tests/it/` that runs each entry, each ST source and each
overload. When the
product has a library definition, test that activating it under the profile is
no duplicate, as REQ-BSD-analyzer-018 does for `twincat` and `Tc2_Standard`.

## Step 5: Document It

- `docs/reference/base-sets/index.rst`: a row for the base set.
- A page under `docs/reference/base-sets/` when it has entries or ST sources:
  what it leaves out, each entry's declaration and how it differs from IEC
  61131-3, and each source's functions and data types, as
  `docs/reference/base-sets/twincat.rst` does.
- `docs/trademarks.rst` when the product's name is a trademark.
- The product's "Coming from" guide, per the
  [Coming-from Guide Authoring](coming-from-guide-authoring.md) rules, when it
  has one.

## Reviewer Checklist

- The clean-room spec was merged as its own commit before the base set, and
  the base set's `references` are the pages it cites.
- `keep` matches the spec, and a test holds it there.
- Every entry is a declaration the spec records, and every gap between an
  entry and the vendor's declaration is written down.
- No ST source declares a name of the tables, and each body is own work.
- No name the product has only through a library is kept.
