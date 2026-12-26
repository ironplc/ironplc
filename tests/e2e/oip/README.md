# Open Industry Project end-to-end test

This fixture backs the `oip-e2e` test, which checks that the controller module
`ironplcc compile --output-format oip` writes still works with the
[Open Industry Project](https://github.com/Open-Industry-Project/Open-Industry-Project)
(OIP). It protects one use: an existing Structured Text project, tested against
an OIP scene and its project tests in CI, with no licence needed.

The module is described in
[specs/design/oip-controller-module.md](../../../specs/design/oip-controller-module.md).
OIP's side is its controller module interface, version 1, in
`docs/controller-module.md` of the OIP repository, and its project tests in
`docs/project-tests.md`.

## The fixture

| File | What it is |
|------|------------|
| `main.st` | The program: a belt that runs until the eye has been blocked for one second. `Scans` counts its scans. |
| `project/project.json`, `project/scene.json` | A minimal OIP project with an empty scene. It holds no program of its own, so a tag only changes when the IronPLC module runs. |
| `project/tests/belt-stops.test.json` | The project test that must pass: it blocks the eye at 1 s and checks the belt still runs at 1.5 s and has stopped at 2.5 s, and that the 10 ms task ran 200 to 300 times by then. |
| `project/must-fail/wrong-expectation.test.json` | A test that must fail: it expects the belt to run at 2.5 s. It sits outside `tests/`, so OIP does not run it with the project's own tests. |

The files are written from OIP's documented formats, not copied from OIP.

## What the test does

1. Compiles `main.st` with `--output-format oip`, which writes `line.wasm` and
   `line.json`.
2. Fetches OIP at the pinned commit and installs its dependencies with `npm ci`.
3. Runs `npm run check-module -- line.wasm line.json` and requires the report
   that the module conforms to controller module interface 1.
4. Runs `npm run test-project -- project --module line.wasm --manifest line.json`
   and requires the one test to run and pass.
5. Runs the must-fail test the same way and requires exit 1, OIP's code for a
   failed check, so a runner that passes everything is caught. Exit 3, a test
   that could not run, fails the step too.

OIP's tools run in Node, so the test needs no display or browser.

## The pinned OIP version

The pin is `oip_commit` in the root `justfile`, a full commit SHA because a
tag can move. OIP had no release or tag when it was pinned, so there is no name
beside it. Change it in a pull request of its own, after the test passes
against the new commit:

```sh
just oip-e2e-test compiler/target/release/ironplcc <new-commit-sha>
```

OIP's `.nvmrc` names the Node version it needs. The test refuses to run on an
older Node, and `partial_oip_e2e.yaml` installs that version.

## Running it

Against a published release, which installs the compiler the way the other
end-to-end tests do:

```sh
just oip-e2e 0.265.0
```

Against any `ironplcc`, such as one built from source:

```sh
cd compiler && cargo build --release -p ironplc-cli && cd ..
just oip-e2e-test compiler/target/release/ironplcc
```

Either takes a second argument, a full OIP commit SHA, to try another OIP
version without changing the pin. The work happens in `target/oip-e2e`.

In CI this is `partial_oip_e2e.yaml`. It runs as part of `deployment.yaml` and
gates `publish-website`, so a release whose module no longer works with the
pinned OIP cannot be published. OIP's own changes cannot block or change a
release, because the pin only moves in a pull request. Its `workflow_dispatch`
trigger runs it from the Actions tab against any branch, with an optional OIP
commit to try.
