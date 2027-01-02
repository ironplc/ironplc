========
Overview
========

The IronPLC extension brings IEC 61131-3 Structured Text support to your development environment.
It provides real-time feedback as you write code, helping you catch errors before
deployment.

Supported Languages
===================

IEC 61131-3 Structured Text
---------------------------

The primary language supported by IronPLC.

:File Extensions: :file:`.st`, :file:`.iec`

The extension provides:

* Syntax highlighting for keywords, types, comments, strings, and numbers
* Automatic bracket matching for block keywords (``IF``/``END_IF``, ``FUNCTION``/``END_FUNCTION``, etc.)
* Real-time diagnostic analysis

.. figure:: /images/screenshots/syntax-highlighting.png
   :alt: VS Code showing an IEC 61131-3 Structured Text file with syntax highlighting
   :width: 600px

   Structured Text with syntax highlighting in VS Code.

PLCopen XML
-----------

XML format for IEC 61131-3 projects as defined by PLCopen TC6.

The extension detects PLCopen XML files by looking for the PLCopen namespace
in the opening XML tags. It provides XML syntax highlighting with embedded
Structured Text support inside CDATA sections.

TwinCAT
-------

Beckhoff TwinCAT 3 project files containing IEC 61131-3 source code.

:File Extensions: :file:`.TcPOU`, :file:`.TcGVL`, :file:`.TcDUT`, :file:`.TcTTO`

The extension provides XML syntax highlighting with embedded Structured Text
support and real-time diagnostic analysis. A task file (:file:`.TcTTO`) holds
no Structured Text, so it is highlighted as XML.

Commands
========

New Structured Text File
------------------------

Creates a new untitled file with the Structured Text language mode pre-selected.

:Menu Location: :menuselection:`File --> New File... --> Structured Text File`

To use this command:

1. Open the Command Palette (:kbd:`Ctrl+Shift+P` or :kbd:`Cmd+Shift+P`)
2. Type "New Structured Text File"
3. Press Enter

Build Tasks
===========

The extension provides a build task that compiles your project to a bytecode
container (``.iplc``) file. Use :kbd:`Ctrl+Shift+B` to run the build task.
See :doc:`build-tasks` for details.

Bytecode Viewer
===============

Opening an :file:`.iplc` bytecode file displays a human-readable disassembly of
the compiled program, including the file header, constant pool, and function
instructions with color-coded opcodes. See :doc:`bytecode-viewer` for details.

.. figure:: /images/screenshots/bytecode-viewer.png
   :alt: VS Code custom editor showing disassembled IPLC bytecode with color-coded opcodes
   :width: 600px

   The bytecode viewer showing a disassembled :file:`.iplc` file.

Diagnostics
===========

The extension reports diagnostics from the IronPLC compiler in real-time:

* **Errors** (red underline): Code that will not compile
* **Warnings** (yellow underline): Code that may indicate problems

Each diagnostic includes a problem code (e.g., P0001) linking to documentation
that explains the issue and how to resolve it. See :doc:`/reference/compiler/problems/index`
for the complete list.

.. figure:: /images/screenshots/diagnostics-squiggles.png
   :alt: VS Code editor showing red and yellow diagnostic squiggles on invalid Structured Text code
   :width: 600px

   Diagnostics with error squiggles and problem codes.

Open the Problems panel (:kbd:`Ctrl+Shift+M` or :kbd:`⌘+Shift+M`) to see all
diagnostics in a list with their problem codes.

.. figure:: /images/screenshots/diagnostics-problems.png
   :alt: VS Code Problems panel listing IronPLC diagnostic errors with problem codes
   :width: 600px

   The Problems panel showing diagnostics with problem codes.

Run Program
===========

The extension adds a :guilabel:`Run Program` code lens above each ``PROGRAM``
declaration. Click it to compile and execute the program using the IronPLC
runtime.

.. figure:: /images/screenshots/run-program-code-lens.png
   :alt: VS Code editor showing the Run Program code lens above a PROGRAM declaration
   :width: 600px

   The Run Program code lens above a ``PROGRAM`` declaration.

While the program is running, the code lens changes to :guilabel:`Stop` and
:guilabel:`Pause` controls.

.. figure:: /images/screenshots/run-program-running.png
   :alt: VS Code editor showing Stop and Pause code lenses while a program is running
   :width: 600px

   Stop and Pause controls replace Run Program while the program executes.

The :guilabel:`Variables History` view opens in the panel and lists the
program's variables and global variables with their types. Beside each value is
a graph of what the variable held in the last 200 scans, with the newest scan at
the right. The values and graphs update while the program runs, and stay when it
ends. If the program does not compile or stops at a fault, the view shows why at
the top.

.. figure:: /images/screenshots/variables-history.png
   :alt: The Variables History view with a graph beside each variable, and the value of one scan under the mouse
   :width: 600px

   Variables History with graphs of the last 200 scans. The mouse is on the
   graph of ``Level``.

The top also shows how many scans the graphs cover, and how much program time
that is, for example ``200 scans (20 s)``.

Each graph has its own scale, from the lowest to the highest value it shows. A
value that does not change is a line at mid-height, except that a :code:`BOOL`
is always at the bottom for ``FALSE`` and at the top for ``TRUE``. A graph of a
:code:`STRING` steps whenever the text changes. Structures, arrays, and function
block instances have no graph. A screen reader reads a description of each graph,
such as ``10 changes in 200 scans, from FALSE to TRUE, last changed 3 scans ago``.

Point at a graph to see the number of the scan, its program time, and the value
in that scan. A dot after the end of a line is a value from a scan that did not
complete, such as the scan that stopped at a fault.

The view appears once a program has run. It also shows the program that you
debug: see :ref:`debugging-variables-history`. If you close the panel, run
:guilabel:`IronPLC: Show Variables History` from the Command Palette to bring
it back.

Debugging
=========

The extension debugs Structured Text programs. Set a breakpoint in the gutter
and press :kbd:`F5` to pause the program on that line, step through it, and
inspect variables by name and type.

:guilabel:`Run Program` and debugging answer different questions.
:guilabel:`Run Program` executes the program and shows you what it produced.
The debugger stops the program mid-scan and shows you what it is doing.

.. include:: /includes/debugging-in-development.rst

See :doc:`debugging` for the launch configuration, the supported debug
actions, and the current limits.
