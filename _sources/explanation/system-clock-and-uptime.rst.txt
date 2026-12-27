=======================
System Clock and Uptime
=======================

Many programs need to know the current date/time (e.g. January 2, 2025 at 14:50 UTC)
and/or how long the program has been running (e.g. 2 days, 3 hours, 22 minutes, ...).

Time is an essential part of PLC programming. After all, PLC programs
run on a timed scan cycle and IEC 61131-3 defines multiple data types to represent
dates, times, and durations. However, IEC 61131-3 does not define how to get access
to either the system clock or the system uptime. Therefore, vendors offer different
mechanisms for programs to query the system clock and update.

-----------------------
System Clock on IronPLC
-----------------------

This section is still TODO.

------------------------
System Uptime on IronPLC
------------------------

When enabled, IronPLC updates the system update into two variables each scan cycle and before
any task runs. The default name of these variables  are ``__SYSTEM_UP_TIME`` and
``__SYSTEM_UP_LTIME``.

These variables are specific to IronPLC so you must enable this feature
using ``--allow-system-uptime-global``, or a profile that enables this feature. See
:doc:`/explanation/enabling-dialects-and-features` for more information about dialects and feature flags.

When enabled, you can write programs that directly reference these variables as external variables,
for example:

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

------------------------------
The Vendor Function ``TIME()``
------------------------------

CODESYS, TwinCAT and RuSTy each have a function ``TIME()``, which is not part
of IEC 61131-3. IronPLC provides it with the profile of each, so code that
calls it needs no change:

.. list-table::
   :header-rows: 1
   :widths: 20 40 40

   * - Profile
     - What the vendor documents
     - What IronPLC returns
   * - ``codesys``
     - The time since the system started
     - The system uptime
   * - ``twincat``
     - A time with no fixed starting point, for measuring intervals
     - The system uptime
   * - ``rusty``
     - The time since midnight
     - The time since midnight, UTC

The value does not change during a scan. See
:doc:`/reference/base-sets/codesys`, :doc:`/reference/base-sets/twincat` and
:doc:`/reference/base-sets/rusty` for what happens when it wraps.

.. note::

   Earlier versions of IronPLC did not have ``TIME()``, and this page said to
   declare a ``FUNCTION TIME`` that returns ``__SYSTEM_UP_TIME``. With these
   profiles that declaration is now a duplicate
   (:doc:`P4016 </reference/compiler/problems/P4016>`). Delete it. With the
   ``rusty`` profile the result also changes, from the uptime to the time
   since midnight.

-----------
Clock Drift
-----------

This section is still TODO.

--------
See Also
--------

:doc:`/explanation/enabling-dialects-and-features`
:doc:`/reference/extension-library/variables/system-uptime`

:doc:`/reference/extension-library/variables/system-time-of-day`
