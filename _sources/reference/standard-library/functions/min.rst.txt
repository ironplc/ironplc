===
MIN
===

Returns the smallest of two or more inputs.

Signature
---------

.. code-block:: text

            ┌─────────┐
       IN1 ─┤         │
            │   MIN   ├─ OUT
       IN2 ─┤         │
            └─────────┘

.. code-block:: text

   FUNCTION MIN : ANY_ELEMENTARY
     VAR_INPUT
       IN1 : ANY_ELEMENTARY;
       IN2 : ANY_ELEMENTARY;
       (* ... INn ... *)
     END_VAR
   END_FUNCTION

.. include:: ../../../includes/ordered-selection-input-types.rst

.. include:: ../../../includes/widest-input-return-type.rst

.. rubric:: Inputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - ``IN1``
     - ``ANY_ELEMENTARY``
     - The first value to compare.
   * - ``IN2``
     - ``ANY_ELEMENTARY``
     - The second value to compare.
   * - ``IN3``, ..., ``INn``
     - ``ANY_ELEMENTARY``
     - Further values to compare; the function is extensible, so any number
       of inputs may follow ``IN2``.

.. rubric:: Outputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - Return value
     - ``ANY_ELEMENTARY``
     - The smallest of the inputs. If inputs are equal, returns that value.

Description
-----------

Returns the smaller of *IN1* and *IN2*. If both inputs are equal,
the function returns that value.

Example
-------

.. playground-with-program::
   :vars: result : DINT;

   result := MIN(10, 20);    (* result = 10 *)
   result := MIN(-5, 3);     (* result = -5 *)

The shorter of two durations:

.. playground-with-program::
   :vars: shortest : TIME;

   shortest := MIN(T#2s, T#500ms);    (* shortest = T#500ms *)

.. include:: /includes/base-set-note.rst

See Also
--------

* :doc:`max` — maximum of two values
* :doc:`limit` — clamp to range
* :doc:`sel` — binary selection

References
----------

* IEC 61131-3 §2.5.1.5.5
* `CODESYS: MIN <https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_operator_min.html>`_
* `Beckhoff TwinCAT 3: MIN <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528966795.html>`_
* `Fernhill SCADA: MIN <https://www.fernhillsoftware.com/help/iec-61131/common-elements/selection-functions/minimum.html>`_
