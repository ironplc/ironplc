# Contributing

This contributing guide tells you how to develop changes to the
IronPLC Visual Studio Code Extension.

## Prerequisites

You will need Git, Node.js, NPM and Visual Studio Code. Install those using
your preferred source.

You will also need `ironplcc`. Install from your preferred source (in a later
step, you will to a custom-build version).

## Developing

1. Open the directory containing this file in Visual Studio Code
1. Run `just setup` to install dependencies (or `npm install`)
1. Run `just compile` to build the extension (or `npm run compile`)
1. Load the extension in a new Visual Studio Code by pressing `F5`. A new
   window opens labeled **[Extension Development Host]** with the running
   extension.
1. Make changes as desired.
1. Reload the extension by pressing `Ctrl+R` or `Cmd+R` on Mac. After a change in
   `src/webview`, run `just compile` first: `F5` does not build those files.

Before opening a PR that touches this component, run `just ci` (see below)
and make sure it passes.

## Use Custom IronPLC

You will frequently need to make changes to both this Visual Studio Code
Extension and IronPLC.

1. Build a local version of `ironplcc`.
1. In the **[Extension Development Host]** window, select **File » Preferences » Settings**.
1. In the **Settings** document, search for **ironplc**.
1. Set the value of **Ironplc: Path** to the directory containing `ironplcc`.

## Run Tests and Checks

The extension has several recipes; run the right one for what you changed:

* `just test-unit` - unit tests (with coverage enforcement)
* `just test-grammar` - grammar snapshot tests for syntax highlighting
* `just test-page` - tests of the webview pages, in Chromium
* `just test` - functional/integration tests (uses Xvfb on Linux)
* `just check-invariants` - verifies that declared capabilities have test coverage
* `just lint` - lint checks
* `just ci` - full pipeline: compile + check-invariants + lint + test-grammar + test-unit + test-page + test. **Run this before opening a PR.**

After intentional grammar changes, run `just update-grammar-snapshots` to
refresh the snapshot files.

### Alternative: Debug Tests in VS Code

1. Open the debug viewlet (`Ctrl+Shift+D` or `Cmd+Shift+D` on Mac) and from the launch configuration dropdown pick **Extension Tests**.
1. Press `F5` to run the tests in a new window with your extension loaded.
