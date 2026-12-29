=======================
Compatibility Libraries
=======================

IronPLC bundles *compatibility libraries*: independently authored
implementations of functions, function blocks, and constants from vendor
PLC libraries, under their exact vendor names. They exist so that source
code written against a vendor's library checks, compiles, and runs in
IronPLC without changes.

Compatibility libraries stay dormant until **activated**. A library is
activated in one of two ways:

1. **Project reference** — a discovered project file (for example a
   TwinCAT :file:`.plcproj`) references the library by name. This is the
   normal path; see :doc:`/how-to-guides/coming-from/twincat/use-beckhoff-libraries`.
2. **Explicit option** — ``ironplcc check --library <name>`` (repeatable),
   for sources without a project file.

What a vendor's environment has in every project, with no reference, is not
a library: the selected :doc:`base set </reference/base-sets/index>`
declares it. The ``twincat`` base set, for example, declares
``BOOL_TO_STRING``.

A compatibility library may be a *library definition*, whose entries run
IronPLC's own standard operations under the vendor's declarations, rather
than a library written in Structured Text. ``Tc2_Standard`` is one.

Referencing a library that IronPLC does not bundle reports problem
:doc:`P6011 </reference/compiler/problems/P6011>`. Library names are
matched exactly and case-sensitively. A reference named with
``--ignore-library`` activates nothing and reports nothing; see
:doc:`/how-to-guides/coming-from/twincat/use-beckhoff-libraries`.

Bundled Libraries
-----------------

.. list-table::
   :header-rows: 1
   :widths: 25 60 15

   * - Library
     - Provides
     - Activation
   * - :doc:`Tc2_System <tc2-system>`
     - System constants (``PI``, ``MAX_STRING_LENGTH``) and the string
       type ``T_MaxString``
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

.. toctree::
   :maxdepth: 1
   :hidden:

   Tc2_System <tc2-system>
   Tc2_Math <tc2-math>
   Tc2_Utilities <tc2-utilities>
   Tc2_Standard <tc2-standard>

Library Prefixes
----------------

Source written for TwinCAT or CODESYS may put the library a type, function or
global variable comes from before its name, as in ``BROTLib.E_Blink``,
``Tc2_Math.LTRUNC(x)`` or ``Tc2_System.MAX_STRING_LENGTH``. IronPLC finds the
name by itself and
checks that the prefix names the library that declares it: an activated
compatibility library, or a project loaded alongside the one being compiled.
Names compare ignoring case. A prefix needs ``--allow-qualified-names``, which
the ``codesys`` and ``twincat`` dialects enable. A prefix that names another
library, or none, is :doc:`P2046 </reference/compiler/problems/P2046>` before
a type, :doc:`P2048 </reference/compiler/problems/P2048>` before a function
and :doc:`P2055 </reference/compiler/problems/P2055>` before a variable. A
project does not write its own name before its own names: that prefix is
:doc:`P2047 </reference/compiler/problems/P2047>`,
:doc:`P2049 </reference/compiler/problems/P2049>` or
:doc:`P2056 </reference/compiler/problems/P2056>`.

A prefix on a type name may have more than one level, as in
``SysFile.SysTypes.RTS_IEC_HANDLE``. A library lists the libraries it
references, each under a namespace: CODESYS's ``SysFile`` references the
library ``SysTypes2 Interfaces`` under the namespace ``SysTypes``. The first
level names a library or project. Each later level is the namespace of a
library that the one before it references, and the last level's library must
declare the type. A bundled library lists its references in its manifest, and
a project in its ``.plcproj``. A level that names no such library is
:doc:`P2054 </reference/compiler/problems/P2054>`. Referencing a library does
not make the libraries it references available: only the libraries a project
references are activated.

``Lib.F(x)`` is a call of the function ``F`` only when no variable, function
block instance, type or program in scope is named ``Lib``, as TwinCAT looks
for a name in scope before a library. Otherwise it keeps its meaning, a call
of the method ``F``. In the same way, ``Lib.C`` is the global variable ``C``
only when nothing in scope is named ``Lib`` and ``C`` is a global variable;
otherwise it is a field or a list's variable. A constant written with its
library is a constant wherever its name alone is, as the length of a string
included: ``STRING(Tc2_System.MAX_STRING_LENGTH)`` is ``STRING(255)``.

A type or function IronPLC provides itself, such as
``TON`` or ``ABS``, belongs to no library: ``Tc2_Standard.TON`` and
``Tc2_Standard.ABS(x)`` are reported.

Independence
------------

.. include:: ../../includes/compat-library-independence.rst
