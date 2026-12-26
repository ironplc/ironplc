==================
System Time of Day
==================

An implicit global variable that holds the time since midnight.

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Not part of the standard (language extension)
   * - **Support**
     - Supported (requires ``--allow-system-time-of-day-global``)

Variables
---------

.. list-table::
   :header-rows: 1
   :widths: 30 15 55

   * - Variable
     - Type
     - Description
   * - ``__SYSTEM_TIME_OF_DAY``
     - ``TIME_OF_DAY``
     - Time since midnight UTC, in milliseconds

Description
-----------

The VM updates ``__SYSTEM_TIME_OF_DAY`` before each scan round, together with
the :doc:`system uptime <system-uptime>`. Every task in a scan round sees the
same value. At midnight it starts again at ``TOD#00:00:00``.

:program:`ironplcvm` reads the computer's clock once, when the program
starts, and advances the time of day with the uptime from there. A later
adjustment of the computer's clock has no effect until the program restarts.

Tools that simulate time start the program at midnight, so that every run
gives the same result. These are the playground, the debugger, running a
program from the editor, and the MCP server.

Enabling
--------

The variable is an IronPLC extension and must be explicitly enabled:

.. code-block:: shell

   ironplcc check --allow-system-time-of-day-global main.st

.. |flag| replace:: ``--allow-system-time-of-day-global``
.. include:: /includes/enabled-by-flag.rst

The :doc:`rusty </reference/base-sets/rusty>` base set enables it too.

Usage
-----

.. code-block:: text

   PROGRAM main
   VAR
       night : BOOL;
   END_VAR
       night := __SYSTEM_TIME_OF_DAY < TOD#06:00:00;
   END_PROGRAM

See Also
--------

- :doc:`/explanation/system-clock-and-uptime` -- how programs read time
- :doc:`/explanation/enabling-dialects-and-features` -- enabling language extensions
