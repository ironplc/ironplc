=====
rusty
=====

The base set of the ``rusty`` profile: the standard functions and function
blocks that RuSTy provides, from its built-in functions and its standard
library, ``iec61131std``. Select it with ``--profile rusty``, or with
``--base-set rusty`` under any profile.

What It Leaves Out
------------------

It starts from the standard functions and function blocks of IEC 61131-3
Edition 3, ``ATAN2`` and the ``CTU_INT``, ``CTD_INT`` and ``CTUD_INT``
counters among them, and leaves out:

* the conversions from a date or time type to a number, a bit string or a
  ``STRING``, such as ``TIME_TO_DINT``, ``DT_TO_DWORD`` and
  ``TIME_TO_STRING``;
* the conversions from a number or a bit string to a date or time type, such
  as ``DWORD_TO_DT``. The conversions to ``TIME`` and ``LTIME``, such as
  ``DINT_TO_TIME``, stay;
* the BCD conversions, such as ``BCD_TO_INT`` and ``UINT_TO_BCD_WORD``;
* ``CONCAT_DATE_TOD``;
* ``SINT_TO_STRING`` and ``WORD_TO_STRING``. Convert to a wider type first:
  ``DINT_TO_STRING(SINT_TO_DINT(x))``.

A call to one of these is :doc:`P4017 </reference/compiler/problems/P4017>`.
To use them in a program written for RuSTy, pass
``--base-set iec61131-3-ed3``.

Declared as RuSTy Declares It
-----------------------------

.. list-table::
   :header-rows: 1
   :widths: 25 35 40

   * - Name
     - Signature
     - Differs from IEC 61131-3
   * - ``TRUNC``
     - ``TRUNC(IN : LREAL) : DINT``
     - IEC 61131-3's returns any integer. A ``REAL`` argument converts to
       ``LREAL``. To store the result in a smaller integer, call a conversion
       function such as ``DINT_TO_INT``, or pass
       ``--allow-implicit-integer-conversion``.

RuSTy's built-in functions take some operands that IEC 61131-3's do not, such
as a ``REAL`` operand of ``MOD``. IronPLC declares those functions as IEC
61131-3 does.

Functions
---------

Besides the standard functions, the base set declares this one.

.. list-table::
   :header-rows: 1
   :widths: 25 30 45

   * - Name
     - Signature
     - Description
   * - ``TIME``
     - ``TIME() : TIME``
     - The time since midnight, UTC.

Every call in one scan returns the same value, so a loop that waits for
``TIME()`` to change never ends. At midnight ``TIME()`` starts again at zero,
so an interval measured across midnight comes out a day short, as a negative
time. To measure an interval that may cross midnight, use a timer such as
``TON``, or read ``__SYSTEM_UP_TIME``.

RuSTy's manual does not say which time zone's midnight it means. IronPLC uses
UTC, which the manual uses for dates.

``TIME`` reads
:doc:`__SYSTEM_TIME_OF_DAY </reference/extension-library/variables/system-time-of-day>`,
so a program that selects this base set has that variable.

Conversions from STRING
-----------------------

``STRING_TO_<number>`` converts only a string that is one literal, as the
default does, and a string that is not converts to 0. The profile selects
``reject`` and ``zero`` (see
:ref:`String to Numeric Policies <string-to-numeric-policies>`).

Independence
------------

IronPLC is not a product of, affiliated with, or endorsed by the RuSTy
project.

See Also
--------

* :doc:`index` — the other base sets
* `RuSTy: standard library <https://plc-lang.github.io/rusty/user/reference/standard-library.html>`_
* `RuSTy: built-in functions <https://plc-lang.github.io/rusty/user/reference/built-in-functions.html>`_
