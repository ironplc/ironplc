=======
TwinCAT
=======

IronPLC supports Beckhoff TwinCAT 3 project files for checking IEC 61131-3
programs developed in the TwinCAT XAE environment.

---------------
File Extensions
---------------

IronPLC recognizes the following TwinCAT file extensions (case-insensitive):

- :file:`.TcPOU` - Program Organization Units (programs, function blocks, functions)
- :file:`.TcGVL` - Global Variable Lists
- :file:`.TcDUT` - Data Unit Types (type declarations)
- :file:`.TcIO` - Interface declarations (requires
  ``--allow-fb-inheritance``, which the ``twincat`` dialect enables
  automatically; see :doc:`/explanation/enabling-dialects-and-features`)
- :file:`.TcTTO` - Tasks (see `Tasks`_)

IronPLC reads these files only through the :file:`.plcproj` that lists
them, as TwinCAT does (see `Project Discovery`_). Naming one of them
directly reports :doc:`P6013 </reference/compiler/problems/P6013>`, and a
folder enumerated without a project skips them. In the editor, a TwinCAT
file that the open project does not list is not analyzed.

-------------------
Supported Languages
-------------------

.. include:: ../../../includes/supported-languages.rst

------------------
Supported Elements
------------------

.. include:: ../../../includes/supported-elements.rst

---------------------
Global Variable Lists
---------------------

IronPLC reads a :file:`.TcGVL` file as a global variable list named by
the GVL's ``Name`` attribute. Code reaches a variable of the list through
that name, such as ``GVL.cLimit``, or by the variable's name alone, such as
``cLimit`` (see `Using a Variable by Its Name Alone`_). Two lists may declare
variables with the same name.

Statements read and write a variable of a list, and call a function block
instance or a method of one the list holds:

.. code-block:: text

   GVL.nCount := GVL.nCount + 1;
   nTotal := GVL.nCount + GVL.cLimit;
   GVL.fbQueue.Clear();

A variable initializer can use a constant of a list, alone or in a constant
expression:

.. code-block:: text

   PROGRAM MAIN
   VAR
       nLimit : INT := GVL.cLimit;
       nNext : INT := GVL.cLimit + 1;
   END_VAR

Inside a POU that declares a variable with the list's name, that variable
hides the list: ``GVL.nCount`` is then a field of the variable. A name the
list does not declare reports
:doc:`P4007 </reference/compiler/problems/P4007>`.

The declaration of a GVL holds only ``VAR_GLOBAL`` blocks. A GVL with no
``Name`` attribute, or whose declaration holds anything else, reports
:doc:`P0009 </reference/compiler/problems/P0009>`.

Not yet supported:

- A variable of a list that is not a constant, used as an initializer.

Using a Variable by Its Name Alone
^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

Wherever code can write ``GVL.cLimit``, it can write ``cLimit``. So can the
length of a string:

.. code-block:: text

   PROGRAM MAIN
   VAR
       sName : STRING(cLength);
       aValues : ARRAY[0..cLimit] OF INT;
   END_VAR
   nCount := nCount + 1;

A list with ``{attribute 'qualified_only'}`` above its first ``VAR_GLOBAL``
requires the list's name: ``nCount`` alone then reports
:doc:`P4007 </reference/compiler/problems/P4007>`. The attribute applies to the
whole list, and has no effect above a later ``VAR_GLOBAL``.

A name means the first of these that declares it:

#. a variable of the POU or the method that uses it, or of a function block
   that the POU extends;
#. a method or a property of the POU, or of a function block it extends;
#. a variable of a global variable list, or of a ``VAR_GLOBAL`` that no list
   holds;
#. a list, a type, a POU or an enumerated value.

A name that two lists declare reports
:doc:`P4132 </reference/compiler/problems/P4132>` where code uses it alone.

A library the project references may declare the name too, such as ``PI`` in
Tc2_System. ``--policy-library-global-conflict`` selects what the name then
means:

.. list-table::
   :header-rows: 1

   * - Alternative
     - Meaning
     - Selected by
   * - ``ambiguous``
     - Using the name reports
       :doc:`P4132 </reference/compiler/problems/P4132>`.
     - the :profiles-selecting:`--policy-library-global-conflict ambiguous`
   * - ``project-first``
     - The name is the project's variable. In the library's own code it is
       the library's.
     - the :profiles-selecting:`--policy-library-global-conflict project-first`

-----
Tasks
-----

A :file:`.TcTTO` file holds one task: how often it runs, its priority and
the programs it calls. IronPLC reads the task files a :file:`.plcproj`
lists into one IEC 61131-3 configuration for the project, named after the
project (its ``<Name>``, else the :file:`.plcproj` file name). The
configuration has one resource, which holds every task in the order the
:file:`.plcproj` lists them. For the task file

.. code-block:: xml

   <Task Name="PlcTask" Id="{...}">
     <CycleTime>10000</CycleTime>
     <Priority>20</Priority>
     <PouCall>
       <Name>MAIN</Name>
     </PouCall>
   </Task>

in a project named ``Plc``, IronPLC analyzes the configuration

.. code-block:: text

   CONFIGURATION Plc
     RESOURCE Plc ON PLC
       TASK PlcTask(INTERVAL := T#10ms, PRIORITY := 20);
       PROGRAM MAIN WITH PlcTask : MAIN;
     END_RESOURCE
   END_CONFIGURATION

- ``CycleTime`` is the task's interval in microseconds. A cycle time of 0
  runs the task as often as it can.
- ``Priority`` is the task's priority, copied unchanged; 0 is the
  highest.
- Each ``PouCall`` names a program the task calls, which runs as an
  instance of that program with the task's name. A task with no
  ``PouCall`` runs no program.
- The ``Id`` attribute and the ``TaskFBGuid``, ``Fb_init``, ``Fb_exit``,
  ``CycleUpdate``, ``PostCycleUpdate`` and ``ObjectProperties`` elements
  identify TwinCAT's own objects and are ignored.

A task file that is missing its ``Name``, ``CycleTime`` or ``Priority``,
holds a value that is not a whole number, or holds any other attribute or
element reports :doc:`P0009 </reference/compiler/problems/P0009>`. An
element IronPLC does not know may change when the task runs, so IronPLC
reports it rather than run the task on another schedule.

A project with no task file runs every program in one task that runs as
often as it can.

The :file:`.tsproj` repeats each task in its own units. IronPLC reads the
task file and not the :file:`.tsproj`.

-------
Profile
-------

IronPLC reads a TwinCAT project with the ``twincat`` profile, so you do not need
to choose one. Opening a project in the editor creates an
:doc:`ironplc.toml </reference/compiler/project-configuration>` that names the
profile beside the :file:`.sln` or :file:`.plcproj`. When several folders or
paths are read together, one TwinCAT project among them selects the profile for
all of them. To use another profile, name it in the file or with ``--profile``.

-------------------------
Properties and Type Sizes
-------------------------

A property in a :file:`.TcPOU` is a ``<Property>`` element with ``<Get>`` and
``<Set>`` children. IronPLC reads it as the
:doc:`property </reference/language/object-orientation/property>` it declares.

:doc:`SIZEOF </reference/extension-library/functions/sizeof>` of a type's name is
the size TwinCAT gives the type, so a buffer sized from it matches TwinCAT's.

-----------------
Project Discovery
-----------------

Point IronPLC at a TwinCAT project manifest — a :file:`.sln` or a
:file:`.plcproj` — or at the directory that holds exactly one manifest:

.. code-block:: shell

   ironplcc check MySolution/MySolution.sln
   ironplcc check MySolution

IronPLC reads the directory you name and nothing below it. It does not
search the tree for :file:`.plcproj` files. Instead it follows the chain
of references that TwinCAT XAE follows: a :file:`.sln` names its
:file:`.tsproj` files, each :file:`.tsproj` names its :file:`.plcproj`
files, and each :file:`.plcproj` names the source files to analyze (its
``<Compile>`` items).

.. code-block:: text

   MySolution/
   ├── MySolution.sln              (names MySolution/MySolution.tsproj)
   └── MySolution/
       ├── MySolution.tsproj       (names PlcProject/PlcProject.plcproj)
       └── PlcProject/
           ├── PlcProject.plcproj  (names POUs/MAIN.TcPOU, POUs/F_Helper.TcPOU)
           └── POUs/
               ├── MAIN.TcPOU
               └── F_Helper.TcPOU

For this layout, name :file:`MySolution/` or
:file:`MySolution/MySolution.sln` to check the whole solution, or
:file:`PlcProject/` or :file:`PlcProject/PlcProject.plcproj` to check that
one PLC project.

A PLC project saved as an *independent project file* adds one link to the
chain. TwinCAT then stores the project's entry in an :file:`.xti` file in
the :file:`_Config/PLC/` folder beside the :file:`.tsproj`, and the
:file:`.tsproj` names only that file. IronPLC follows the link:

.. code-block:: text

   MySolution/
   ├── MySolution.sln              (names MySolution/MySolution.tsproj)
   └── MySolution/
       ├── MySolution.tsproj       (names PlcProject.xti)
       ├── _Config/
       │   └── PLC/
       │       └── PlcProject.xti  (names ../../PlcProject/PlcProject.plcproj)
       └── PlcProject/
           └── PlcProject.plcproj

Every file in the chain is parsed, so every file in the chain must be
correct. A manifest that cannot be read, that is not well-formed, or that
names a file that does not exist reports
:doc:`P6012 </reference/compiler/problems/P6012>`. IronPLC reports the
broken manifest rather than looking for the sources another way: the
manifest is the record of which files belong to the project.

A standalone PLC project has a :file:`.tspproj` file in place of the
:file:`.tsproj`. IronPLC follows it the same way.

A :file:`.tsproj` or :file:`.tspproj` is part of the chain but is not an entry
point. Name the :file:`.sln` above it or a :file:`.plcproj` below it.

.. _twincat-file-names-and-case:

File Names and Case
^^^^^^^^^^^^^^^^^^^

TwinCAT XAE runs on Windows, where file names ignore case, so a manifest
can name :file:`POUs\\FB_EQ2HOR.TcPOU` while the file on disk is
:file:`POUs/FB_Eq2Hor.TcPOU`. IronPLC resolves every path in the chain the
same way, on every operating system:

- A path that exists exactly as written is used as written.
- Otherwise each part of the path, folders included, matches the entry
  on disk whose name differs only in case.
- When a part matches more than one entry that differs only in case, and
  none exactly, the path is ambiguous and IronPLC reports it rather than
  choosing one. Rename one of the entries. Such a layout cannot exist on
  Windows, so TwinCAT XAE never sees it.

A ``..`` in a path steps back over the folder before it, as it does on
Windows, so IronPLC reports each file at its own path rather than through
the folders the manifest passed on the way.

Solutions with Several PLC Projects
^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

When the chain names more than one :file:`.plcproj` — an application
project plus the library projects it uses — IronPLC merges them into a
single compilation unit, so code in one project can use declarations from
another. A ``<Compile>`` entry naming a file that does not exist is
reported as a problem, and IronPLC still analyzes the entries that do
resolve.

Directories That Name No Project
^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

A directory holding *no* manifest — the solution's parent directory, or a
folder of loose TwinCAT files — is not a TwinCAT project. Neither is a
directory holding *more than one* manifest, because it names no single
project. In both cases IronPLC enumerates the supported files in the
directory and its subdirectories and analyzes them together, but it skips
TwinCAT files: those are read only through the :file:`.plcproj` that lists
them. A folder that holds only TwinCAT files therefore has nothing to
analyze.

To analyze a TwinCAT project, name the manifest, or the directory that
holds it, rather than a directory further up the tree.

------------------
Library References
------------------

Discovery also reads each :file:`.plcproj` project's library references
(``<PlaceholderReference>`` and ``<LibraryReference>`` items). A
reference whose name matches a bundled
:doc:`compatibility library </reference/compatibility-libraries/index>`
activates that library automatically; a reference to a library IronPLC
does not bundle reports problem
:doc:`P6011 </reference/compiler/problems/P6011>`. Names are matched
exactly and case-sensitively; the declared version is not used to select
a package. Precompiled library files (:file:`.library` /
:file:`.compiled-library`) are not read.
