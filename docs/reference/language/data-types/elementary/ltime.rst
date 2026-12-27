=====
LTIME
=====

64-bit duration value representing an interval of time.

.. include:: ../../../../includes/requires-edition3.rst

.. list-table::
   :widths: 30 70

   * - **Size**
     - 64 bits (nanosecond resolution)
   * - **Range**
     - about ±292 years, or 0 to about 584 years (see `Storage`_)
   * - **Default**
     - ``LTIME#0s``
   * - **IEC 61131-3**
     - Section 2.3.1 (Edition 3)
   * - **Support**
     - Supported (:doc:`Edition 3 </reference/language/edition-support>`)

Example
-------

.. playground-with-program::
   :profile: iec61131-3-ed3
   :vars: a : LTIME; b : LTIME; c : LTIME;

   a := LTIME#1h;
   b := LTIME#30m;
   c := a + b;  (* c = LTIME#1h30m *)

An ``LTIME`` accepts a ``T#`` literal, which widens, but a ``TIME`` does not
accept an ``LTIME#`` one — that narrows, and is reported as
:doc:`P4022 </reference/compiler/problems/P4022>`.

Storage
-------

An ``LTIME`` is a 64-bit count of nanoseconds. Platforms disagree on
whether the count is signed, so the behavior policy
``--policy-ltime-storage`` selects it:

.. list-table::
   :header-rows: 1
   :widths: 20 35 45

   * - Alternative
     - Range
     - Selected by
   * - ``signed-ns``
     - ``LTIME#-106751d23h47m16s854.775808ms`` to
       ``LTIME#106751d23h47m16s854.775807ms``, about ±292 years
     - the default, and the ``iec61131-3-ed2``, ``iec61131-3-ed3``
       and ``oip`` profiles, as IEC 61131-3 Edition 3 and Siemens S7 store it
   * - ``unsigned-ns``
     - ``LTIME#0ms`` to ``LTIME#213503d23h34m33s709.551615ms``, about
       584 years
     - the ``twincat``, ``codesys`` and ``rusty`` profiles, as TwinCAT is
       observed to store it

A literal outside the selected range is reported as
:doc:`P2039 </reference/compiler/problems/P2039>`. A :doc:`time`, which
counts milliseconds, is multiplied by one million when it is widened to an
``LTIME``, so the value does not change. ``LTIME_TO_LINT`` and the other
conversions to an integer give the count of nanoseconds.

Literals
--------

.. code-block::

   LTIME#100ms
   LTIME#5s
   LTIME#2h
   ltime#-500ms

Supported units: days (``d``), hours (``h``), minutes (``m``),
seconds (``s``), milliseconds (``ms``). Units are case-insensitive,
so ``LTIME#5S`` and ``LTIME#5s`` are equivalent. The prefix is likewise
case-insensitive.

.. include:: ../../../../includes/sub-millisecond-units.rst

See Also
--------

- :doc:`time` — 32-bit duration
- :doc:`/reference/standard-library/function-blocks/ton` — on-delay timer
- :doc:`/reference/standard-library/function-blocks/tof` — off-delay timer
- :doc:`/reference/standard-library/function-blocks/tp` — pulse timer
- :doc:`/reference/compiler/problems/P0010` — error when Edition 3 flag is missing
