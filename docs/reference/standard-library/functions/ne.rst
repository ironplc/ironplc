==
NE
==

Returns TRUE if two inputs are not equal.

Signature
---------

.. code-block:: text

            ┌─────────┐
       IN1 ─┤         │
            │   NE    ├─ OUT
       IN2 ─┤         │
            └─────────┘

.. code-block:: text

   FUNCTION NE : BOOL
     VAR_INPUT
       IN1 : ANY_ELEMENTARY;
       IN2 : ANY_ELEMENTARY;
     END_VAR
   END_FUNCTION

Returns ``BOOL``. ``NE`` accepts ``SINT``, ``INT``, ``DINT``, ``LINT``,
``USINT``, ``UINT``, ``UDINT``, ``ULINT``, ``REAL``, ``LREAL``. Both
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
     - TRUE if IN1 is not equal to IN2, otherwise FALSE.

Description
-----------

Returns ``TRUE`` if *IN1* is not equal to *IN2*, ``FALSE`` otherwise.
``NE(a, b)`` is the functional form of the ``<>`` operator: ``a <> b``.
Both forms are equivalent.

For ``REAL`` and ``LREAL`` types, inequality comparison is subject to
floating-point precision limitations.

``NE`` takes exactly two inputs. Unlike :doc:`gt`, :doc:`ge`, :doc:`eq`,
:doc:`le` and :doc:`lt`, IEC 61131-3 does not declare it extensible, so a
third input is :doc:`P4018 </reference/compiler/problems/P4018>` in every
dialect.

Example
-------

.. playground-with-program::
   :vars: result : BOOL;

   result := NE(5, 10);    (* result = TRUE *)
   result := 5 <> 10;      (* result = TRUE, operator form *)
   result := 5 <> 5;       (* result = FALSE *)

.. include:: /includes/base-set-note.rst

See Also
--------

* :doc:`eq` — equal
* :doc:`gt` — greater than
* :doc:`lt` — less than

References
----------

* IEC 61131-3 §2.5.1.5.4
* `CODESYS: NE <https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_operator_ne.html>`_
* `Beckhoff TwinCAT 3: NE <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/27021600293232779.html>`_
* `Fernhill SCADA: NE <https://www.fernhillsoftware.com/help/iec-61131/common-elements/functions-comparison.html>`_
