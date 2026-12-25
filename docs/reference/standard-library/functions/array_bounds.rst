=========================
LOWER_BOUND / UPPER_BOUND
=========================

Return the lower or upper bound of one dimension of a
:ref:`variable-length array <variable-length-arrays>` parameter.

Signature
---------

.. code-block:: text

           ┌───────────────┐
      ARR ─┤  LOWER_BOUND  ├─ OUT
      DIM ─┤               │
           └───────────────┘

.. code-block:: text

   FUNCTION LOWER_BOUND : DINT
     VAR_INPUT
       ARR : ANY;
       DIM : ANY_INT;
     END_VAR
   END_FUNCTION

``UPPER_BOUND`` has the same signature.

.. rubric:: Inputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - ``ARR``
     - ``ANY``
     - A variable-length array parameter, such as one declared
       ``ARRAY[*] OF INT``.
   * - ``DIM``
     - ``ANY_INT``
     - An integer literal that numbers a dimension of *ARR*, starting at 1.

.. rubric:: Outputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - Return value
     - ``DINT``
     - The lower or upper bound of dimension *DIM* of the array that was
       passed.

Description
-----------

A variable-length array takes the bounds of the array a caller passes for it.
``LOWER_BOUND`` and ``UPPER_BOUND`` give those bounds, so that a function,
function block or method can visit each element. Any other argument is error
:doc:`P4128 </reference/compiler/problems/P4128>`.

IronPLC checks calls of these functions but does not compile them yet.

IEC 61131-3 has both functions since Edition 3. Without the flag that enables
them, their names are ordinary names a program may give functions of its own.

.. |flag| replace:: ``--allow-variable-length-arrays``
.. include:: /includes/enabled-by-flag.rst

Example
-------

.. code-block::

   FUNCTION Sum : DINT
     VAR_IN_OUT
       values : ARRAY[*] OF INT;
     END_VAR
     VAR
       i : DINT;
     END_VAR
     FOR i := LOWER_BOUND(values, 1) TO UPPER_BOUND(values, 1) DO
       Sum := Sum + values[i];
     END_FOR;
   END_FUNCTION

See Also
--------

* :doc:`/reference/language/data-types/derived/array-types` — array types

References
----------

* `CODESYS: ARRAY <https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_datatype_array.html>`_
* `Beckhoff TwinCAT 3: ARRAY <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/8825257611.html>`_
