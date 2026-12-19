# Plan: Base sets and library definitions

## Goal

Build what [base-sets-and-library-definitions.md](../design/base-sets-and-library-definitions.md),
[ADR-0074](../adrs/0074-a-vendor-library-of-standard-operations-is-a-bundled-definition.md)
and [ADR-0075](../adrs/0075-a-profile-selects-the-dialect-the-behavior-policies-and-the-base-set.md)
describe:

- `--profile` selects a dialect, the behavior policies and a base set.
- A base set is a bundled TOML file that says which of the analyzer's standard
  names a compilation keeps.
- `Tc2_Standard` is a bundled library definition, activated by a reference.
- The `twincat` base set replaces `Tc2_BuiltIns`.

The end state for TcUnit is that `ironplcc check --profile twincat TcUnit`
reports no P4023 and no P6011 for `Tc2_Standard`.

## Architecture

What the code does today, and where each piece of the design attaches to it:

- **Options.** `compiler/parser/src/options.rs` (720 lines).
  - `define_compiler_options!` maps each `Dialect` to its flags and to the
    alternatives of its policies (`policies { ... }`).
  - `CompilerOptions::from_dialect` is the one place presets are applied.
  - The profile becomes a second enum beside `Dialect`, with the same five
    names.
  - Its preset takes over the `policies` arms and the base set's name.
    `Dialect` keeps only the `--allow-*` arms.
- **Standard names.** `analyzer/src/stages.rs` (`resolve_types`, about lines
  200–250) builds the type environment with `with_stdlib_function_blocks()`
  plus `get_optional_stdlib_function_blocks(options)`, and the function
  environment with `with_stdlib_functions()`. It then adjusts them by four
  flags:
  - `allow_atan2` inserts `ATAN2`;
  - `!allow_extensible_concat` replaces `CONCAT`;
  - `!allow_extensible_compare` replaces the comparisons;
  - `allow_int_counter_names` adds the `_INT` counters, in
    `stdlib_function_block.rs`.

  The base set replaces exactly this block. The tables
  (`intermediates/stdlib_function.rs`, `stdlib_function_block.rs`,
  `operator_function_form.rs`) stay as they are.
- **Operations already ride on the declaration.**
  - `FunctionSignature` carries `builtin_function: Option<BuiltinFunction>`.
  - A standard function block's `TypeAttributes` carries
    `standard_block: Option<StandardFunctionBlock>`.
  - Codegen compiles a call from the operation, not from the name.
  - So a library definition's entry becomes a `FunctionSignature` or a
    standard block whose parameter names are the vendor's and whose operation
    is the table's. Lowering and the VM do not change.
  - Two things remain:
    - mapping an input to its operand where the order differs;
    - the conversion at a declared type such as `STRING(255)`.
- **Libraries.**
  - `sources/src/libraries/mod.rs` (`LibraryRegistry`) reads ST compatibility
    libraries from disk at run time (`resources/libs` beside the executable).
  - It reports P6011 for a name it does not have.
  - `project/src/project.rs` loads the activated libraries and passes them to
    `analyze_with_library_files`.
  - `sources/src/discovery/plcproj.rs` adds `TWINCAT_IMPLICIT_LIBRARIES`
    (`Tc2_BuiltIns`) to every discovered `.plcproj`.
- **Crate boundaries.**
  - `analyzer` depends on `parser`, not on `sources`.
  - `project` depends on both, and is where the CLI, the language server, MCP
    and the playground meet.
  - So:
    - the analyzer owns everything it must check against its tables: the base
      set's keep list and the definitions;
    - `sources` only learns the definitions' names, from `project`, so that a
      reference to one is not P6011.
- **Embedding.**
  - Base sets and definitions are embedded with `include_str!`, as the design
    requires ("the playground serves no file for one").
  - ST libraries stay on disk.

## Prefactoring

Three prefactors. Each is behavior-preserving, and each is a pull request of
its own (PRs 2 and 3 below; the third is inside PR 2):

1. **Base sets over the tables (PR 2).** Move the environment-building block of
   `resolve_types` into a new `analyzer/src/base_set.rs` that builds both
   environments from a selected base set. The block already has five
   conditional adjustments, and a sixth source of names (definitions) is
   coming; one function that owns "which standard names exist" is the signal
   for this prefactor. The two IEC base sets keep every name, and the four
   flags still adjust the result, so every program compiles as today.
2. **A test helper for a compilation's options (inside PR 2).** Many tests
   build `CompilerOptions { allow_atan2: true, ... }` or call
   `from_dialect`. PR 5 replaces those flags with a base set. Before it, route
   such tests through a small helper per crate (one exists already in
   `lowering/src/test_support.rs`), so PR 5 changes the helper, not dozens of
   tests.
3. **`--profile` and `--base-set` on every surface (PR 3).** Each profile
   selects exactly what its dialect preset selects today.

No prefactor is needed for `options.rs` itself. With a second preset enum it
stays under the 1000-line limit. If it does not, the profile moves to
`parser/src/options/profile.rs` in PR 3.

## Decisions

Each needs the maintainer's answer before the PR that depends on it.

1. **Where the base sets live.**
   - The design puts them in `compiler/sources/resources/base-sets/`.
   - But the analyzer, which must filter its tables by the keep list and
     check that list against them (REQ-BSD-analyzer-006, 019), cannot read
     the `sources` crate.
   - *Options:*
     - (a) Move them to `compiler/analyzer/resources/base-sets/`, beside the
       definitions. The analyzer resolves `CompilerOptions.base_set` by
       itself and parses the base set's ST with `ironplc_parser`. Every caller
       of `analyze` gets the base set with no plumbing.
     - (b) Keep the design's location. `project` loads the file and passes a
       base set value into `analyze`, which changes its signature and every
       caller, including hundreds of tests.
   - Nothing changes for users either way.
   - *Recommendation:* (a), with a one-line design update in PR 2.
2. **The four library flags before CODESYS is researched.**
   - The `codesys` dialect turns off extensible `CONCAT` and comparisons
     today.
   - ADR-0075's *Delivery* keeps the four flags, applied to the selected base
     set, until a `codesys` base set exists, which waits on fact 4.
   - *Options:*
     - (a) Add a `codesys` base set now holding what the preset gives today
       (Edition 2, every name kept, `CONCAT` and comparisons not extensible).
       Its `references` are the CODESYS pages the existing flag cites.
       Remove all four flags in one PR (PR 5). Fact 4 later edits that one
       file.
     - (b) Follow ADR-0075 as written. The flags stay, and the analyzer
       applies them over the base set, until fact 4 is established.
   - What each changes for users: with (a), `--allow-atan2` and the other
     three stop being accepted sooner; with (b), later, and until then a flag
     and a base set key both decide extensibility.
   - *Recommendation:* (a). It is today's behavior under a name, and it
     removes the two-way interaction between the flags and the base set's
     keys. It departs from ADR-0075's *Delivery*, which PR 5 would update.
3. **Whether `Tc2_Standard` may land incomplete.**
   - The design says a definition specifies every member of its library.
     Fact 2 (all of `Tc2_Standard`'s members) is the slowest fact to
     establish.
   - *Options:*
     - (a) The interface spec and the definition list the members established
       so far: at least TcUnit's six string functions and the IEC-named
       function blocks. The spec says what is still missing. A missing member
       is P4017 until added.
     - (b) Wait for the whole library.
   - *Recommendation:* (a), with a sentence in the design saying the
     definition grows with its spec.
4. **`--library Tc2_BuiltIns` after PR 8.**
   - The design has it become P6011, as for any library IronPLC does not
     bundle. Nobody answered this when the design merged.
   - *Options:*
     - (a) P6011.
     - (b) Accept it as a no-op with a warning.
   - *Recommendation:* (a). It is the design, and there is no deprecation
     period (ADR-0075, decision 5).
5. **The order of delivery.**
   - The ADRs' *Delivery* lists agree on an order but group the work
     differently from the PRs below.
   - In particular, the definition mechanism (PR 6) lands before
     `Tc2_Standard` (PR 7), so that it does not wait on fact 2.
   - *Recommendation:* the tracking issue holds the order, and PR 2 points
     both ADRs' *Delivery* at it.

Not decisions, but facts the PRs depend on. They are listed as open in the
design:

| Fact | What it decides | Blocks |
|---|---|---|
| 1: does TwinCAT accept `LEN(IN := s)` with `Tc2_Standard` | REQ-BSD-analyzer-014 | that one requirement in PR 7 |
| 2: `Tc2_Standard`'s members | the definition's content | PR 7 |
| 3: TwinCAT's operators | the `twincat` keep list, its extensibility | PR 8 |
| 4: CODESYS | the `codesys` base set's real content | only the follow-up issue |

Facts 2 and 3 come from Beckhoff's Infosys pages, under the Tier B clean-room
workflow ([compatibility-library-authoring.md](../steering/compatibility-library-authoring.md)).
This cloud environment's network does not allow `infosys.beckhoff.com`, so the
spec work (PR 1) needs a session that does, or the maintainer.

## Design doc reference

- [base-sets-and-library-definitions.md](../design/base-sets-and-library-definitions.md)
- ADR-0074, ADR-0075, and the records they amend:
  [compatibility-libraries.md](../design/compatibility-libraries.md)
  (REQ-CL-sources-008),
  [call-binding.md](../design/call-binding.md),
  [keyword-function-forms.md](../design/keyword-function-forms.md),
  [counter-widths.md](../design/counter-widths.md),
  [atan2-edition-3.md](../design/atan2-edition-3.md).

## Requirement markers across several PRs

A crate lists a design doc in its `build.rs` only when every requirement that
crate owns in that doc has a test. The generated `UNTESTED` list must be empty.
`analyzer` owns requirements that land in PRs 2 to 8. So:

- A PR that implements a requirement writes its test with a BDD name, and a
  comment naming the requirement.
- The PR that lands a crate's last requirement lists the doc in that crate's
  `build.rs`, and converts those comments to `#[spec_test(...)]`.
- In practice:
  - `parser`, `mcp` and `playground` list the doc in PR 5;
  - `codegen` lists it in PR 7;
  - `analyzer` and `sources` list it in PR 8.

## File map

New:

- `compiler/analyzer/src/base_set.rs`: the base set type, its TOML loader, the
  keep filter, and building the two environments (decision 1a).
- `compiler/analyzer/resources/base-sets/{iec61131-3-ed2,iec61131-3-ed3,codesys,twincat}/base-set.toml`.
- `compiler/analyzer/resources/base-sets/twincat/{BOOL_TO_STRING,ST_LibVersion}.st`,
  moved with `git mv` from `compiler/sources/resources/libs/Tc2_BuiltIns/`.
- `compiler/analyzer/src/library_definition.rs` (and tests): the format, the
  loader, the check against operations, and entries to signatures and blocks.
- `compiler/analyzer/resources/definitions/Tc2_Standard.toml`.
- `specs/design/library-interfaces/tc2-standard.md` and
  `specs/design/library-interfaces/twincat-operators.md`.
- `docs/reference/base-sets/` (index and one page per base set).
- `docs/reference/compatibility-libraries/tc2-standard.rst`.
- `docs/includes/base-set-note.rst`.
- `docs/reference/compiler/problems/P9004.rst`.
- `docs/extensions/ironplc_definitions.py`: the docs-build check of a
  definition's page against its file.

Modified:

- `compiler/parser/src/options.rs` and its `tests.rs`: `Profile`,
  `from_profile`, the `base_set` field, policies moved to the profile, the four
  flags removed.
- `compiler/analyzer/src/stages.rs`: calls `base_set.rs`; activated definitions
  join the environments.
- `compiler/analyzer/src/intermediates/stdlib_function{,_block}.rs`,
  `operator_function_form.rs`: an accessor per edition. The flag-gated
  constructors become base set keys.
- Call binding and implicit conversions (`xform_resolve_expr_types`,
  `xform_insert_implicit_conversions`): the operand mapping (REQ-BSD-analyzer-010)
  and conversions at declared types (REQ-BSD-codegen-001), where they do not
  already follow from the signature.
- `compiler/problems/resources/problem-codes.csv`: P9004.
- `compiler/sources/src/libraries/mod.rs`: the registry knows the definitions'
  names.
- `compiler/sources/src/discovery/plcproj.rs`: `TWINCAT_IMPLICIT_LIBRARIES`
  removed.
- `compiler/project/src/project.rs`: activated definitions are split from ST
  libraries and passed to the analyzer.
- `compiler/ironplc-cli/src/cli.rs`, `bin/main.rs`, `src/lsp.rs`:
  `--profile`, `--base-set`, and the language server settings.
- `integrations/vscode/package.json` and `src/initializationOptions.ts`:
  `ironplc.profile`, `ironplc.baseSet`.
- `compiler/mcp/src/tools/*.rs`, `feature_flag_conformance.rs`: `profile`,
  `base_set`, and `list_options`.
- `compiler/playground/src/lib.rs` and the playground's selector.
- The `build.rs` of `parser`, `analyzer`, `sources`, `codegen`, `mcp` and
  `playground`.
- Docs:
  - `docs/reference/compiler/ironplcc.rst`;
  - `docs/explanation/enabling-dialects-and-features.rst`;
  - `docs/includes/allow-flags.rst`;
  - the standard library pages (`concat.rst`, `atan2.rst`, the counters);
  - `P4017.rst` and `P4018.rst`;
  - `compatibility-libraries/index.rst`;
  - `how-to-guides/twincat/use-beckhoff-libraries.rst`;
  - `docs/conf.py` (a redirect for the moved `tc2-builtins` page).
- Specs:
  - `compatibility-libraries.md` (REQ-CL-sources-008 retired);
  - `call-binding.md`, `keyword-function-forms.md`, `counter-widths.md` and
    `atan2-edition-3.md`, which are restated in terms of base sets.

Removed: `compiler/sources/resources/libs/Tc2_BuiltIns/`, and
`docs/reference/compatibility-libraries/tc2-builtins.rst`, which moves under
the base sets pages.

## Tasks

### 0. Tracking issue

- [ ] Open an issue listing PRs 1–8. It holds the order (decision 5) and the
      four facts.

### PR 1: interface specs (facts 2 and 3) — independent of the code

- [ ] `library-interfaces/tc2-standard.md`: the members established, with each
      declaration (`STRING(255)`, input names and order), and what is missing
      (decision 3).
- [ ] `library-interfaces/twincat-operators.md`: TwinCAT's IEC-named operators
      with no library reference, and whether `CONCAT` and the comparisons
      are extensible.
- [ ] Merged as their own non-squashed commits, per the authoring policy.

### PR 2: prefactor — base sets over the tables

- [ ] Add `toml` to `analyzer/Cargo.toml`.
- [ ] Add `base_set.rs`:
  - `BaseSet` with `name`, `references`, `edition`, `extensible_concat`,
    `extensible_compare`, `keep` and `sources`;
  - `BaseSet::bundled(name)`;
  - a loader that rejects unknown keys, an empty `references`, and a keep
    name the edition's tables do not declare, or one declared twice.
- [ ] Add the `iec61131-3-ed2` and `iec61131-3-ed3` files. Each `keep` is
      every name of its edition's tables. Generate each list once by a test
      helper that prints it, then check it in.
- [ ] `CompilerOptions` gains `base_set: BaseSetName`. `from_dialect` sets
      `iec61131-3-ed3` for that dialect, and `iec61131-3-ed2` otherwise.
- [ ] Move the environment block of `resolve_types` into `base_set.rs`:
  - start from the selected base set's kept names;
  - apply the four flags as today, so a flag can only add a name or narrow an
    arity;
  - keep `SIZEOF`, `__TRUNC` and `__MOD` outside the selection.
- [ ] The test-options helper (prefactor 2), in `analyzer`, `codegen` and
      `lowering`.
- [ ] Tests:
  - REQ-BSD-analyzer-001, 002, 006 and 019 (by name, not marker);
  - the whole suite unchanged.
- [ ] Design update for decision 1. Point both ADRs' *Delivery* at the
      tracking issue.
- [ ] `cd compiler && just`.

### PR 3: prefactor — `--profile` and `--base-set` on every surface

- [ ] `Profile` in `options.rs`, with the five names, `ALL`, `FromStr` and
      `Display`, as `Dialect` has them.
- [ ] `CompilerOptions::from_profile(p)` selects exactly what
      `from_dialect(p)` selects today: flags, policies and base set.
- [ ] Order of application: profile, then `--dialect`, then `--allow-*`,
      `--policy-*` and `--base-set`.
- [ ] `--base-set <NAME>` rejects an unknown name with the list of names
      (REQ-BSD-analyzer-003).
- [ ] CLI: both options on every command that takes `--dialect`.
- [ ] Language server: the `ironplc.profile` and `ironplc.baseSet` settings.
      VS Code `package.json` declares them with the names.
- [ ] MCP: `profile` and `base_set` in the options object. `list_options`
      lists the profiles and base sets and marks the defaults
      (REQ-BSD-mcp-001).
- [ ] Playground: a profile selector. The base set follows the profile, or
      the caller's choice (REQ-BSD-playground-001, base set half).
- [ ] REQ-BSD-sources-001: discovery leaves `base_set` alone.
- [ ] Docs: `ironplcc.rst`, `enabling-dialects-and-features.rst`, and the
      `ironplc_flags.py` check if it enumerates options.
- [ ] `cd compiler && just`. Run the VS Code extension's tests too, if its
      settings changed.

### PR 4: core — a dialect preset no longer selects policies

- [ ] Move the `policies { ... }` arms from `Dialect` to `Profile`.
      `from_dialect` sets flags only.
- [ ] Establish the facts. List the tests, docs examples and playground
      embeds whose output changes because `--dialect twincat` (or `codesys`,
      `rusty`) alone now gives the default policies. Each either switches to
      `--profile` or has its expected output updated. The PR description says
      what changes for whom.
- [ ] REQ updates in [behavior-policies.md](../design/behavior-policies.md)
      where they say "the dialect selects".
- [ ] Decisions in the description: ADR-0075 decisions 1, 4 and 5.

### PR 5: core — base sets replace the four library flags

Depends on decision 2. Under (a):

- [ ] Add a `codesys` base set, and a `twincat` base set that for now equals
      it (Edition 2, every name kept, not extensible). Each has its
      `references`.
- [ ] Each profile selects its base set from the design's table. `rusty`
      selects `iec61131-3-ed2`.
- [ ] Remove `allow_extensible_concat`, `allow_extensible_compare`,
      `allow_int_counter_names` and `allow_atan2`. Edition and extensibility
      now come only from the base set.
- [ ] Establish the facts:
  - `--dialect iec61131-3-ed3` alone no longer gives `ATAN2` or `CTU_INT`
    (use `--profile`);
  - `--allow-atan2` and the other three are rejected as unknown options;
  - list the tests and docs that relied on either.
- [ ] Restate REQ-CB-analyzer-056, REQ-KF-analyzer-012, the REQ-CW and the
      REQ-AT requirements in terms of the base set, and update their tests.
- [ ] REQ-BSD-parser-001, analyzer-004 and analyzer-005.
- [ ] `parser`, `mcp` and `playground` list the design doc in `build.rs`.
- [ ] Docs:
  - remove the four flags from `allow-flags.rst`;
  - `concat.rst`, `atan2.rst`, the counter pages, `extensible-comparison.rst`
    and `P4018.rst` say "base set".

### PR 6: core — library definitions, without a bundled one

- [ ] `library_definition.rs`:
  - parse the format (design, *Format*). Fix the spelling of each operation's
    name and parameters here;
  - check each entry against its operation (REQ-BSD-analyzer-008); a failure
    is P9998 naming the entry;
  - turn an entry into a `FunctionSignature` or a standard block, with the
    vendor's names and the table's `BuiltinFunction` or
    `StandardFunctionBlock`.
- [ ] The `operand` mapping in call binding (REQ-BSD-analyzer-010).
- [ ] Conversion at declared types (REQ-BSD-codegen-001):
  - establish first whether an argument passed to a `STRING(255)` parameter of
    a function already truncates through `xform_insert_implicit_conversions`;
  - add only what is missing, including the result's conversion.
- [ ] P9004 `StandardFunctionNotImplemented` in `problem-codes.csv`, with
      `P9004.rst` (REQ-BSD-analyzer-011).
- [ ] Activation:
  - `LibraryRegistry` takes the definitions' names from `project`, so that a
    reference to one resolves;
  - `project` splits activated names into ST libraries and definitions, and
    passes the definitions to `analyze_with_library_files`;
  - the prefix (REQ-BSD-analyzer-017);
  - additivity, P4016 and P4015 (REQ-BSD-analyzer-016).
- [ ] Tests use a fixture definition embedded under `#[cfg(test)]`. No bundled
      definition exists yet, so no program's result changes.

### PR 7: core — the `Tc2_Standard` definition (needs PR 1, fact 2)

- [ ] `resources/definitions/Tc2_Standard.toml` from `tc2-standard.md`, with
      its `references`.
- [ ] REQ-BSD-analyzer-009, 012, 013 and 015, and REQ-BSD-sources-002.
      REQ-BSD-codegen-002 and 003.
- [ ] REQ-BSD-analyzer-014 only if fact 1 is established. Otherwise raise it
      before merging.
- [ ] Establish the facts. Under the profiles whose base set still keeps
      `LEN` and `TON`, a project that references `Tc2_Standard` goes from
      P6011 to duplicates (P4016 and P4015). Both fail today. A project that
      uses `--ignore-library Tc2_Standard` is unchanged. Confirm both on
      TcUnit and AstroBROT.
- [ ] `codegen` lists the design doc.
- [ ] Docs:
  - the `tc2-standard.rst` page;
  - `ironplc_definitions.py` checks it in `sphinx-build -W`;
  - the compatibility libraries index says that a library may be a
    definition.

### PR 8: core — the `twincat` base set replaces `Tc2_BuiltIns` (needs PR 1, fact 3, and PR 7)

- [ ] The `twincat` base set's `keep` list and extensibility from
      `twincat-operators.md`. `sources` names the two ST files, moved with
      `git mv`.
- [ ] Load the base set's ST sources as library sources (ADR-0042 rules 2 and
      3), recorded in `LibraryFiles` so diagnostics attribute them.
- [ ] Remove `Tc2_BuiltIns` and `TWINCAT_IMPLICIT_LIBRARIES`. Retire
      REQ-CL-sources-008 in `compatibility-libraries.md`, and update its
      tests.
- [ ] REQ-BSD-analyzer-007, 018 and 020, and REQ-BSD-sources-003, 004 and
      005.
- [ ] Establish the facts:
  - under `--profile twincat`, a program with no `Tc2_Standard` reference
    gets P4017 for `LEN` and the like;
  - under any other profile, a discovered `.plcproj` no longer has
    `BOOL_TO_STRING`;
  - `--library Tc2_BuiltIns` is P6011 (decision 4);
  - list the tests and corpus projects affected.
- [ ] `analyzer` and `sources` list the design doc.
- [ ] Docs:
  - the base sets pages;
  - `tc2-builtins.rst` moves there, with a redirect;
  - the shared note from `docs/includes/` on each standard library page;
  - `P4017.rst`;
  - `ironplcc.rst`, the compatibility libraries index and the TwinCAT how-to
    say "the `twincat` base set".

### Cleanup

- [ ] Issues for what stays deferred:
  - CODESYS (fact 4);
  - shadowing;
  - visibility of a library's own references;
  - the docs overlay;
  - data types in a definition, if fact 2 shows any.
- [ ] Ask whether the design's `status:` changes. Do not add implementation
      tracking to it.
- [ ] Close the tracking issue.
