===========
TIME_OF_DAY
===========

Time of day value.

.. list-table::
   :widths: 30 70

   * - **Size**
     - 32 bits (millisecond resolution)
   * - **Default**
     - ``TOD#00:00:00``
   * - **IEC 61131-3**
     - Section 2.3.1
   * - **Support**
     - Supported

A time of day is stored as a count of milliseconds since midnight. The seconds
of a literal may have a fraction: ``TOD#10:00:00.250`` is 250 milliseconds past
ten. A fraction finer than a millisecond is not a time of day the type holds:
``TOD#10:00:00.0009`` is reported as :doc:`P2052 </reference/compiler/problems/P2052>` rather than
cut to ``TOD#10:00:00``.

Literals
--------

.. code-block::

   TOD#14:30:00
   TIME_OF_DAY#08:00:00
   TOD#23:59:59.999

.. include:: ../../../../includes/daytime-without-seconds.rst

Example
-------

.. playground-with-program::
   :vars: shift_start : TIME_OF_DAY; now : TIME_OF_DAY; started : BOOL;

   shift_start := TOD#08:00:00;
   now := TOD#09:30:00;
   started := now > shift_start;  (* started = TRUE *)

See Also
--------

- :doc:`ltime-of-day` — 64-bit time of day (Edition 3)
- :doc:`date` — calendar date
- :doc:`date-and-time` — combined date and time
- :doc:`time` — duration
