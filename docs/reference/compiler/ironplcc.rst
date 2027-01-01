========
ironplcc
========

Name
====

ironplcc --- IronPLC compiler

Synopsis
========

| :program:`ironplcc` [*OPTIONS*] *COMMAND*

Description
===========

:program:`ironplcc` is the IronPLC compiler command line interface. It checks
IEC 61131-3 source files for correctness and compiles them into bytecode
container (``.iplc``) files for execution by the :doc:`ironplcvm </reference/runtime/ironplcvm>` runtime.

Most developers will use :program:`ironplcc` through the Visual Studio Code
extension, but you can also use it directly, for example, to implement
a continuous integration pipeline.

When a command accepts multiple files, the files are treated as a single
compilation unit (essentially combined for analysis). Directory names can
be given to add all files in the given directory.

.. seealso::
   See :doc:`source-formats/index` for all supported source file formats.

Commands
========

Build Commands
--------------

:program:`ironplcc check` [*FILES*...]
   Check source files for syntax and semantic correctness without producing
   output. On success, the command produces no output.

:program:`ironplcc compile` [*FILES*...] ``-o`` *OUTPUT*
   Compile source files into a bytecode container (``.iplc``) file. Requires
   the ``--output`` (``-o``) flag to specify the output file path.

   .. note::

      The compile command supports Structured Text programs, including
      functions, function blocks, the standard library, and activated
      compatibility libraries. A program that uses a feature code
      generation does not yet support produces a code generation error
      rather than incorrect bytecode.

:program:`ironplcc test` [*FILES*...] ``--duration`` *DURATION*
   Compile source files and run the program on simulated time, without
   writing a file. See `Test Command`_.

Diagnostic Commands
-------------------

:program:`ironplcc echo` [``--types``] [*FILES*...]
   Parse source files and write the parsed representation to standard output.
   This is primarily useful for diagnostics and understanding the internal
   structure of the parsed files.

   With ``--types``, the command analyzes the files and writes the analyzed
   program instead. A comment after each expression gives the type the
   compiler determined for it:

   .. code-block:: text

      flag := ( big (* LINT *) > total (* DINT -> LINT *) ) (* BOOL *) ;

   - ``(* DINT -> LINT *)`` marks an implicit conversion from the first type
     to the second.
   - ``CONSTANT`` marks a value the compiler knows, such as a literal:
     ``1 (* CONSTANT INT *)``.
   - ``?`` marks an expression whose type the compiler did not determine:
     ``(* ? *)``, or ``(* ? ANY_INT *)`` for a literal still of a generic
     type.

   The output is still Structured Text, but it shows the program as the
   compiler analyzed it rather than as written. Declarations appear in
   dependency order, named arguments become positional, and the compiler
   folds constant expressions. The output contains only the declarations from
   your files, not those of an activated compatibility library.

:program:`ironplcc tokenize` [*FILES*...]
   Tokenize source files and verify that all content matches a token.
   This is primarily useful for diagnostics and understanding the lexer
   behavior.

Informational Commands
----------------------

:program:`ironplcc profiles`
   Show the profiles, the dialect and base set each selects, and the base
   sets. Use this to find the value for ``--profile`` or ``--base-set``.

:program:`ironplcc dialects`
   Show the dialects and which features each enables. Use this to
   discover which ``--allow-*`` flags a dialect includes and which
   behavior policy alternatives it selects.

:program:`ironplcc version`
   Print the version number of the compiler.

Other Commands
--------------

:program:`ironplcc lsp` ``--stdio``
   Run in Language Server Protocol mode to integrate with development tools
   such as Visual Studio Code. Communication uses standard input/output.

Options
=======

.. include:: /includes/logging-options.rst

``--profile`` *PROFILE*
   Select the platform the code was written for. A profile selects a
   dialect, the behavior policies and a base set. Defaults to
   ``iec61131-3-ed2``, strict IEC 61131-3:2003. Run
   :program:`ironplcc profiles` for the values. See
   :doc:`/explanation/enabling-dialects-and-features` for details.

``--dialect`` *DIALECT*
   Replace the profile's dialect: the IEC 61131-3 edition and the
   extensions the code may use. The profile's behavior policies and base
   set stay. Applied after ``--profile`` and before the options below. Available values:
   ``iec61131-3-ed2``, ``iec61131-3-ed3``, ``rusty``, ``codesys``,
   ``twincat``, ``oip``; run :program:`ironplcc dialects` for what each enables.

``--base-set`` *BASE_SET*
   Replace the base set that the profile selects: the
   standard functions and function blocks a program has without naming a
   library. Run :program:`ironplcc profiles` for the values. Names match
   exactly; an unknown name is an error that lists the base sets.

``--library`` *NAME*
   Activate a :doc:`compatibility library </reference/compatibility-libraries/index>`
   by name (for example ``--library Tc2_System``). Repeat the option to
   activate several libraries. Applies to the ``check``, ``compile`` and
   ``test`` commands, and to ``echo`` with ``--types``. Libraries referenced by a discovered project file are
   activated automatically and do not need this option.

``--ignore-library`` *NAME*
   Ignore a library that a discovered project file references, by its exact,
   case-sensitive name (for example ``--ignore-library Tc3_Module``). The
   reference activates no library and does not report
   :doc:`P6011 </reference/compiler/problems/P6011>`, even when IronPLC bundles
   a library of that name. Repeat the option to ignore several libraries.
   Applies to the ``check``, ``compile`` and ``test`` commands. It does not affect
   ``--library`` or what the base set declares.

   .. include:: /includes/ignore-library-risk.rst

.. include:: /includes/allow-flags.rst


``--policy-string-to-num-non-numeric`` *ALTERNATIVE*
   Select what ``STRING_TO_<numeric>`` treats as convertible when the string
   has non-numeric characters: ``reject`` (the whole string must be a
   literal; the default), ``ignore-trailing`` (convert the leading literal
   and ignore the rest), or ``ignore-surrounding`` (skip to the first
   literal, convert it, ignore the rest). A behavior policy: the profile
   selects an alternative and this flag replaces it. See
   :doc:`/reference/standard-library/functions/type-conversions`.

``--policy-string-to-num-failure`` *ALTERNATIVE*
   Select what ``STRING_TO_<numeric>`` does when the string is not
   convertible: ``trap`` (halt with
   :doc:`V4006 </reference/runtime/problems/V4006>`; the default) or ``zero``
   (produce zero and continue). A behavior policy: the profile selects an
   alternative and this flag replaces it. See
   :doc:`/reference/standard-library/functions/type-conversions`.

``--policy-f-trig-first-call`` *ALTERNATIVE*
   Select whether ``F_TRIG`` reports a falling edge on its first call when
   ``CLK`` is ``FALSE``: ``edge`` (``Q`` is ``TRUE`` after that call, as
   IEC 61131-3 Edition 2 and 3 declare the block; the default) or
   ``no-edge`` (``Q`` stays ``FALSE`` until ``CLK`` has been ``TRUE``). A
   behavior policy: the profile selects an alternative and this flag
   replaces it. See :doc:`/reference/standard-library/function-blocks/f-trig`.

``--policy-bcd-invalid-digit`` *ALTERNATIVE*
   Select what ``BCD_TO_INT`` does when a nibble of the bit string is above
   9: ``trap`` (halt with :doc:`V4008 </reference/runtime/problems/V4008>`;
   the default in every profile but ``oip``), ``zero`` (the result is 0), or
   ``digit-value`` (the nibble counts at its value, so ``16#1A`` is 20). A
   behavior policy: the profile selects an alternative and this flag
   replaces it. See :doc:`/reference/standard-library/functions/bcd`.

``--policy-bcd-overflow`` *ALTERNATIVE*
   Select what ``INT_TO_BCD`` does when the value has more digits than the
   bit string holds: ``trap`` (halt with
   :doc:`V4009 </reference/runtime/problems/V4009>`; the default in every
   profile but ``oip``) or ``low-digits`` (keep the digits that fit, so 123 to a
   ``BYTE`` is ``16#23``). A behavior policy: the profile selects an
   alternative and this flag replaces it. See
   :doc:`/reference/standard-library/functions/bcd`.

``--policy-shr-negative`` *ALTERNATIVE*
   Select what ``SHR`` of a negative integer does: ``trap`` (halt with
   :doc:`V4011 </reference/runtime/problems/V4011>`; the default) or
   ``sign-fill`` (fill with the sign bit, so ``SHR(INT#-8, 1)`` is ``-4``). A
   behavior policy: the profile selects an alternative and this flag
   replaces it. See :doc:`/reference/standard-library/functions/shr`.

``--policy-library-global-conflict`` *ALTERNATIVE*
   Select what a bare name means when the project and a library it
   references both declare a global variable of that name: ``ambiguous``
   (using the name is
   :doc:`P4132 </reference/compiler/problems/P4132>`; the default) or
   ``project-first`` (the name is the project's variable). A behavior
   policy: the profile selects an alternative and this flag replaces it. See
   :doc:`/reference/compiler/source-formats/twincat`.

``--policy-default-string-length`` *LENGTH*
   Set the most characters a ``STRING`` or ``WSTRING`` declared without a
   length holds, from 0 to 65535. A behavior policy: the profile selects a
   length and this flag replaces it. See
   :doc:`/reference/language/data-types/elementary/string` for each
   profile's length.

``--policy-en-eno`` *ALTERNATIVE*
   Select what an ``EN`` input and an ``ENO`` output that a function block
   declares do: ``execution-control`` (the body runs only while ``EN`` is
   ``TRUE``, and ``ENO`` says whether it ran; the default) or ``ordinary``
   (they are variables like any other). A behavior policy: the profile
   selects an alternative and this flag replaces it. See
   :doc:`/reference/language/pous/function-block`.

``--policy-ltime-storage`` *ALTERNATIVE*
   Select whether an ``LTIME``, a 64-bit count of nanoseconds, is signed:
   ``signed-ns`` (about ±292 years; the default) or ``unsigned-ns`` (0 to
   about 584 years). A behavior policy: the profile selects an alternative
   and this flag replaces it. See
   :doc:`/reference/language/data-types/elementary/ltime`.

``--policy-time-storage`` *ALTERNATIVE*
   Select whether a ``TIME``, a 32-bit count of milliseconds, is signed:
   ``signed-ms`` (about ±24.8 days; the default) or ``unsigned-ms`` (0 to
   about 49.7 days). A behavior policy: the profile selects an alternative
   and this flag replaces it. See
   :doc:`/reference/language/data-types/elementary/time`.

Test Command
============

:program:`ironplcc test` compiles a program as ``compile`` does, runs it for
the time ``--duration`` gives, and prints the messages it logs.

.. include:: /includes/test-exit-status.rst

Test Options
------------

``--duration`` *DURATION*
   The simulated time to run for. Required.

``--freewheeling-interval`` *DURATION*
   The time between the scans of a task that declares no ``INTERVAL``. The
   command requires it for a program with such a task, and for a program with
   no ``CONFIGURATION``. A task that declares an ``INTERVAL`` keeps it.

``--fuel-per-scan`` *COUNT*
   The most jumps and calls one scan may make. Defaults to 100000000. A scan
   that makes more, such as one in an endless loop, ends the run with
   :doc:`V4010 </reference/runtime/problems/V4010>`.

A *DURATION* is a whole number and a unit: ``us``, ``ms``, ``s``, ``m`` or
``h``. Combine several, as in ``1m30s``.

Time
----

Time is simulated. Each scan's time is the time its task is due, and the
command does not wait for it, so a run usually takes far less time than
``--duration``. Two runs of the same program print the same output.

A task runs at 0 and at each multiple of its ``INTERVAL`` before the duration
ends. The task watchdog does not act, and the time of day starts at midnight.

Output
------

The command prints each message that the program logs as one line on standard
output, with its severity: ``[error]``, ``[warning]``, ``[hint]`` or ``[log]``.
``ADSLOGSTR`` of the :doc:`Tc2_System </reference/compatibility-libraries/tc2-system>`
library logs a message.

Messages appear in the order the program logged them. The command keeps the
latest 128 messages of one scan. When a scan logs more, a line says how many
messages are lost. A control character in a message, such as a line break,
appears as an escape.

The last line says how the run ended and how much simulated time passed:

.. code-block:: text

   [hint] PASSED: the timer ended on time
   Ran for 360 s of simulated time

Test Exit Status
----------------

.. list-table::
   :header-rows: 1
   :widths: 15 85

   * - Status
     - Meaning
   * - 0
     - The program ran for the whole duration.
   * - 1
     - The program did not compile, which includes a source file that does not
       exist, or it stopped with a
       :doc:`runtime problem </reference/runtime/problems/index>`.
   * - 2
     - The command cannot write its output, or an option is missing or not
       valid.

Examples
========

1. Check a source file for correctness:

   .. code-block:: shell

      ironplcc check main.st

2. Check all files in a directory:

   .. code-block:: shell

      ironplcc check src/

3. Compile a source file to a bytecode container:

   .. code-block:: shell

      ironplcc compile main.st -o main.iplc

4. Compile with verbose logging to a file:

   .. code-block:: shell

      ironplcc -vv --log-file build.log compile main.st -o main.iplc

5. Inspect the parsed representation of a file:

   .. code-block:: shell

      ironplcc echo main.st

6. Inspect the type the compiler determined for each expression:

   .. code-block:: shell

      ironplcc echo --types main.st

7. Check a source file using IEC 61131-3:2013 (Edition 3) features:

   .. code-block:: shell

      ironplcc check --profile iec61131-3-ed3 main.st

8. Check a source file with the TwinCAT profile:

   .. code-block:: shell

      ironplcc check --profile twincat main.st

9. Run a program for five minutes of simulated time:

   .. code-block:: shell

      ironplcc test --freewheeling-interval 10ms --duration 5m main.st

10. Show the profiles and base sets:

   .. code-block:: shell

      ironplcc profiles

See Also
========

* :doc:`/how-to-guides/getting-started/test-a-program` --- Test a program from
  the command line and in CI
* :doc:`/reference/runtime/ironplcvm` --- IronPLC virtual machine runtime
* :doc:`overview` --- Getting started tutorial
* :doc:`source-formats/index` --- Supported source file formats
* :doc:`problems/index` --- Compiler problem code index
