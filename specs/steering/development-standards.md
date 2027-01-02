# IronPLC Development Standards

This steering file defines the core development standards and patterns for the IronPLC project, a Rust-based PLC compiler implementing the IEC 61131-3 standard.

> **Note**: This file is the only description of the [Development Process](#development-process). `CLAUDE.md`, `CURSOR.md`, `CONTRIBUTING.md` and the tool pointer files link here instead of restating it. For environment setup, see [CONTRIBUTING.md](../../CONTRIBUTING.md).

## Project Structure

IronPLC consists of four primary components:

1. **Compiler** (`compiler/`) - The core Rust compiler with multiple crates
2. **VS Code Extension** (`integrations/vscode/`) - Language server and IDE integration
3. **Documentation Website** (`docs/`) - Sphinx-based documentation
4. **Interactive Playground** (`playground/` frontend, `compiler/playground/` WASM crate) - Browser-based IEC 61131-3 editor and runner at playground.ironplc.com, embedded in documentation pages via custom Sphinx directives

**Critical**: The build will fail if the compiler, VS Code extension, and documentation website get out of sync. Always ensure version numbers, problem codes, and language features are synchronized across those three components.

## Component-Specific Standards

This file holds the cross-component process and conventions that apply to *all*
work. Standards specific to one component live in their own steering files, which
load only when you touch that component's files:

- **[compiler-standards.md](compiler-standards.md)** — Rust coding standards for `compiler/**` (module structure, testing, error handling, performance, `unsafe`)
- **[doc-standards.md](doc-standards.md)** — documentation website standards for `docs/**` (quadrants, writing style, RST roles)
- **[extension-standards.md](extension-standards.md)** — VS Code extension standards for `integrations/vscode/**`

## Specs Directory Structure

The `specs/` directory contains internal technical documentation organized into four folders:

### `specs/adrs/` — Architecture Decision Records

Trade-off analyses that capture **why** a particular approach was chosen over alternatives. ADRs are numbered (`0000-topic.md`). **A decision, once made, is never rewritten** — a changed mind is a new ADR that supersedes the old one, so the history of the project's thinking stays readable.

That immutability covers the *decision*. It does not cover the *record* of it: a title that names the losing option, a status that never advanced past `proposed`, or a section describing a rejected option as though it had been built are all defects in the record, and leaving them in place is how an ADR comes to mislead the reader it exists to inform.

#### Status

Every ADR carries front matter — `status:` and `date:` — directly under the H1:

```markdown
# Short Title Naming the Chosen Option

status: accepted
date: 2026-08-31
```

| Status | Meaning |
|---|---|
| `proposed` | The decision is recorded but the work has not landed. |
| `accepted` | The decision is in force and the code implements it. |
| `rejected` | The decision was written up and then not taken. |
| `superseded by ADR-NNNN` | A later ADR decided otherwise. Add `supersedes: ADR-NNNN` to the front matter of the ADR doing the superseding. |

An in-place correction adds an `amended:` line recording when and why, so a reader can tell the original text from the fix:

```markdown
status: accepted
date: 2026-03-15
amended: 2026-08-31 (title named the rejected option)
```

**The pull request that lands the work flips `proposed` to `accepted`.** It is part of the change, like updating the design document — not follow-up hygiene. An ADR whose work has shipped but still reads `proposed` tells a reader the decision is speculative when the compiler already enforces it.

An ADR may stay `proposed` indefinitely and that is not a defect, as long as it is *true* — the decision is made, the work is not done. Where a Confirmation criterion was never wired up, record what actually landed and what did not; do not flip the status to make the ADR look finished.

#### Amending an ADR

| Situation | What to do |
|---|---|
| The title, filename, status, or a cross-reference misrepresents the decision | Correct it in place; add an `amended:` line. |
| A section describes a rejected option as if it had been adopted | Move it under that option in *Pros and Cons* and put it in the conditional voice; add an `amended:` line. |
| What was decided has changed | Write a new ADR and mark the old one `superseded by ADR-NNNN`. Never edit the original outcome. |
| A motivating premise in *Context* has since become false | Append a dated postscript under *More Information* saying what changed and whether the decision still holds. Leave the original *Context* as written — it is the record of what was known at the time. |

### `specs/design/` — Design Documents

Specifications that describe **what** to build: architecture, formats, interfaces, algorithms, data structures, and component interactions. A design document answers "what does this system look like?" without prescribing the step-by-step work to get there.

#### Status

A design document may carry front matter — `status:` and `date:` — directly under the H1, in the same shape the `specs/adrs/` section above defines for ADRs:

```markdown
# Design: Bytecode Peephole Optimizer

status: implemented
date: 2026-09-26
```

| Status | Meaning |
|---|---|
| `proposed` | Written up, not yet agreed. A reader should expect it to change. |
| `approved` | Agreed as the design to build, but the code does not implement it yet. |
| `partially implemented` | Some of it is built. The document says which parts, per section. |
| `implemented` | The code implements it, and the document describes what the compiler actually does. |

The distinction that earns the field is **`approved` versus `implemented`**: both read as settled, but only one is a description of the current compiler. Without it, a reader cannot tell a specification of intent from a specification of fact, and the two call for opposite responses when the code disagrees — fix the code, or fix the document.

Unlike an ADR, a design document is a *description* rather than a decision, so it is rewritten in place as the design changes and needs no superseding chain. Advance the status in the pull request that earns it, the way an ADR's `proposed` flips to `accepted` — a document whose work has shipped but still reads `approved` misdirects the next reader who finds a divergence.

**The field is optional, and most documents do not carry it yet.** Add it when you touch a document and can say truthfully which state it is in; do not infer a status from a distance. `cd specs && just` checks the value of a `status:` line that *is* present, and does not require one.

### `specs/plans/` — Implementation Plans

Work breakdowns that describe **how** to implement: phased task lists, specific code changes, file modifications, and verification steps. A plan document answers "what steps do I follow to build this?" Plans reference the design they implement.

**A plan is optional, and never reaches `main`.** Write one when it helps to agree the approach before writing the code; the [Development Process](#development-process) does not require it. No PR that merges contains a plan file.

Plans are the one document type in `specs/` that is not durable. Anything worth keeping — a decision, a constraint, a piece of rationale — must land somewhere durable in a prefactor or core change pull request: `specs/adrs/`, `specs/design/`, or a code doc comment where the reasoning is local to the code (see [Choosing the Right Location](#choosing-the-right-location)).

**Never cite a plan from anywhere else.** Code comments, workflows, the `justfile`, design documents and ADRs must cite an ADR or a design document, never `specs/plans/`. A plan never reaches `main`, so a reference to one dangles. `cd specs && just` enforces this and runs in CI.

### `specs/steering/` — AI Steering Files

Guidance for AI assistants working with the codebase (conventions, patterns, workflows). See [steering-file-guidelines.md](./steering-file-guidelines.md).

### Choosing the Right Location

| Question | Location |
|----------|----------|
| Why did we choose approach X over Y? | `specs/adrs/` |
| What should the container format look like? | `specs/design/` |
| Why is *this function* written this way? | a doc comment on it |
| What are the steps to implement the container format? | `specs/plans/` (optional, never merged) |
| How should AI assistants name tests? | `specs/steering/` |

**A decision may live in a code comment.** Rationale whose reader is the next
person editing that function or file belongs next to the code, not in `specs/`
— a deliberate divergence from the obvious implementation, why a branch exists,
why a simpler shape was not used. Moving it to a design document makes it worse:
further from the code it constrains, and easier to leave behind when the code
moves.

Reserve `specs/` for what a code comment cannot hold: a decision that constrains
a subsystem, spans crates, or picks between alternatives someone will re-litigate.

**Important**: Plan and design documents must **never** be placed in `docs/`. The `docs/` directory is exclusively for the public Sphinx documentation website. All internal technical documents (plans, designs, ADRs, steering files) belong in `specs/`.

### Design Requirement

Compiler design documents in `specs/design/` **must** include **requirement IDs** for every testable claim. Every ID carries a **mandatory crate slug** naming the crate that owns its conformance test — `**REQ-<AREA>-<crate-slug>-<NNN>**`:

```markdown
**REQ-CF-container-001** The file header is exactly 256 bytes.
```

For tables, add a Requirement column as the first column:

```markdown
| Requirement | Offset | Field | Type | Description |
|-------------|--------|-------|------|-------------|
| **REQ-CF-container-002** | 0 | magic | u32 | `0x49504C43` ("IPLC" in ASCII) |
```

Rules:
- At most one requirement per line
- ID-first: `**REQ-<AREA>-<crate-slug>-<NNN>**` followed by the testable claim
  - `<AREA>` is an uppercase code grouping requirements by design section (`CF`, `EN`, …)
  - `<crate-slug>` is the lowercase owning-crate slug (`CARGO_PKG_NAME` minus `ironplc-`; may contain hyphens, e.g. `vm-cli`)
- The unslugged form (`**REQ-CF-001**`) is **not** valid; a listed doc containing one panics the build
- One design doc may distribute requirements across several crates by giving each requirement the owning crate's slug (e.g. `REQ-EN-codegen-001` and `REQ-EN-container-061` in the same doc)
- IDs use three-digit zero-padded numbers grouped by section with gaps for future additions
- IDs are never reused; gaps are allowed
- The bold marker is the requirement's definition, so an ID has exactly one. Cite a requirement anywhere else, a traceability table included, as the ID without the bold. A second bold marker panics the build of a crate that lists the document, and `cd specs && just` fails on one in any design document

Each requirement **must** have a corresponding conformance test annotated with `#[spec_test(REQ_<AREA>_<crate_slug>_NNN)]` in the owning crate. The build system enforces this bidirectionally: removing a requirement from the spec causes a compile error; adding a requirement without a test causes that crate's completeness meta-test to fail.

The completeness half is weaker than it reads. A requirement counts as tested when its marker appears anywhere in the crate, so an empty or `#[ignore]`d body satisfies it without asserting anything. Write a real assertion; a marker on an empty test is worse than no marker, because it reports the requirement as covered.

**Fix divergence opportunistically.** When a design document and the code disagree, reconcile that section as part of whatever work brought you there, rather than scheduling an audit of everything. `/project:reconcile-spec` does one section at a time.

See [Spec Conformance Testing](../design/spec-conformance-testing.md) for the full enforcement mechanism, and [ADR-0043](../adrs/0043-spec-conformance-tests-over-a-workflow-framework.md) for why this mechanism rather than a spec-driven-development framework.

## Development Process

**A non-trivial change is prefactor PRs, then core change PRs, in that order.** Each is a separate PR; never combine them, not even as separate commits. People and AI assistants follow the same process, and a person reviews every PR.

**A person makes the decisions that need human judgement.** An AI assistant puts each one to a person and waits for the answer; it never settles one by assuming. [Decisions a Person Makes](#decisions-a-person-makes) says which they are.

Never commit or push directly to `main`. Before opening any PR, run `cd compiler && just` and fix what fails; [common-tasks.md](common-tasks.md#critical-pre-pr-requirements) lists the checks for other components. The clippy-suppression rule lives in [compiler-standards.md](compiler-standards.md#code-quality).

### Required Steps

**1. Get the decisions made — before writing the code that depends on them.**

- Read the code you will change, and the ADRs, design documents and glossary entries that cover it. A question they answer is [settled](#settled-questions).
- Put each open [decision](#decisions-a-person-makes) to a person, and wait for the answer.
- If the change needs more than one core change PR, open an issue listing them. The issue stays open until they all land.

**2. Prefactor PRs — one per prefactor, branched from `main`.**

- Behaviour-preserving changes only (see [Prefactoring](#prefactoring)).

**3. Core change PRs — branched from `main`.**

- List the decisions the change rests on in the description (see [Recording the answer](#recording-the-answer)).
- A core change PR may be stacked on its unmerged prefactor PR. Base the branch on the prefactor branch, open the PR against it, and name the prefactor PR in the description. Once the prefactor merges, rebase onto `main` and retarget the PR. This is the only stacking allowed.

**4. Cleanup.**

- Open an issue for anything that was intended but not delivered.
- Close the tracking issue if there is one.

**Session limited to one branch?** Deliver the next PR in the sequence, stop, and say what comes next.

**Mechanical changes** — typo fixes, formatting, dependency bumps, single-line bug fixes, or documentation-only edits — go in a single PR.

### Decisions a Person Makes

Some choices are not engineering questions that reading the code can answer. They are choices about what IronPLC promises its users, and a person makes them:

- **Compatibility with what exists today.** Whether a change may alter what an existing program gets — accepted or rejected, which problem code, what it computes — or what existing CLI flags, `.iplc` containers or output do; and if not, whether to keep the old behaviour with a deprecation period, an alias, a fallback or a shim. Don't add compatibility machinery nobody asked for, and don't narrow or abandon a change to protect behaviour nobody said to protect.
- **Departing from a recorded decision.** Whether an ADR, a design document or the glossary is wrong for the case in hand. Raise the conflict; never resolve it by working around the decision in code.
- **A new decision of ADR weight.** A choice that constrains a subsystem, spans crates, or picks between alternatives someone will re-litigate (see [Choosing the Right Location](#choosing-the-right-location)).

Everything else — names, module layout, test structure, which prefactor to make — the standards decide, and the reviewer checks it in the PR. Don't ask about it.

#### Establish the facts

"Does this break existing behaviour?" is a question of fact, not of judgement. Establish the answer; don't assume it either way. Run the tests, compile the examples, and trace which programs reach the changed code. Then say concretely what changes for whom — "programs that do X now report P#### instead of compiling" — or that nothing does, and how you know. A person decides whether the change is acceptable, and needs the facts to do it.

#### Settled questions

Don't ask what a person has already decided; follow the recorded answer. The ones that come up most:

- **IronPLC is not a dialect** ([ADR-0036](../adrs/0036-no-ironplc-dialect.md)). IronPLC accepts the syntax, and gives an operation the behaviour, of a real target — an IEC edition or a real vendor's toolchain — and nothing else.
  - Never make IronPLC accept or do something no real target does: not as a default, a fallback, a leniency or a new flag. If a change seems to need that, the approach is wrong; raise it as a departure from a recorded decision.
  - Where IronPLC's current behaviour matches no real target, it is a defect, not a dialect to preserve. Fixing it is a compatibility decision like any other, but keeping the old behaviour behind a flag, a default or a "legacy" mode is not one of the options.
- **Problem codes keep their meaning across releases** ([problem-code-management.md](problem-code-management.md#version-compatibility)).

#### Putting a decision to a person

Ask the person you are working for, before writing the code that depends on the answer. For each decision give the question in one sentence, the options and what each changes for users, and your recommendation with its reason. Then wait: work that does not depend on the answer can continue, but don't build on your recommendation while the question is open.

**No one to ask?** When running unattended — started from an issue, a review comment or a schedule — don't guess. Deliver only the work that does not depend on the answer, open the PR as a draft with the questions at the top of its description, and stop. The draft still needs a named person responsible for it, who reads the whole change before it is marked ready for review; the limits in [Using AI Agents](../../CONTRIBUTING.md#using-ai-agents) apply.

#### Recording the answer

A PR that rests on one of these decisions lists it under **Decisions** in its description: the question, the answer, and who answered. A person contributing directly answers for themselves; listing the decision lets the reviewer weigh it before the code. A reviewer treats a decision in the diff that is not on the list as not yet made.

A decision worth keeping also lands as an ADR, a `specs/design/` update or a code comment (see [Choosing the Right Location](#choosing-the-right-location)) in the PR that implements it, so the next contributor finds it settled instead of asking again.

### Planning Document

A plan document, when you write one, should include:

- **Goal** — a concise statement of what the change accomplishes
- **Architecture** — brief summary of the technical approach
- **Prefactoring** — the simplifications to make *before* adding the new
  behaviour, or an explicit statement that none is needed and why (see
  [Prefactoring](#prefactoring))
- **Decisions** — each [decision a person makes](#decisions-a-person-makes) that the change raises, with the options and a recommendation
- **Design doc reference** — link to `specs/design/` doc if one exists
- **File map** — which files will be created or modified
- **Tasks** — ordered steps with checkboxes (`- [ ]`) for tracking progress, grouped by the prefactor or core change PR that delivers them

Name plan files with a date prefix: `YYYY-MM-DD-short-description.md` (e.g., `2026-04-01-planning-requirement.md`).

### Prefactoring

**Prefactoring** is refactoring done *before* new behaviour is added: reshape the
existing code so the new behaviour drops in, then add it. It is the opposite
order from the more familiar "make it work, then clean it up" — and it is the
order this project uses.

Every change **must** start by looking for related prefactoring opportunities to
prevent complexity creep and avoid the need for premature abstractions.

#### Signals that a change needs prefactoring

Look for these while reading the code you are about to modify. Any one of them
means stop and reshape first:

- The new behaviour needs a new `match` arm or `if` in **more than one place** —
  the distinction wants to be a type or a data table, not repeated branching
- You would copy an existing function and change a few lines of it
- The new tests would duplicate an existing test's setup wholesale, or you would
  need a combinatorial matrix of tests to cover how the new flag interacts with
  the existing ones
- The module would cross the 1000-line limit (see
  [compiler-standards.md](compiler-standards.md#code-organization)) once the change
  lands
- A similar bug could occur rather than being prevented at compile time

#### How to prefactor

1. **Change the shape, not the behaviour.** The existing tests must pass
   unchanged. If they have to be edited to accept the prefactoring — beyond
   mechanical renames — the commit is not behaviour-preserving; split it.
2. **Open a separate PR for the prefactoring.** Separate commits in one PR are
   not enough, because the reviewer still approves both at once. A separate PR
   gives a diff that provably changes nothing, then a smaller feature diff;
   either can be reverted alone. The core change PR may be stacked on it (see
   [Required Steps](#required-steps)).

#### When *not* to prefactor

Prefactoring is a tool for reducing the cost of the change in hand, not a
licence to rewrite:

- **No speculative generality.** Do not build an abstraction for a case nobody
  has asked for. Extract a shared shape when the second or third caller arrives,
  not the first.
- **No unbounded rewrites.** If the reshaping is far larger than the feature,
  make it a change of its own, and land the feature the simple way
  in the meantime — with a note saying so.
- **Not for one-line fixes.** Typos, dependency bumps, and single-line bug fixes
  stay single-line.

### What good looks like

A well-prefactored change shows up as a *smaller* feature diff and *fewer* new
tests than the same feature added on top of the old shape — because there are
fewer distinct paths to cover, not because anything went untested. The coverage
gate (see [common-tasks.md](common-tasks.md#coverage-requirements)) still applies unchanged.

## Code Organization

### Avoid Duplication

**Do not repeat content that has a single source of truth.** This applies to
prose and configuration as much as to code: a fact stated in two places
drifts, and a reader has no way to tell which copy is stale.

In Rust, factor shared behaviour into a function, trait, or shared crate
rather than copying it between crates.

In the documentation website, the mechanisms for sharing are, in order of
preference:

1. **`.. include::` a file in `docs/includes/`** for a paragraph or admonition
   that appears verbatim on more than one page. Reach for this as soon as the
   second copy appears — most of the duplication found in `docs/` was text
   that already had an include, added after the copies.
2. **A substitution** (`.. |name| replace::`) when the shared text varies by a
   word or two between pages, such as a flag name or a keyboard shortcut.
3. **A cross-reference** (`:doc:`, `:ref:`) when the reader should be sent to
   the authoritative page instead of being shown the text again.

Duplication that is acceptable, and should be left alone:

- **Generated content.** Problem summaries come from the compiler via
  `problem-summary`; the compiler is the source of truth.
- **Parallel reference pages.** Sibling entries such as `CTU`/`CTD` or
  `TON`/`TOF` describe symmetric behaviour in symmetric sentences. Each page
  must stand alone for a reader who arrives from search.
- **Worked examples repeated across quadrants.** The same program may appear
  in an explanation and in a reference page; the reader of either should not
  have to navigate away to see it.

`cd docs && just duplicates` checks this. See
[docs/CONTRIBUTING.md](../../docs/CONTRIBUTING.md) for what the check can and
cannot currently see.

## Steering Files for AI Assistants

IronPLC uses **steering files** to guide AI assistants in working with the codebase. These files follow a specific two-file pattern:

- **Pointer files** in `.kiro/steering/` - Lightweight references loaded automatically by Kiro
- **Detailed docs** in `specs/steering/` - Complete guidance that works with any AI system

### Creating and Maintaining Steering Files

When creating or updating steering files:

1. **Use the two-file pattern** - Create detailed doc in `specs/steering/`, pointer in `.kiro/steering/`
2. **Keep pointers minimal** - 3-5 lines with a reference to the detailed doc
3. **Make detailed docs self-contained** - Should work when copied to any AI system
4. **Update CLAUDE.md** - Add references to new steering files
5. **Choose appropriate inclusion** - `always`, `fileMatch`, or `manual`

For complete guidance on steering files, see [steering-file-guidelines.md](./steering-file-guidelines.md).

## Build System Integration

IronPLC uses `just` as its command runner. The full command reference — per
component, coverage, packaging, and troubleshooting — lives in
[common-tasks.md](common-tasks.md). Do not restate it here.

### Version Management
**Version numbers are generated and incremented automatically** — never edit them
manually (see [common-tasks.md](common-tasks.md#version-management)).

### Synchronization Checks
The build system enforces synchronization between components:
- Version numbers must match across all components
- Problem codes must be documented
- Examples in docs must have corresponding tests

### Cross-Platform Support
The compiler, extension, and playground all target Windows, macOS, and Linux.
Component-specific cross-platform guidance (e.g. the compiler's `just` recipes)
lives in the relevant [component standards file](#component-specific-standards).
