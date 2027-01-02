===========
ironplcvmd
===========

.. include:: /includes/debugging-in-development.rst

Name
====

ironplcvmd --- IronPLC debug server

Synopsis
========

| :program:`ironplcvmd`

Description
===========

:program:`ironplcvmd` is the IronPLC debug server. It speaks the
`Debug Adapter Protocol <https://microsoft.github.io/debug-adapter-protocol/>`_
(DAP) on standard input and output, so any DAP-capable editor can debug an
IEC 61131-3 program with it.

The server takes no command-line arguments. The program to debug arrives in
the DAP ``launch`` request as a path to a compiled bytecode container
(``.iplc``) file.

:program:`ironplcvmd` installs alongside :program:`ironplcc` and
:program:`ironplcvm`. Most developers never run it directly --- the
:doc:`extension </reference/editor/debugging>` starts it for you.

The server embeds the same virtual machine as
:doc:`ironplcvm <ironplcvm>`, so a program computes the same results under the
debugger as it does in production, with one difference: the debugger stops
it.

Launch Arguments
================

The ``launch`` request accepts these arguments:

.. list-table::
   :header-rows: 1
   :widths: 20 15 65

   * - Argument
     - Type
     - Description
   * - ``program``
     - string
     - **Required.** Path to a compiled ``.iplc`` container. The server does
       not compile source files.
   * - ``stopOnEntry``
     - boolean
     - Pause before the first scan cycle begins. Defaults to ``false``.
   * - ``scanLimit``
     - number
     - Stop after this many scan cycles. Must be a whole number of at least
       ``1``; omit it to run without a bound. See :doc:`problems/V6008`.
   * - ``freewheelingIntervalMs``
     - number
     - Cycle time to assume for a program whose task declares no
       ``INTERVAL``. Defaults to ``100``.

Programs With No Task Interval
==============================

A task that declares no ``INTERVAL`` --- including the task the compiler
supplies for a program with no ``CONFIGURATION`` --- runs as fast as the
hardware allows, so it has no scan cycle time of its own. The debug session
assumes one, and writes the value it used to the debug console:

.. code-block:: text

   This program declares no INTERVAL, so it has no scan cycle time of its
   own. Assuming 100 ms per scan; change it in the launch configuration.

The assumed cycle time is what the program's timers measure against, so a
``TON`` with ``PT := T#500ms`` completes after five scans at the default.
Set ``freewheelingIntervalMs`` to match the hardware you are targeting, or
declare a ``CONFIGURATION`` so the program fixes its own rate.

Launch Preconditions
====================

The server checks two conditions before it starts a program. Each failure
answers the ``launch`` request with an error carrying an IronPLC problem code:

#. **The container must carry debug information.** Without it there are no
   source lines or variable names to debug against. See :doc:`problems/V6009`.
#. **The container must declare exactly one program instance.** See
   :doc:`problems/V6010`.

A ``launch`` request with no usable ``program`` path reports
:doc:`problems/V6008`.

Supported Requests
==================

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Request
     - Notes
   * - ``initialize``
     - Reports ``supportsConfigurationDoneRequest``.
   * - ``launch``
     - Loads the container and starts the virtual machine.
   * - ``configurationDone``
     - Begins execution.
   * - ``setBreakpoints``
     - After ``launch`` and before ``configurationDone``, and at any pause ---
       not before ``launch``, which answers ``requestNotApplicable``.
       Line-level. The response echoes the line the breakpoint bound to, which
       may differ from the line requested, and reports ``verified: false`` for
       a line that could not be bound.
   * - ``threads``
     - Reports a single thread, named after the program's task, or ``plc``
       when the program declares no ``CONFIGURATION`` or the container has no
       debug information.
   * - ``stackTrace``
     - Frames named by POU, with the source file and line.
   * - ``scopes``
     - The scopes of the frame ``frameId`` names: ``Locals``, ``Inputs``,
       ``Outputs``, ``In/Out`` and ``Globals``, each only when it has a
       variable in it, then ``Runtime``. A container without variable names has
       one ``Program`` scope in place of the groups. See
       :ref:`Inspecting Variables <debugging-inspecting-variables>`.
   * - ``variables``
     - Named, typed values for the requested scope.
   * - ``ironplc/variableList``
     - Lists the program's variables and globals, each with its type. Not part
       of DAP.
   * - ``ironplc/variableHistory``
     - For each variable in ``evaluateNames``, its current value and the
       changes in the most recent scans. With ``after``, a scan number, only the
       later ones. Not part of DAP.
   * - ``continue``, ``next``, ``stepIn``, ``stepOut``
     - Accepted while paused.
   * - ``ironplc/stepScan``
     - Runs the rest of the scan and pauses at the start of the next. Accepted
       while paused. Not part of DAP.
   * - ``disconnect``
     - Accepted at any time; ends the session.

Requests are answered only when the program is stopped --- at a breakpoint, a
step landing, entry, a trap, or completion. The server runs a single thread
and reads the next request at the next stop.

A request the server does not support, and a supported request sent when the
program is not in a state to accept it, both answer with the DAP error
``requestNotApplicable``. ``pause``, ``setVariable``, ``evaluate``, and
``restart`` are recognized but always refused.

A trap sends a ``stopped`` event with the reason ``exception``. Its ``text``
is the problem code and message, which the server also writes to the debug
console. Inspection requests (``threads``, ``stackTrace``, ``scopes``,
``variables``, ``ironplc/variableList``, ``ironplc/variableHistory``) are
accepted after a trap, so a failure can be examined. Execution control is not:
a trapped program cannot resume.

Using Another Editor
====================

Any DAP client can drive :program:`ironplcvmd`. Configure the client to launch
the executable and speak DAP over its standard input and output, then send a
``launch`` request naming a container:

.. code-block:: json

   {
     "seq": 2,
     "type": "request",
     "command": "launch",
     "arguments": {
       "program": "/path/to/myproject.iplc",
       "stopOnEntry": true
     }
   }

Compiling source to a container is the client's job. The
:doc:`extension </reference/editor/debugging>` does this before it launches;
another editor must run :program:`ironplcc compile` itself, or debug a
container built ahead of time.

Set breakpoints with ``setBreakpoints`` using the path of the source file, not
the container. The container records the file each line came from, and the
server matches the requested path against those records:

* If the recorded file and the requested file both exist on the server's
  machine, they must be the same file. A breakpoint in another file with the
  same name is unverified.
* If either does not exist there, such as when the container was built on
  another machine, the server matches by file name. If the program was built
  from several files with that name, the one whose parent folders match best
  is used.

Build a container to debug with :program:`ironplcc`:

.. code-block:: shell

   ironplcc compile . -o myproject.iplc

See Also
========

* :doc:`/reference/editor/debugging` --- debugging from the extension
* :doc:`ironplcvm` --- run a program without the debugger
* :doc:`/reference/compiler/ironplcc` --- IronPLC compiler
* :doc:`problems/index` --- runtime problem codes
