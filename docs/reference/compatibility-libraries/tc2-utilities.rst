=============
Tc2_Utilities
=============

Compatibility library for Beckhoff's TwinCAT 3 ``Tc2_Utilities`` PLC
library: utility and formatting functions and data types. Activated by a project
reference or ``--library Tc2_Utilities``.

Functions
---------

.. list-table::
   :header-rows: 1
   :widths: 25 30 45

   * - Name
     - Signature
     - Description
   * - ``LREAL_TO_FMTSTR``
     - ``LREAL_TO_FMTSTR(in : LREAL, iPrecision : INT, bRound : BOOL) : STRING``
     - Formats *in* as a fixed-point decimal string with *iPrecision*
       digits after the decimal point (clamped to 0..15). When *bRound*
       is ``TRUE`` the last place is rounded (half away from zero);
       when ``FALSE`` it is truncated toward zero. Values that cannot be
       rendered (NaN, infinities, magnitudes of 2\ :sup:`63` or more)
       return an empty string.

The formal parameter names (``in``, ``iPrecision``, ``bRound``) match
the vendor's documented names.

Data Types
----------

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Name
     - Description
   * - ``TIMESTRUCT``
     - A calendar date and time broken into eight ``WORD`` members, in
       this order: ``wYear``, ``wMonth``, ``wDayOfWeek``, ``wDay``,
       ``wHour``, ``wMinute``, ``wSecond``, ``wMilliseconds``. Every
       member starts at ``0``; no range is checked on assignment. The
       type can also be written ``Tc2_Utilities.TIMESTRUCT`` when
       qualified type names are allowed.

Examples
--------

.. code-block::

   text := LREAL_TO_FMTSTR(in := 3.14159, iPrecision := 2, bRound := TRUE);
   (* text = '3.14' *)

.. code-block::

   VAR
       stamp : TIMESTRUCT := (wYear := 2026, wMonth := 12, wDay := 11);
   END_VAR

Independence
------------

.. include:: ../../includes/compat-library-independence.rst

See Also
--------

* :doc:`index` — how compatibility libraries are activated
* `Beckhoff Information System <https://infosys.beckhoff.com/>`_ — the
  vendor documentation this interface reproduces (TwinCAT 3 → PLC
  libraries → Tc2_Utilities)
