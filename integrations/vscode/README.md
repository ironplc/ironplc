# IronPLC

> **Note:** This extension is published under two different names because
> the two registries are separate namespaces:
>
> - [Visual Studio Marketplace](https://marketplace.visualstudio.com/items?itemName=ironplc.ironplc-vscode)
>   — listed as **IronPLC IDE** (extension ID `ironplc.ironplc-vscode`)
> - [Open VSX](https://open-vsx.org/extension/ironplc/ironplc) — listed as
>   **IronPLC** (extension ID `ironplc.ironplc`), used by Cursor, Kiro,
>   Devin (formerly Windsurf), and VSCodium
> - [Direct VSIX from GitHub Releases](https://github.com/ironplc/ironplc/releases/latest)
>
> Both listings are the same extension. In Cursor, IronPLC works in the
> Cursor IDE interface; it is not available in Cursor's newer agent-first
> interface.

IronPLC provides IEC 61131-3 Structured Text language support for VS Code.
Get real-time error checking, syntax highlighting, and build tools for PLC
programs — no proprietary IDE required.

IronPLC is built to work with the code you already have. Open a TwinCAT
project, or name the `twincat`, `codesys`, `rusty` or strict IEC 61131-3 profile
in the project's `ironplc.toml`, and IronPLC follows that platform's syntax, standard functions,
and behavior where they differ. You can check and run that code on Windows, macOS, or
Linux, with no vendor license or PLC required. Coverage is growing; see
[what a profile covers](https://www.ironplc.com/explanation/why-profiles.html).

![](images/quickstart-animation.png)

## Quick Start

1. [Install the IronPLC compiler and extension](https://www.ironplc.com/quickstart/installation.html)
2. Open or create a `.st` file and start coding

See the [quick start tutorial](https://www.ironplc.com/quickstart/index.html)
to write your first PLC program.

## Capabilities

* [**Platform profiles**](https://www.ironplc.com/explanation/why-profiles.html) — check and run code written for TwinCAT, CODESYS, or RuSTy using that platform's rules
* [**Real-time diagnostics**](https://www.ironplc.com/reference/editor/overview.html) — syntax and semantic errors reported as you type
* [**Syntax highlighting**](https://www.ironplc.com/reference/compiler/source-formats/index.html) — Structured Text and PLCopen XML files
* [**Build and run**](https://www.ironplc.com/reference/editor/build-tasks.html) — compile and execute programs from the editor
* [**Variables History**](https://www.ironplc.com/reference/editor/overview.html) — see the value and a graph of each variable while a program runs
* [**Bytecode viewer**](https://www.ironplc.com/reference/editor/bytecode-viewer.html) — inspect compiled programs

Works with Structured Text (`.st`, `.iec`) and PLCopen XML files,
including the PLCopen XML-based `.TcPOU`, `.TcGVL`, and `.TcDUT` formats
and TwinCAT task files (`.TcTTO`).

## Learn More

* [Documentation](https://www.ironplc.com)
* [Playground](https://playground.ironplc.com)
* [Troubleshooting](https://www.ironplc.com/how-to-guides/troubleshoot-editor.html)
* [Source](https://github.com/ironplc/ironplc)

## Trademarks

IronPLC is an independent open-source project. It is not affiliated with,
endorsed by, or sponsored by any third party. TwinCAT is a trademark of
Beckhoff Automation GmbH & Co. KG. CODESYS is a trademark of CODESYS GmbH.
PLCopen is a trademark of PLCopen. All other trademarks are the property
of their respective owners. References to these names in this extension
are descriptive only — they indicate file formats and compatibility modes
that the extension can read.
