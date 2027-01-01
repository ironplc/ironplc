============================
Check TwinCAT 3 Projects
============================

This guide shows how to use IronPLC to check a Beckhoff TwinCAT 3 project
for correctness — without changing the project.

-------------------------------------------
Check a Solution from the Command Line
-------------------------------------------

Point IronPLC at the directory that holds your :file:`.sln` file — or at
the :file:`.sln` itself:

.. code-block:: shell

   ironplcc check path/to/my-solution
   ironplcc check path/to/my-solution/MySolution.sln

IronPLC follows the solution layout the same way TwinCAT XAE does. It
reads the :file:`.sln` to find the :file:`.tsproj` (or :file:`.tspproj`)
files, each of those to find the :file:`.plcproj` PLC projects, and each
:file:`.plcproj` to find the :file:`.TcPOU`, :file:`.TcGVL`,
:file:`.TcDUT`, :file:`.TcIO`, and :file:`.TcTTO` files to analyze. A
solution that contains more than one PLC project is checked as a whole, so
code in one project can use types and functions declared in another.

Name the directory that holds the :file:`.sln`, not a directory above it.
IronPLC does not search subdirectories for a project file, and it reads a
TwinCAT file only through the :file:`.plcproj` that lists it, as TwinCAT
does — see :doc:`/reference/compiler/source-formats/twincat` for the full
rules.

On success, the command produces no output. If there are problems, IronPLC
prints diagnostics with the file name, line number, and a description of
each problem.

IronPLC uses the ``twincat`` profile for a TwinCAT project, so TwinCAT
syntax works, the standard functions behave as they do in TwinCAT, and you
do not need to enable individual features. To check the project against
another platform, pass ``--profile``. See
:doc:`/explanation/enabling-dialects-and-features` for what a profile
selects.

If your project references Beckhoff libraries such as ``Tc2_System``,
IronPLC activates its bundled compatibility libraries automatically — see
:doc:`use-beckhoff-libraries`.

-----------------------------------
Check with the VS Code Extension
-----------------------------------

1. Open the folder that holds your :file:`.sln` or :file:`.plcproj` in VS
   Code. IronPLC loads the project and lists its problems in the Problems
   panel, without a source file being opened first.
2. Open any TwinCAT source file the project lists. The extension highlights
   errors in the editor as you type.
3. Check that the status bar shows ``IronPLC: twincat``.

Opening the project creates an :file:`ironplc.toml` file beside the
:file:`.sln` or :file:`.plcproj`. It names the ``twincat`` profile, and none of
your project's own files change. Commit it, so that the editor and your
pipeline read the project the same way. To change an option, select the profile
in the status bar. See :doc:`/reference/compiler/project-configuration`.

If the status bar shows another profile, :file:`ironplc.toml` names it, or no
TwinCAT project is loaded.

If the project does not load, the Problems panel says why, on the project file
that has the problem. Reload the window after correcting it: IronPLC reads the
project files when it starts.

IronPLC checks only the files the loaded project lists. When you open another
TwinCAT file, the status bar shows :guilabel:`Not in TwinCAT project`, or
:guilabel:`No TwinCAT project` when none is loaded.

-------------------------------------------
See Also
-------------------------------------------

- :doc:`/reference/compiler/source-formats/twincat` — supported file types
  and how project discovery works
- :doc:`/explanation/enabling-dialects-and-features` — what the ``twincat``
  profile selects
- :doc:`run-twincat-projects` — the next step: execute the project
