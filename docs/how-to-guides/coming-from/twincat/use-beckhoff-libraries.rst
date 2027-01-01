========================
Use Beckhoff Libraries
========================

This guide shows how IronPLC handles the Beckhoff libraries a TwinCAT 3
project references — and how to structure your own libraries so IronPLC
compiles them together with your application.

-------------------------------------------
Referenced Libraries Work Automatically
-------------------------------------------

When your :file:`.plcproj` references a Beckhoff library — for example
``Tc2_System`` — IronPLC reads the reference from the project file and
activates its own bundled *compatibility library*: an independently
authored implementation of the same functions and constants, under their
exact names. You change nothing; code like this checks, compiles, and
runs as-is:

.. code-block::

   FUNCTION F_DegreesToRadians : LREAL
   VAR_INPUT
       degrees : LREAL;
   END_VAR
   F_DegreesToRadians := degrees * PI / 180.0;
   END_FUNCTION

Here ``PI`` comes from the ``Tc2_System`` reference in the project file.
A library is only activated when your project references it, matching
TwinCAT's own behavior.

The operators that TwinCAT provides to every project without any reference,
for example ``BOOL_TO_STRING`` and ``TO_STRING``, come with the ``twincat``
profile, which selects the :doc:`twincat base set </reference/base-sets/twincat>`.
IronPLC uses that profile for a TwinCAT project.

-------------------------------------------
Which Libraries Are Bundled
-------------------------------------------

Library support is early, and coverage grows release by release. IronPLC
currently bundles compatibility libraries for ``Tc2_System``,
``Tc2_Math``, ``Tc2_Standard`` and ``Tc2_Utilities``. See
:doc:`/reference/compatibility-libraries/index` for exactly which
functions and constants each one provides.

If your project references a library that IronPLC does not bundle, the
check stops with problem
:doc:`P6011 </reference/compiler/problems/P6011>` naming the library, so
you know immediately which dependency is missing rather than getting a
cascade of undefined-symbol errors.

-------------------------------------------
Ignore a Library Your Project Does Not Use
-------------------------------------------

A project file sometimes references a library that the project's code never
uses. If IronPLC does not bundle that library, the reference alone stops the
check with P6011. When you know the project uses nothing from the library,
name it with ``--ignore-library``:

.. code-block:: shell

   ironplcc check --ignore-library Tc3_Module MySolution

The option is repeatable: pass ``--ignore-library`` once per library. Every
reference you do not name is handled as before. To give the names once for the
editor and every command, list them in the project's :file:`ironplc.toml`
(:doc:`/reference/compiler/project-configuration`):

.. code-block:: toml

   ignore-library = ["Tc3_Module"]

.. include:: ../../../includes/ignore-library-risk.rst

-------------------------------------------
Activate a Library for Loose Files
-------------------------------------------

When you check plain Structured Text files without a :file:`.plcproj`,
there is no project file to read references from. Use the ``--library``
option to activate a library explicitly:

.. code-block:: shell

   ironplcc check --profile twincat --library Tc2_System MyFunction.st

The option is repeatable: pass ``--library`` once per library.

An activated library's declarations join your project as ordinary source.
A function or global variable in your project with the same name as one
the library declares is reported as a duplicate, not treated as an
override. Rename your declaration, or do not activate the library.

-------------------------------------------
Use Your Own Libraries
-------------------------------------------

If you factor shared code into your own PLC library project, keep the
library's *source* project inside the solution you give IronPLC, and make
sure the solution lists it. IronPLC finds the PLC projects by reading the
:file:`.sln` and :file:`.tsproj` files, not by searching the directory
tree. It merges every :file:`.plcproj` the solution names into one
compilation unit, so your application resolves the library's functions,
function blocks, and types directly from their source:

.. code-block:: text

   MySolution/
   ├── MySolution.sln                (names MySolution/MySolution.tsproj)
   └── MySolution/
       ├── MySolution.tsproj         (names App.plcproj, MyLib.plcproj)
       ├── App/
       │   ├── App.plcproj
       │   └── POUs/MAIN.TcPOU       (calls F_Scale)
       └── MyLib/
           ├── MyLib.plcproj
           └── POUs/F_Scale.TcPOU

IronPLC does not read precompiled or managed library files
(:file:`.library` / :file:`.compiled-library`), so a library that exists
only in TwinCAT's library repository is not visible to IronPLC — the
library's source must be part of the solution you check.

-------------------------------------------
About the Compatibility Libraries
-------------------------------------------

.. include:: ../../../includes/compat-library-independence.rst

-------------------------------------------
See Also
-------------------------------------------

- :doc:`/reference/compatibility-libraries/index` — bundled libraries and
  the symbols each provides
- :doc:`check-twincat-projects` — checking the solution that references
  the libraries
