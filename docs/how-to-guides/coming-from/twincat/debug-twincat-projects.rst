==========================
Debug TwinCAT 3 Projects
==========================

This guide shows how to pause a Beckhoff TwinCAT 3 project on a line of its code
and inspect its variables in VS Code, with no TwinCAT runtime and no PLC.

.. include:: /includes/debugging-in-development.rst

-------------------------------------------
Start a Debug Session
-------------------------------------------

1. Open the folder that holds your :file:`.sln` or :file:`.plcproj` in VS Code.
2. Open a :file:`.TcPOU` file the project lists. It can be ``MAIN``, or a
   function or function block that ``MAIN`` calls.
3. Click the gutter to the left of a line of code to set a breakpoint.
4. Press :kbd:`F5`.

IronPLC compiles the whole project, runs it, and stops on the line you marked.
The :guilabel:`Call Stack` view shows how the program got there, for example
from ``MAIN`` into a function block.

The project must run exactly one program instance, so a project whose tasks
call several programs cannot be debugged yet.

-------------------------------------------
If the Session Does Not Start
-------------------------------------------

- :doc:`/reference/editor/problems/E0008` — the open project does not list the
  file. Open the folder that holds the :file:`.sln` or :file:`.plcproj` itself,
  not one above it.
- :doc:`/reference/editor/problems/E0006` — the project does not compile. Fix
  the problems first; see :doc:`check-twincat-projects`.

-------------------------------------------
See Also
-------------------------------------------

- :doc:`/how-to-guides/getting-started/debug-a-program` — stepping, inspecting
  variables and stepping by scan cycle
- :doc:`/reference/editor/debugging` — every debug action and launch attribute
- :doc:`run-twincat-projects` — run the project from the command line
