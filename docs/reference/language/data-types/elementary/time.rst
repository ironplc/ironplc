====
TIME
====

Duration value representing an interval of time.

.. list-table::
   :widths: 30 70

   * - **Size**
     - 32 bits (millisecond resolution)
   * - **Default**
     - ``T#0s``
   * - **Range**
     - about ±24.8 days, or 0 to about 49.7 days (see `Storage`_)
   * - **IEC 61131-3**
     - Section 2.3.1
   * - **Support**
     - Supported

Supported units: days (``d``), hours (``h``), minutes (``m``),
seconds (``s``), milliseconds (``ms``). Units are case-insensitive,
so ``T#5S`` and ``T#5s`` are equivalent. The prefix ``T#`` (or
``TIME#``) is likewise case-insensitive.

A ``TIME`` counts whole milliseconds, so a literal with a part finer than a
millisecond, such as ``T#1.5ms``, is not a value the type holds. It is
reported as :doc:`P2052 </reference/compiler/problems/P2052>` rather than cut
to ``T#1ms``.

.. include:: ../../../../includes/sub-millisecond-units.rst

Storage
-------

A ``TIME`` is a 32-bit count of milliseconds. Platforms disagree on whether
the count is signed, so the behavior policy ``--policy-time-storage`` selects
it:

.. list-table::
   :header-rows: 1
   :widths: 20 35 45

   * - Alternative
     - Range
     - Selected by
   * - ``signed-ms``
     - ``T#-24d20h31m23s648ms`` to ``T#24d20h31m23s647ms``
     - the default, and the ``iec61131-3-ed2``, ``iec61131-3-ed3``
       and ``oip`` profiles, as Siemens S7 stores it
   * - ``unsigned-ms``
     - ``T#0ms`` to ``T#49d17h2m47s295ms``
     - the ``twincat``, ``codesys`` and ``rusty`` profiles, as TwinCAT
       documents it

A literal outside the selected range is reported as
:doc:`P2039 </reference/compiler/problems/P2039>`. The timers
:doc:`/reference/standard-library/function-blocks/ton`,
:doc:`/reference/standard-library/function-blocks/tof` and
:doc:`/reference/standard-library/function-blocks/tp` read their ``PT`` as
the policy says. Use :doc:`ltime` for a longer interval.

Literals
--------

.. code-block::

   T#100ms
   T#2s
   T#-500ms
   TIME#5S

Example
-------

.. playground-with-program::
   :vars: duration : TIME;

   duration := T#2s;

See Also
--------

- :doc:`ltime` — 64-bit duration (Edition 3)
- :doc:`/reference/standard-library/function-blocks/ton` — on-delay timer
- :doc:`/reference/standard-library/function-blocks/tof` — off-delay timer
- :doc:`/reference/standard-library/function-blocks/tp` — pulse timer
- :doc:`date` — calendar date
- :doc:`time-of-day` — time of day
