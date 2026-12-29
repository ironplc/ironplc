==
EQ
==

Returns TRUE if two inputs are equal.

Signature
---------

.. code-block:: text

            ┌─────────┐
       IN1 ─┤         │
            │   EQ    ├─ OUT
       IN2 ─┤         │
            └─────────┘

.. code-block:: text

   FUNCTION EQ : BOOL
     VAR_INPUT
       IN1 : ANY_ELEMENTARY;
       IN2 : ANY_ELEMENTARY;
       (* ... INn ... *)
     END_VAR
   END_FUNCTION

Returns ``BOOL``. ``EQ`` accepts ``SINT``, ``INT``, ``DINT``, ``LINT``,
``USINT``, ``UINT``, ``UDINT``, ``ULINT``, ``REAL``, ``LREAL``. All
inputs must share the same type.

.. rubric:: Inputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - ``IN1``
     - ``ANY``
     - The first value to compare.
   * - ``IN2``
     - ``ANY``
     - The second value to compare.
   * - ``IN3``, ..., ``INn``
     - ``ANY``
     - Further values to compare, each with the one before it; the
       function is extensible, so any number of inputs may follow ``IN2``.

.. rubric:: Outputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - Return value
     - ``BOOL``
     - TRUE if each input equals the next, otherwise FALSE.

Description
-----------

Returns ``TRUE`` if *IN1* is equal to *IN2*, ``FALSE`` otherwise.
``EQ(a, b)`` is the functional form of the ``=`` operator: ``a = b``.
Both forms are equivalent.

For ``REAL`` and ``LREAL`` types, equality comparison is subject to
floating-point precision limitations.

.. |fn| replace:: ``EQ``
.. |chain| replace:: ``EQ(a, b, c)`` is ``(a = b) AND (b = c)``
.. include:: /includes/extensible-comparison.rst

Example
-------

.. playground-with-program::
   :vars: result : BOOL;

   result := EQ(5, 5);     (* result = TRUE *)
   result := EQ(5, 5, 5);  (* result = TRUE, every input is 5 *)
   result := 5 = 5;        (* result = TRUE, operator form *)
   result := 5 = 10;       (* result = FALSE *)

.. include:: /includes/base-set-note.rst

See Also
--------

* :doc:`ne` — not equal
* :doc:`gt` — greater than
* :doc:`lt` — less than

References
----------

* IEC 61131-3 §2.5.1.5.4
* `CODESYS: EQ <https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_operator_eq.html>`_
* `Beckhoff TwinCAT 3: EQ <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529004427.html>`_
* `Fernhill SCADA: EQ <https://www.fernhillsoftware.com/help/iec-61131/common-elements/functions-comparison.html>`_
