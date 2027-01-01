=============
Tc2_Utilities
=============

Compatibility library for Beckhoff's TwinCAT 3 ``Tc2_Utilities`` PLC
library: utility and formatting functions and data types. Activated by a project
reference or ``--library Tc2_Utilities``.

The library needs :doc:`Tc2_System <tc2-system>` activated too, because its
functions use ``T_MaxString``. Under the ``twincat`` profile it also needs
``Tc2_Standard``, for the string functions its functions call. Reference all
three, as TwinCAT projects that use ``Tc2_Utilities`` do. Without them,
``check`` reports problems inside the library's own source.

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
   * - ``BYTE_TO_HEXSTR``
     - ``BYTE_TO_HEXSTR(in : BYTE, iPrecision : INT, bLoCase : BOOL := FALSE) : T_MaxString``
     - Formats *in* as hexadecimal digits. See *Hexadecimal formatting*
       below.
   * - ``WORD_TO_HEXSTR``
     - ``WORD_TO_HEXSTR(in : WORD, iPrecision : INT, bLoCase : BOOL := FALSE) : T_MaxString``
     - Formats *in* as hexadecimal digits.
   * - ``DWORD_TO_HEXSTR``
     - ``DWORD_TO_HEXSTR(in : DWORD, iPrecision : INT, bLoCase : BOOL) : T_MaxString``
     - Formats *in* as hexadecimal digits.
   * - ``LWORD_TO_HEXSTR``
     - ``LWORD_TO_HEXSTR(in : LWORD, iPrecision : INT, bLoCase : BOOL) : T_MaxString``
     - Formats *in* as hexadecimal digits.
   * - ``F_LTrim``
     - ``F_LTrim(in : T_MaxString) : T_MaxString``
     - Returns *in* without its leading spaces. Only the space character
       is removed; tabs, line breaks and no-break spaces are kept.
   * - ``F_RTrim``
     - ``F_RTrim(in : T_MaxString) : T_MaxString``
     - Returns *in* without its trailing spaces, as ``F_LTrim`` does for
       leading ones.
   * - ``F_ToLCase``
     - ``F_ToLCase(in : T_MaxString) : T_MaxString``
     - Returns *in* with each upper-case letter of Windows code page 1252
       (``A``–``Z``, ``À``–``Þ`` except ``×``, ``Š``, ``Œ``, ``Ž``,
       ``Ÿ``) replaced by its lower case. Other characters are unchanged.
   * - ``F_ToUCase``
     - ``F_ToUCase(in : T_MaxString) : T_MaxString``
     - The reverse of ``F_ToLCase``: each lower-case letter that has an
       upper case in code page 1252 is replaced by it. ``ß`` and ``µ``
       are unchanged.

The formal parameter names (``in``, ``iPrecision``, ``bRound``,
``bLoCase``) match the vendor's documented names. TwinCAT's
``GLOBAL_SBCS_TABLE``, which switches ``F_ToLCase`` and ``F_ToUCase`` to
code page 1250, is not provided.

Hexadecimal formatting
~~~~~~~~~~~~~~~~~~~~~~

The ``*_TO_HEXSTR`` functions write the hexadecimal digits of *in* from its
highest non-zero digit:

* *iPrecision* is the minimum number of digits. Zeros are added on the left
  up to that number; a longer result is not cut. A negative *iPrecision*
  counts as ``0``, and one above ``255`` counts as ``255``.
* A value of ``0`` has no significant digits, so ``0`` with an *iPrecision*
  of ``0`` gives ``''``.
* *bLoCase* ``FALSE`` gives the letters ``A``–``F``, ``TRUE`` gives
  ``a``–``f``. When *bLoCase* is left out, the letters are upper case.
* There is no prefix: add ``16#`` or ``0x`` with ``CONCAT`` if you want one.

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

   text := CONCAT(STR1 := '0x', STR2 := WORD_TO_HEXSTR(in := 16#2A, iPrecision := 4, bLoCase := FALSE));
   (* text = '0x002A' *)

.. code-block::

   name := F_LTrim(in := F_RTrim(in := '  Motor 1  '));
   (* name = 'Motor 1' *)
   key := F_ToLCase(in := name);
   (* key = 'motor 1' *)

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
