==============
System Uptime
==============

Implicit global variables that expose the VM's monotonic uptime counter.

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Not part of the standard (language extension)
   * - **Support**
     - Supported (requires ``--allow-system-uptime-global``)

Variables
---------

.. list-table::
   :header-rows: 1
   :widths: 30 15 55

   * - Variable
     - Type
     - Description
   * - ``__SYSTEM_UP_TIME``
     - ``TIME``
     - Milliseconds since VM start (wraps at ~24.8 days)
   * - ``__SYSTEM_UP_LTIME``
     - ``LTIME``
     - Milliseconds since VM start (effectively never wraps)

Description
-----------

``__SYSTEM_UP_TIME`` and ``__SYSTEM_UP_LTIME`` are implicit global variables
that the VM updates before each scan round. They contain the number of
milliseconds elapsed since the VM started, providing a monotonic uptime
counter.

Both variables are updated simultaneously and hold identical values within
the same scan round. All tasks in a scan round observe the same uptime.

``__SYSTEM_UP_TIME`` uses ``TIME`` (32-bit signed integer of milliseconds)
and wraps at approximately 24.8 days. Elapsed-duration subtraction
(``current - previous``) produces correct results as long as the interval
is under ~24.8 days, which covers all practical timer use cases.

``__SYSTEM_UP_LTIME`` uses ``LTIME`` (64-bit signed integer of milliseconds)
and effectively never wraps (~292 million years).

**Epoch and restart behavior:**

- Both variables start at 0 when the VM starts
- If the VM is stopped and restarted, the timer resets to 0

Enabling
--------

System uptime variables are an IronPLC extension and must be explicitly enabled:

.. code-block:: shell

   ironplcc check --allow-system-uptime-global main.st

.. |flag| replace:: ``--allow-system-uptime-global``
.. include:: /includes/enabled-by-flag.rst

The :doc:`codesys </reference/base-sets/codesys>` and
:doc:`twincat </reference/base-sets/twincat>` base sets enable them too.

Usage
-----

Access the system uptime variables using ``VAR_EXTERNAL``:

.. code-block:: text

   PROGRAM main
   VAR_EXTERNAL
       __SYSTEM_UP_TIME : TIME;
   END_VAR
   VAR
       elapsed : TIME;
   END_VAR
       elapsed := __SYSTEM_UP_TIME;
   END_PROGRAM

The ``codesys`` and ``twincat`` :doc:`base sets </reference/base-sets/index>`
declare a function ``TIME()`` that returns ``__SYSTEM_UP_TIME``.

See Also
--------

- :doc:`/explanation/enabling-dialects-and-features` -- enabling language extensions
