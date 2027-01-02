=======================
BCD_TO_INT / INT_TO_BCD
=======================

Convert between Binary-Coded Decimal (BCD) encoded bit strings and
integer values.

Signature
---------

``BCD_TO_INT``:

.. code-block:: text

           ┌─────────────┐
       IN ─┤  BCD_TO_INT ├─ OUT
           └─────────────┘

.. code-block:: text

   FUNCTION BCD_TO_INT : ANY_INT
     VAR_INPUT
       IN : ANY_BIT;
     END_VAR
   END_FUNCTION

``BCD_TO_INT`` accepts ``BYTE``, ``WORD``, ``DWORD``, ``LWORD`` for
*IN*; the return type is the corresponding unsigned integer (``USINT``,
``UINT``, ``UDINT``, ``ULINT``).

``INT_TO_BCD``:

.. code-block:: text

           ┌─────────────┐
       IN ─┤  INT_TO_BCD ├─ OUT
           └─────────────┘

.. code-block:: text

   FUNCTION INT_TO_BCD : ANY_BIT
     VAR_INPUT
       IN : ANY_INT;
     END_VAR
   END_FUNCTION

``INT_TO_BCD`` accepts an integer of any width for *IN*; the return type
is the bit string of the same width (``BYTE``, ``WORD``, ``DWORD``,
``LWORD``).

Typed forms
^^^^^^^^^^^

Each pairing of a bit string with an unsigned integer also has a typed
function of its own, which takes and returns the types its name says:

.. list-table::
   :header-rows: 1
   :widths: 40 30 30
   :align: left

   * - Name
     - IN
     - Return value
   * - ``<BIT>_BCD_TO_<UINT>``, such as ``WORD_BCD_TO_UINT``
     - ``<BIT>``: ``BYTE``, ``WORD``, ``DWORD`` or ``LWORD``
     - ``<UINT>``: ``USINT``, ``UINT``, ``UDINT`` or ``ULINT``
   * - ``<UINT>_TO_BCD_<BIT>``, such as ``UINT_TO_BCD_WORD``
     - ``<UINT>``: ``USINT``, ``UINT``, ``UDINT`` or ``ULINT``
     - ``<BIT>``: ``BYTE``, ``WORD``, ``DWORD`` or ``LWORD``

There are 32 typed functions, every bit string with every unsigned integer
in both directions. IEC 61131-3 defines them only for the unsigned integers,
so there is no signed form such as ``INT_TO_BCD_WORD``.

A typed encode encodes at the width of the bit string its name says, so
``ULINT_TO_BCD_BYTE`` of 123 has more digits than its ``BYTE`` holds. A
typed decode whose value does not fit its integer keeps the low bits, as the
conversion ``<BIT>_TO_<UINT>`` does: ``LWORD_BCD_TO_USINT(LWORD#16#300)`` is
``44``, the low 8 bits of 300.

.. rubric:: Inputs (BCD_TO_INT)

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - ``IN``
     - ``ANY_BIT``
     - The BCD-encoded bit string to decode.

.. rubric:: Outputs (BCD_TO_INT)

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - Return value
     - ``ANY_INT``
     - The decoded integer value. Type is the unsigned integer corresponding to the width of IN.

.. rubric:: Inputs (INT_TO_BCD)

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - ``IN``
     - ``ANY_INT``
     - The integer value to encode. A signed value is read as unsigned at its width.

.. rubric:: Outputs (INT_TO_BCD)

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - Return value
     - ``ANY_BIT``
     - The BCD-encoded bit string. Type is the bit string corresponding to the width of IN.

Description
-----------

BCD (Binary-Coded Decimal) encodes each decimal digit in a 4-bit nibble.
For example, the decimal value ``42`` is encoded as ``0100_0010`` in BCD
(``4`` in the high nibble, ``2`` in the low nibble).

``BCD_TO_INT`` decodes a BCD-encoded bit string into its integer value.
``INT_TO_BCD`` encodes an integer value into BCD format.

Maximum values per width:

- ``BYTE``: 99
- ``WORD``: 9999
- ``DWORD``: 99999999
- ``LWORD``: 9999999999999999

``INT_TO_BCD`` reads its input's bits of its width as an unsigned integer,
so a negative value has more digits than its bit string holds: a ``SINT``
of ``-1`` reads as 255.

Input That Is Not BCD or Does Not Fit
-------------------------------------

IEC 61131-3 does not say what ``BCD_TO_INT`` does with a nibble above 9, or
what ``INT_TO_BCD`` does with a value above the maximum for its width, and
the platforms that implement them disagree. Two behavior policies select
the behavior at compile time. The ``trap`` alternatives are the default,
and the :profiles-selecting:`--policy-bcd-invalid-digit zero` selects ``zero`` and
``low-digits``; a
program written for matiec or 4diac selects its platform's alternatives
with the flags. A platform marked *observed* behaves this way in its source
code, which does not document the behavior.

``--policy-bcd-invalid-digit``
   What ``BCD_TO_INT`` and a typed decode do with a nibble above 9.

   ``trap`` *(default)*
      Halt with :doc:`/reference/runtime/problems/V4008`. truST (observed).

   ``zero``
      The whole result is 0, so ``BCD_TO_INT(BYTE#16#1A)`` is 0. matiec
      (observed), which also sets ``ENO`` to ``FALSE``.

   ``digit-value``
      The nibble counts at its value as a digit, so
      ``BCD_TO_INT(BYTE#16#1A)`` is 1 × 10 + 10 = 20. 4diac FORTE
      (observed).

``--policy-bcd-overflow``
   What ``INT_TO_BCD`` and a typed encode do with a value above the maximum
   for its width.

   ``trap`` *(default)*
      Halt with :doc:`/reference/runtime/problems/V4009`. truST (observed).

   ``low-digits``
      Keep the low digits that fit, so ``INT_TO_BCD(USINT#123)`` is
      ``BYTE#16#23`` and ``INT_TO_BCD(SINT#-1)`` is ``BYTE#16#55``. matiec
      and 4diac FORTE (observed).

Before these policies, IronPLC decoded a nibble above 9 as 0 and kept the
other digits, so ``BCD_TO_INT(BYTE#16#1A)`` was 10, and encoded the low
digits. No platform IronPLC has checked decodes that way; the nearest
alternative is ``zero``. A program compiled before these policies must be
recompiled: the VM rejects its container with
:doc:`/reference/runtime/problems/V6002`.

Example
-------

.. playground-with-program::
   :vars: bcd_val : BYTE; int_val : USINT;

   int_val := BCD_TO_INT(BYTE#16#42);  (* int_val = 42 *)
   bcd_val := INT_TO_BCD(USINT#42);    (* bcd_val = 16#42 *)
   int_val := BYTE_BCD_TO_USINT(BYTE#16#25);  (* int_val = 25 *)
   bcd_val := USINT_TO_BCD_BYTE(USINT#25);    (* bcd_val = 16#25 *)

.. include:: /includes/base-set-note.rst

See Also
--------

* :doc:`type-conversions` — other type conversion functions

References
----------

* IEC 61131-3 §2.5.1.5.1, Table 22, features 3 and 4
* `CODESYS: Operators (overview) <https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_struct_reference_operators.html>`_
* `Beckhoff TwinCAT 3: Type conversion (overview) <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/63050398781277579.html>`_
* `Fernhill SCADA: BCD_TO_INT <https://www.fernhillsoftware.com/help/iec-61131/common-elements/conversion-functions/bcd-to-integer.html>`_
* `Fernhill SCADA: INT_TO_BCD <https://www.fernhillsoftware.com/help/iec-61131/common-elements/conversion-functions/integer-to-bcd.html>`_
