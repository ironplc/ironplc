===
oip
===

The base set of the experimental ``oip`` profile: the standard functions and
function blocks that the Open Industry Project (OIP) documents for its own
Structured Text engine. Select it with ``--profile oip``, or with
``--base-set oip`` under any profile. See
:doc:`/reference/compiler/oip-profile` for the profile.

What It Leaves Out
------------------

It starts from the standard functions and function blocks of IEC 61131-3
Edition 3, and leaves out:

* the conversions between a calendar type and a number or a bit string, such
  as ``DATE_TO_DINT`` and ``UDINT_TO_TOD``, which OIP refuses. The conversions
  of ``TIME`` and ``LTIME``, such as ``TIME_TO_DINT``, stay;
* ``ATAN2``, ``CTU_INT``, ``CTD_INT`` and ``CTUD_INT``;
* ``AND``, ``OR``, ``XOR``, ``NOT`` and ``MOD`` as functions. They work as
  operators.

A call to one of these is :doc:`P4017 </reference/compiler/problems/P4017>`.

What IronPLC Does Not Have
--------------------------

OIP also has these, which IronPLC does not declare under any profile:

* the function blocks ``RTC``, ``SEMA`` and ``MUTEX``, and the functions that
  lock and release them;
* ``ASSERT``, ``IS_VALID``, ``IS_VALID_BCD``, ``LEN_MAX``, ``LEN_CODE_UNIT``
  and ``DAY_OF_WEEK``;
* ``MULTIME`` and ``DIVTIME``. Use ``MUL_TIME`` and ``DIV_TIME``;
* the functions that build a date or time from its parts, such as
  ``CONCAT_DATE`` and ``CONCAT_TOD``;
* the short conversions, such as ``TO_INT``, and the typed truncations, such
  as ``TRUNC_INT``;
* ``UINT_TO_BCD`` and ``BCD_TO_UINT``. Name the width instead, as in
  ``UINT_TO_BCD_WORD`` and ``WORD_BCD_TO_UINT``;
* the conversions between a string and an array of ``BYTE``.

Conversions from STRING
-----------------------

.. include:: ../../includes/string-to-num-ignore-trailing.rst

Independence
------------

IronPLC is not a product of, affiliated with, or endorsed by the Open Industry
Project.

See Also
--------

* :doc:`index` — the other base sets
* :doc:`/reference/compiler/oip-profile` — the profile that selects this one
