============================================
Work on an Existing Project with an AI Agent
============================================

This guide shows you how to let an AI agent check a project you have on
disk with IronPLC. The agent gets the same answer as :program:`ironplcc`,
including for the vendor libraries the project references.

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

Name the folder that holds everything the project uses, including its
:doc:`configuration file </reference/compiler/project-configuration>` if
it has one. If its project files name files in a folder beside it, allow
that folder too, by repeating ``--allow-dir``.

.. hint::
   The server only reads the folders, and never changes your files. The
   agent makes edits with its own tools, under its own permissions.

--------------------------------------
Check the Project
--------------------------------------

Ask the agent to check the project. For example:

.. code-block:: text

   Check the project in C:\Projects\Machine with IronPLC. Explain each
   kind of problem before you change anything.

The agent passes the path to IronPLC's ``check`` tool, which finds the
project's files, libraries and options.

Two projects that depend on each other, such as a library and the project
that uses it, are checked together. Ask the agent to check both paths in
one call.

--------------------------------------
See Also
--------------------------------------

- :doc:`/reference/mcp/ironplcmcp` — the server's options
- :doc:`/reference/mcp/tools` — the inputs of each tool
- :doc:`/reference/compiler/project-configuration` — keep a project's
  options in a file that every IronPLC tool reads
- :doc:`/reference/compatibility-libraries/index` — the vendor libraries
  IronPLC bundles
