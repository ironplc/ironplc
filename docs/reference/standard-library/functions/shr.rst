===
SHR
===

Shifts a bit string right by a specified number of positions.

Signature
---------

.. code-block:: text

           ┌─────────┐
       IN ─┤         │
           │   SHR   ├─ OUT
        N ─┤         │
           └─────────┘

.. code-block:: text

   FUNCTION SHR : ANY_BIT
     VAR_INPUT
       IN : ANY_BIT;
       N  : ANY_INT;
     END_VAR
   END_FUNCTION

.. include:: ../../../includes/bit-shift-input-types.rst

.. rubric:: Inputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - ``IN``
     - ``ANY_BIT``
     - The bit string to shift.
   * - ``N``
     - ``ANY_INT``
     - Number of positions to shift right.

.. rubric:: Outputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - Return value
     - ``ANY_BIT``
     - IN shifted right by N positions, with zeros filled in on the left. Same type as IN.

Description
-----------

Shifts the bit string *IN* right by *N* positions. Vacated positions
on the left are filled with zeros. Bits shifted beyond the rightmost
position are discarded.

Shifting a Negative Integer
---------------------------

Shifting an integer is an extension. On some platforms the result of
``SHR`` for a negative integer depends on the processor, so a behavior policy
selects it at compile time.

``--policy-shr-negative``
   What ``SHR`` does when *IN* is a negative integer.

   ``trap`` *(default)*
      Halt with :doc:`/reference/runtime/problems/V4011`.

   ``sign-fill``
      Fill the vacated positions with the sign bit, so ``SHR(INT#-8, 1)`` is
      ``-4``. The :profiles-selecting:`--policy-shr-negative sign-fill` select this
      alternative, because the OSCAT library, written for those platforms,
      depends on it. A processor that fills with zeros gives another result;
      select ``trap`` to find each such shift.

Example
-------

.. playground-with-program::
   :vars: result : WORD;

   result := SHR(WORD#16#FF00, 8);        (* result = 16#00FF *)

.. include:: /includes/base-set-note.rst

See Also
--------

* :doc:`shl` — shift left
* :doc:`ror` — rotate right
* :doc:`rol` — rotate left

References
----------

* IEC 61131-3 §2.5.1.5.6
* `CODESYS: SHR <https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_operator_shr.html>`_
* `Beckhoff TwinCAT 3: SHR <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528939915.html>`_
* `Fernhill SCADA: SHR <https://www.fernhillsoftware.com/help/iec-61131/common-elements/bitshift-functions/shift-right.html>`_
