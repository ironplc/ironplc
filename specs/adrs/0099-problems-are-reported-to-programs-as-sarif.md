# Problems Are Reported to Programs as SARIF

status: accepted
date: 2027-01-01

## Context and Problem Statement

`ironplcc` reports problems as text drawn for a person: each one is several
lines that quote the source and point into it. Continuous integration and
coding agents run `ironplcc` in a terminal and have to parse that text, whose
layout comes from a library and is not promised to stay the same.

[ROADMAP.md](../../ROADMAP.md) promises that the command line is stable from
1.0, so an output format for programs, and the option that selects it, are long
commitments.

`ironplcvm` reports an error as one line of text, which has the same problem on
a smaller scale.

The question this ADR settles: **in what format, by what option and on which
stream do the command line programs report problems to another program?**

## Decision Drivers

* **A standard, not our own** — a format others already read, and that IronPLC
  does not have to define and keep.
* **Nothing lost** — a problem has a code, a message, a position, related
  positions and a documentation page.
* **Size** — an agent pays for every byte it reads.
* **One behavior** — a caller of `ironplcc` and `ironplcvm` handles both the same
  way.
* **Parses without cleaning** — nothing else may be mixed into the output.

## Considered Options

* **A** — SARIF 2.1.0, the OASIS standard JSON format for static analysis.
* **B** — A JSON object of IronPLC's own design for each problem, one per line.
* **C** — One line of text per problem, `file:line:column: error: message`.

## Decision Outcome

Chosen option: **A — SARIF**, because it is the only one that is a standard and
loses nothing, and it is smaller than the text it replaces.

* `ironplcc check` and `compile`, and `ironplcvm run` and `benchmark`, take
  `--error-format`, with the values `text` (the
  default) and `sarif`. The name is the one `rustc` uses, and is distinct from
  `compile --output-format`, which selects what `compile` builds.
* The log goes to standard output, which these commands otherwise leave empty
  when they fail. Verbose logging, and the closing line in which `ironplcc`
  counts the problems, stay on standard error.
* A run with no problems writes nothing, as it does with text.
* Exit codes do not depend on the format.
* `ironplcc echo` and `tokenize` do not take the option: they write their result
  to standard output. For the same reason, `ironplcvm run` refuses it together
  with a `--dump-vars` that writes to standard output.
* The option and the log are in `ironplc-cli-support`, which takes problems as
  plain data. `ironplcvm` must not depend on the compiler's diagnostics, so each
  program converts its own errors.

The project owner chose the format, the name, the stream and that a run with no
problems writes nothing.

### Consequences

* Good, because GitHub code scanning and editors read the output as it is.
* Good, because a program gets the end of a problem as well as its start, and
  can tell a problem with no position from one at line 1.
* Neutral, because GitHub code scanning shows only results that have a
  location. A problem about no file is in the log but not shown there, nor is
  any error of `ironplcvm`, which does not say which source line raised it.
* Bad, because a caller has to treat empty output as "no problems", and a CI
  step that uploads the log has no log to upload after a clean run.
* Bad, because SARIF is nested deeper than a format of our own would be.

### Confirmation

`compiler/ironplc-cli/tests/error_format.rs` and the conformance tests of
`REQ-VC-vm-cli-018` to `REQ-VC-vm-cli-020` validate the output of the real
programs against the schema OASIS publishes, and check the streams and the exit
codes.

## Pros and Cons of the Options

Sizes are for [TcUnit](https://github.com/tcunit/tcunit) 1.3.1, for which
`ironplcc check --profile twincat` reports 467 problems in 258 KB of text
without color.

### A — SARIF

* Good, because it is a published standard with a schema to test against. GCC
  removed its own JSON format in version 16 in favor of SARIF.
* Good, because every part of a problem has a place defined for it.
* Good, because it took 193 KB with absolute paths, less than the text.

### B — JSON of our own

* Good, because it is the smallest JSON, at 126 KB with paths relative to the
  project.
* Bad, because IronPLC would define, document and keep it, and no existing tool
  would read it.

### C — One line of text per problem

* Good, because it is the smallest, at 77 KB, and many editors recognize it.
* Bad, because it has no place for related positions, the end of a problem or
  its documentation page, and a message may itself contain a line break.

## More Information

* [SARIF 2.1.0](https://docs.oasis-open.org/sarif/sarif/v2.1.0/sarif-v2.1.0.html)
* [GCC 16 changes](https://gcc.gnu.org/gcc-16/changes.html)
* [SARIF support for GitHub code scanning](https://docs.github.com/en/code-security/reference/code-scanning/sarif-files/sarif-support)
