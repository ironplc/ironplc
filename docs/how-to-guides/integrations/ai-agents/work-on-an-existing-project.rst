============================================
Work on an Existing Project with an AI Agent
============================================

This guide shows you how to let an AI agent check a project you have on
disk, such as a TwinCAT solution, with IronPLC. The agent gets the same
answer as :program:`ironplcc`, including for the vendor libraries the
project references.

--------------------------------------
Prerequisites
--------------------------------------

- An agent connected to IronPLC's MCP server. See
  :doc:`write-plc-programs-with-an-ai-agent`.

- A project on the same computer as the server.

--------------------------------------
Allow the Project's Folder
--------------------------------------

The server reads none of your files until you allow the folder they are
in. Add ``--allow-dir`` and the folder to the ``ironplc`` entry of your
agent's configuration:

.. code-block:: json

   {
     "mcpServers": {
       "ironplc": {
         "command": "ironplcmcp",
         "args": ["--allow-dir", "C:\\Projects\\Machine"]
       }
     }
   }

Restart the agent so that it starts the server again.

Name the folder that holds everything the project uses. If its project
files name files in a folder beside it, allow that folder too, by
repeating ``--allow-dir``.

.. hint::
   The server only reads the folders, and never changes your files. The
   agent makes edits with its own tools, under its own permissions.

--------------------------------------
Check the Project
--------------------------------------

Ask the agent to check the project, and name its profile. For example:

.. code-block:: text

   Check the TwinCAT solution C:\Projects\Machine\Machine.sln with
   IronPLC, using the twincat profile. Explain each kind of problem
   before you change anything.

The agent passes the path to IronPLC's ``check`` tool, which finds the
project's files and libraries from the solution.

Two projects that depend on each other, such as a library and the project
that uses it, are checked together. Ask the agent to check both paths in
one call.

--------------------------------------
Resolve a Missing Library
--------------------------------------

A reference to a library that IronPLC does not bundle is reported as
:doc:`P6011 </reference/compiler/problems/P6011>`. If you have the
library's source, allow its folder and have the agent check it together
with your project. If your project uses nothing from the library, tell the
agent to ignore it by name.

.. include:: /includes/ignore-library-risk.rst

--------------------------------------
See Also
--------------------------------------

- :doc:`/reference/mcp/ironplcmcp` — the server's options
- :doc:`/reference/mcp/tools` — the inputs of each tool
- :doc:`/how-to-guides/coming-from/twincat/check-twincat-projects` —
  check the same project on the command line
- :doc:`/reference/compatibility-libraries/index` — the vendor libraries
  IronPLC bundles
