=======================
Compatibility Libraries
=======================

IronPLC bundles *compatibility libraries*: independently authored
implementations of functions, function blocks, and constants from vendor
PLC libraries, under their exact vendor names. They exist so that source
code written against a vendor's library checks, compiles, and runs in
IronPLC without changes.

Compatibility libraries stay dormant until **activated**. A library is
activated in one of three ways:

1. **Project reference** — a discovered project file (for example a
   TwinCAT :file:`.plcproj`) references the library by name. This is the
   normal path; see :doc:`/how-to-guides/twincat/use-beckhoff-libraries`.
2. **Explicit option** — ``ironplcc check --library <name>`` (repeatable),
   for sources without a project file.
3. **Implicit** — a library that the vendor's environment provides to
   every project with no reference (for example ``Tc2_BuiltIns``) is
   activated automatically whenever a project for that vendor is
   discovered.

A compatibility library may be a *library definition*, whose entries run
IronPLC's own standard operations under the vendor's declarations, rather
than a library written in Structured Text. ``Tc2_Standard`` is one.

Referencing a library that IronPLC does not bundle reports problem
:doc:`P6011 </reference/compiler/problems/P6011>`. Library names are
matched exactly and case-sensitively. A reference named with
``--ignore-library`` activates nothing and reports nothing; see
:doc:`/how-to-guides/twincat/use-beckhoff-libraries`.

Bundled Libraries
-----------------

.. list-table::
   :header-rows: 1
   :widths: 25 60 15

   * - Library
     - Provides
     - Activation
   * - :doc:`Tc2_System <tc2-system>`
     - System constants (``PI``)
     - Reference
   * - :doc:`Tc2_Math <tc2-math>`
     - ``LREAL`` math functions (``LTRUNC``, ``LMOD``, ``MODABS``,
       ``FRAC``, ``FLOOR``)
     - Reference
   * - :doc:`Tc2_Utilities <tc2-utilities>`
     - Formatting functions (``LREAL_TO_FMTSTR``) and the date and time
       structure ``TIMESTRUCT``
     - Reference
   * - :doc:`Tc2_Standard <tc2-standard>`
     - Bistables, counters, timers, edge detectors and string functions
       (``TON``, ``CTU``, ``LEN``) under TwinCAT's declarations
     - Reference
   * - :doc:`Tc2_BuiltIns <tc2-builtins>`
     - TwinCAT's implicit built-in operators (``BOOL_TO_STRING``) and
       the library version structure ``ST_LibVersion``
     - Implicit

.. toctree::
   :maxdepth: 1
   :hidden:

   Tc2_System <tc2-system>
   Tc2_Math <tc2-math>
   Tc2_Utilities <tc2-utilities>
   Tc2_Standard <tc2-standard>
   Tc2_BuiltIns <tc2-builtins>

Library Prefixes
----------------

Source written for TwinCAT or CODESYS may put the library a type or function
comes from before its name, as in ``BROTLib.E_Blink`` or
``Tc2_Math.LTRUNC(x)``. IronPLC finds the type or function by its name and
checks that the prefix names the library that declares it: an activated
compatibility library, or a project loaded alongside the one being compiled.
Names compare ignoring case. A prefix needs ``--allow-qualified-names``, which
the ``codesys`` and ``twincat`` dialects enable. A prefix that names another
library, or none, is :doc:`P2046 </reference/compiler/problems/P2046>` before
a type and :doc:`P2048 </reference/compiler/problems/P2048>` before a function.
A project does not write its own name before its own types and functions:
that prefix is :doc:`P2047 </reference/compiler/problems/P2047>` or
:doc:`P2049 </reference/compiler/problems/P2049>`.

``Lib.F(x)`` is a call of the function ``F`` only when no variable, function
block instance, type or program in scope is named ``Lib``, as TwinCAT looks
for a name in scope before a library. Otherwise it keeps its meaning, a call
of the method ``F``.

The bundled libraries declare no types, so a prefix that names one of them
never resolves a type. A type or function IronPLC provides itself, such as
``TON`` or ``ABS``, belongs to no library: ``Tc2_Standard.TON`` and
``Tc2_Standard.ABS(x)`` are reported.

Independence
------------

.. include:: ../../includes/compat-library-independence.rst
