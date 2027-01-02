# Contributing

Contributions are very welcome, and many of the useful ones need no code. You
don't need to know Rust, or the whole IEC 61131-3 standard, to help.

## Ways to Help

**Without writing code:**

* **Report a wrong or surprising result.** If a program gives a result you
  didn't expect, [open a bug report](https://github.com/ironplc/ironplc/issues/new?template=bug_report.md)
  with the smallest program that shows it. Say what you expected, and what
  another PLC platform does if you know.
* **Report a compatibility gap.** If a program should compile in IronPLC but
  doesn't, [open a compatibility gap](https://github.com/ironplc/ironplc/issues/new?template=compatibility_gap.md).
  Only include code that you wrote.
* **Tell us how you use IronPLC.** If you build on it, teach with it or are
  trying it out, [get in touch](https://github.com/ironplc/ironplc/issues/new?template=contact_request.md).
  What works and what gets in your way are both useful to hear.

**With a pull request:** fix a bug, improve the documentation, or add something
that IronPLC is missing. The [open issues](https://github.com/ironplc/ironplc/issues)
and the [roadmap](ROADMAP.md) show what is wanted. Comment on an issue before
you start on it, so that two people don't do the same work.

The [Code of Conduct](CODE_OF_CONDUCT.md) applies everywhere in the project.

## Set Up Your Environment

Install:

* Git
* Docker
* Visual Studio Code with the Dev Containers extension

The container has the other tools you need. Working directly on your own machine
is possible, but you install those tools yourself.

1. Clone this repository.
1. Open the folder in Visual Studio Code, and accept the prompt to reopen it in
   the Dev Container.
1. After the container loads, check that everything builds. In the Visual Studio
   Code terminal, run:

   ```sh
   just devenv-smoke
   ```

   The environment works if the output ends with `SMOKE PASSED`.

Then follow the guide for the part you want to change:

* the [compiler](compiler/CONTRIBUTING.md)
* the [Visual Studio Code extension](integrations/vscode/CONTRIBUTING.md)
* the [documentation website](docs/CONTRIBUTING.md)
* the [interactive playground](playground/CONTRIBUTING.md)

## Open a Pull Request

Review takes time, and `main` moves quickly. These habits make it more likely
that your work merges as you wrote it:

* **Keep it small.** Put one fix or one idea in each pull request. A small one is
  easier to review and less likely to run into conflicts.
* **Open an issue before a large change.** Agree on the approach before you put
  the time in.
* **Follow the [Development Process](specs/steering/development-standards.md#development-process).**
  It says how to split a larger change, which decisions to raise first, and what
  to run before you open a pull request. [Common Tasks](specs/steering/common-tasks.md)
  lists the commands.

The detailed coding standards are in [`specs/steering/`](specs/steering/). You
don't need to read them all: each component guide says what applies to it.

**Expect a license check.** A check from [cla-assistant.io](https://cla-assistant.io/ironplc/ironplc)
runs on each pull request. If you haven't signed the project's contributor
license agreement, it asks you to read and sign it.

## Using AI Agents

You may use AI agents to work on IronPLC, including to write code. An agent
doesn't replace the person behind the contribution, so these limits apply:

* **A named person is responsible for every pull request.** Before you ask for
  review, read the whole change and make sure you can explain it. Answer review
  comments yourself; don't pass them to an agent and post its replies.
* **Say that you used an agent.** A line in the pull request description is
  enough.
* **An agent may use its own account** if the pull request description names the
  person responsible for it.
* **Have at most three pull requests open at once.** Yours and your agent's count
  together.
* **Don't leave an agent to open issues or pull requests in bulk.** Check each
  one yourself, and check that a reported problem is real.
* **Start with an issue for anything large**, and for anything that needs one of
  the [decisions a person makes](specs/steering/development-standards.md#decisions-a-person-makes).
  Wait until the maintainer agrees to the approach before an agent writes the
  code.
* **Only a person merges.**

Agents follow the same [Development Process](specs/steering/development-standards.md#development-process)
as people. It also says what an agent does when there is no one to ask.

These limits don't apply to the project's own automation: Dependabot, the CI
systems and the GitHub Actions in this repository.
