==============
Tool Reference
==============

This chapter describes every tool the IronPLC MCP server exposes. Tools
are grouped by purpose: analysis tools validate source, context tools
summarise a project, and execution tools produce artifacts.

Every tool that takes source files shares these input fields. A call
gives either ``sources`` or ``paths``, never both:

``sources`` (array)
   One or more source files, as text. Each entry has a ``name`` (logical file
   name — non-empty, at most 256 bytes of printable ASCII, unique
   within the array) and a ``content`` string with the full source
   text. An entry may also have a ``project``: the name of the project
   the file belongs to, with the same limits as ``name``. A library
   prefix on a type name, such as ``BROTLib.E_Blink``, may name the
   project whose files declare the type
   (:doc:`P2046 </reference/compiler/problems/P2046>`).

``paths`` (array of strings)
   Absolute paths of projects to read from disk. Each is a project file
   (:file:`.sln`, :file:`.plcproj` or :file:`plc.xml`), the folder that
   holds one, or a source file. Several paths are analyzed together, so a
   project may use another one that it references by name. A path means
   what it means to :program:`ironplcc`, and the libraries a project
   references are activated in the same way. The server must allow the
   folder (see :doc:`ironplcmcp`).

``libraries`` (array of strings, optional)
   Names of bundled
   :doc:`vendor libraries </reference/compatibility-libraries/index>` to
   activate, such as ``Tc2_System``. With ``paths``, they are added to those
   the projects reference. With ``sources``, this is the only way to
   activate a library, and a library that uses another needs both named.

``ignored_libraries`` (array of strings, optional)
   Names of libraries that a project in ``paths`` references and that are
   to be ignored, as with the ``--ignore-library`` option of
   :doc:`/reference/compiler/ironplcc`.

``options`` (object, required)
   Compiler options. With ``paths``, an option you leave out is the one in
   the project's :doc:`configuration file
   </reference/compiler/project-configuration>`, or what
   :program:`ironplcc` uses when there is none, so ``{}`` checks a project
   with its own options. With ``sources``, must include a ``profile`` field, a ``dialect``
   field, or both, each set to one of the identifiers returned by
   :literal:`list_options` (for example, ``iec61131-3-ed2``,
   ``iec61131-3-ed3``, ``twincat``). A ``dialect`` replaces only the
   language of the ``profile``: its behavior policies and base set stay.
   May also include a ``base_set`` field naming a
   base set, and boolean feature-flag overrides
   (such as ``allow_c_style_comments``). Call :literal:`list_options`
   for the authoritative list.

All tools return ``diagnostics`` as an array of objects with ``code``,
``message``, ``file``, ``start``, ``end``, and ``severity`` fields.
``code`` is a problem code documented in
:doc:`/reference/compiler/problems/index`. ``file`` is the name given in
``sources``, or the full path of a file read through ``paths``.

Below, *files* stands for the fields ``sources``, ``paths``, ``libraries``
and ``ignored_libraries``.

Analysis Tools
==============

list_options
------------

Enumerates the profiles, dialects, base sets and feature flags accepted
in the ``options`` object of the source-accepting tools. Call this once at the start of a
session to learn what your build of :program:`ironplcmcp` supports;
the set of flags evolves with the compiler.

**Inputs:** none.

**Returns:** an object listing each profile, each dialect, each base
set and each feature flag, with its option key and default value.

explain_diagnostic
------------------

Looks up the human-readable explanation for a compiler problem code.
Call this before editing code in response to a diagnostic you do not
fully understand — the explanation often names the exact construct
to change.

**Inputs:**

* ``code`` (string, required) --- Problem code to look up
  (e.g. ``"P0042"``). Case-insensitive; whitespace is trimmed.

**Returns:** an object with ``found``, ``code``, ``title``,
``description``, and an optional ``suggested_fix`` pulled from the
same documentation rendered at
:doc:`/reference/compiler/problems/index`.

parse
-----

Syntax check only. Confirms that the supplied sources tokenize and
parse. Use while drafting to catch missing keywords, unbalanced
brackets, and similar mistakes quickly. **Do not** use :literal:`parse`
to validate a change — it does not catch type errors, undeclared
symbols, or any other semantic rule. Call :literal:`check` for that.

**Inputs:** *files*, ``options``.

**Returns:** an object with ``ok``, a ``structure`` array listing the
top-level declarations found in each file, and ``diagnostics``.

check
-----

Primary validator. Runs the full pipeline through semantic analysis
and returns structured diagnostics. Always call :literal:`check`
before reporting a change as complete and before calling
:literal:`compile`. To self-heal, read the returned diagnostics, fix
the source, and call :literal:`check` again — use
:literal:`explain_diagnostic` to clarify any unfamiliar problem code
before editing.

**Inputs:** *files*, ``options``.

**Returns:** an object with ``ok`` and ``diagnostics``.

symbols
-------

Extracts the full symbol table of the project's own files: programs,
functions, function blocks, their variables, and user-defined types.
What an activated library declares is listed only when ``pou`` names it.
Large responses are capped at 256 KiB; when the cap is reached the
response is empty with ``truncated`` set to ``true``. Use the
``pou`` filter or one of the context tools below when you only need
part of the answer.

**Inputs:**

* *files* (required)
* ``options`` (required)
* ``pou`` (string, optional) --- Restrict the response to a single
  program, function, or function block by name. Matching is
  case-insensitive. Referenced user-defined types are still included.

**Returns:** an object with ``ok``, arrays ``programs``, ``functions``,
``function_blocks``, ``types``, a ``truncated`` flag, and
``diagnostics``. When ``pou`` is supplied, ``found`` indicates whether
a matching POU existed.

Context Tools
=============

project_manifest
----------------

Flat summary of what is declared across the project's own files: file
names, program / function / function-block names, and user-defined
types grouped by kind (enumerations, structures, arrays, subranges,
aliases, strings, references). Use this to orient yourself in an
unfamiliar project before calling :literal:`symbols` or a more
targeted context tool.

**Inputs:** *files*, ``options``.

**Returns:** an object with ``ok``, ``files``, ``programs``,
``functions``, ``function_blocks``, grouped ``types``, and
``diagnostics``.

project_io
----------

Lists the inputs the caller can drive and the outputs the caller can
observe. This is the right tool to call before planning an execution
run — for example, to decide which variables to supply as stimuli or
which to trace.

**Inputs:** *files*, ``options``.

**Returns:** an object with ``ok``, ``inputs``, ``outputs``, and
``diagnostics``. Each entry has a ``name``, a ``type`` and an
``address``. A program variable is named ``program.variable`` and a
global variable by its bare name.

* ``inputs`` holds the program ``VAR_INPUT``, ``VAR_IN_OUT`` and
  ``VAR_EXTERNAL`` variables, the global variables without an address,
  and the variables at an ``%I`` address.
* ``outputs`` holds the program ``VAR_OUTPUT`` and ``VAR_IN_OUT``
  variables, the global variables without an address, and the
  variables at a ``%Q`` address.
* A variable at an ``%M`` address is in neither list.
* A ``CONSTANT`` variable, a global with an initial value that no code
  writes, which the compiler treats as constant, or a global the
  compiler declares such as ``__SYSTEM_UP_TIME``, is never an input,
  because the caller cannot change it.

Execution Tools
===============

compile
-------

Runs the full pipeline (parse → semantic analysis → code generation)
and stores the resulting bytecode container in the server's in-memory
cache. Only call :literal:`compile` when you need a compiled artifact
— for validation, use :literal:`check`, which is faster and produces
the same diagnostics.

**Inputs:**

* *files* (required)
* ``options`` (required)
* ``include_bytes`` (boolean, optional, default ``false``) --- When
  ``true``, the response includes the compiled container as a
  base64-encoded string.

**Returns:** an object with ``ok``, a ``container_id`` string for
later reference, an optional ``container_base64`` when
``include_bytes`` is ``true``, arrays ``tasks`` and ``programs``
describing the compiled configuration, and ``diagnostics``.

run
---

Executes a previously compiled container in the IronPLC virtual machine
for a span of simulated time, returning a time-ordered trace of the
variables you name. Use it to check that a program behaves correctly,
not merely that it compiles.

**Inputs:**

* ``container_id`` (string, required) --- The identifier returned by a
  prior :literal:`compile` call.
* ``duration_ms`` (number, required) --- How much simulated time to
  run. The number of scan cycles follows from each task's cycle time.
* ``freewheeling_interval_ms`` (number) --- The cycle time to run a
  task that declares no ``INTERVAL`` at. Required when the container
  has such a task. See :ref:`mcp-freewheeling-cycle-time` below.
* ``variables`` (array of strings, optional) --- Fully-qualified names
  to trace, such as ``Main.Counter``.
* ``trace_outputs`` (boolean, optional, default ``false``) --- Trace
  every observable output in addition to ``variables``.
* ``limits`` (object, optional) --- Tightens the server's resource
  limits for this call. It cannot loosen them.

**Returns:** an object with ``ok``, a ``trace`` array, a ``truncated``
flag, a ``terminated_reason``, a ``summary`` (final values, completed
cycles per task, and ``interval_ms`` --- the cycle time the run
executed at), and ``diagnostics``.

.. _mcp-run-values:

Values in the trace
~~~~~~~~~~~~~~~~~~~

Each value in ``trace`` and ``summary.final_values`` is JSON of the
variable's declared type:

* ``BOOL`` --- a boolean.
* The integer types up to 32 bits, ``BYTE``, ``WORD`` and ``DWORD``
  --- a number.
* ``LINT``, ``ULINT`` and ``LWORD`` --- a string in decimal, such as
  ``"9007199254740993"``, because a JSON number cannot hold every
  64-bit value exactly.
* ``REAL`` and ``LREAL`` --- a number, or ``"NaN"``, ``"Infinity"`` or
  ``"-Infinity"``.
* ``STRING`` and ``WSTRING`` --- a string.
* Durations, dates and times of day --- a string in IEC 61131-3 literal
  syntax, such as ``"T#500ms"``, ``"D#2025-01-01"``,
  ``"TOD#12:30:15.500"`` or ``"DT#2025-01-01-12:30:00"``.
* An enumeration --- a string naming the type and the value, in upper
  case, such as ``"MOTORSTATE.RUNNING"``. An enumeration declared in
  the variable's own declaration, such as ``phase : (Idle, Busy);``,
  has no type name, so its value is the value name alone: ``"BUSY"``.
* A structure, an array, a function block instance or a reference ---
  ``null``.

.. _mcp-freewheeling-cycle-time:

Programs with no task interval
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

A task that declares no ``INTERVAL`` --- including the task the
compiler supplies for a program with no ``CONFIGURATION`` --- is
*freewheeling*: it runs as fast as the hardware allows. That rate is a
property of the machine, not of the program, so under simulated time
there is nothing to advance the clock by.

:literal:`run` will not choose a rate for you --- a scan time belongs to
the hardware the program would run on, and a trace built on a number
you never chose reads as fact. Running such a container without
``freewheeling_interval_ms`` returns ``ok: false`` and a diagnostic
naming the task. Supply the scan time you want to simulate, and the
response reports what it used as ``summary.interval_ms``, because every
timestamp in the trace --- and every timer in the program --- depends
on it.

The debugger is deliberately more forgiving: it assumes 100 ms and says
so on the console, because a debug session that refuses to start is a
poor answer to a missing setting. See :doc:`/reference/runtime/ironplcvmd`.

:literal:`compile` reports these tasks with ``kind: "freewheeling"``,
which is how you can tell in advance that the assumption applies.
Declare a ``CONFIGURATION`` with ``TASK plc_task(INTERVAL := T#100ms)``
when you want the program itself to fix the rate.

container_drop
--------------

Explicitly releases a compiled container from the server cache. Not
usually necessary — the cache evicts on LRU pressure automatically —
but useful for long-running connections that have finished with a
particular build.

**Inputs:**

* ``container_id`` (string, required) --- The identifier returned by
  a prior :literal:`compile` call.

**Returns:** an object with ``ok``, ``removed`` (``true`` when the
entry existed and was evicted), and ``diagnostics``.

See Also
========

* :doc:`overview` --- MCP server overview
* :doc:`ironplcmcp` --- Command-line reference
* :doc:`/reference/compiler/problems/index` --- Problem code index
  used by the :literal:`diagnostics` field and by
  :literal:`explain_diagnostic`
