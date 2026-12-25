===
SEL
===

Binary selection — selects one of two inputs based on a Boolean selector.

Signature
---------

.. code-block:: text

            ┌─────────┐
         G ─┤         │
       IN0 ─┤   SEL   ├─ OUT
       IN1 ─┤         │
            └─────────┘

.. code-block:: text

   FUNCTION SEL : ANY
     VAR_INPUT
       G   : BOOL;
       IN0 : ANY;
       IN1 : ANY;
     END_VAR
   END_FUNCTION

IEC 61131-3 declares *IN0* and *IN1* as any type (``ANY``).

.. include:: ../../../includes/selection-input-types.rst

.. include:: ../../../includes/widest-input-return-type.rst

.. rubric:: Inputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - ``G``
     - ``BOOL``
     - Selector. FALSE selects IN0; TRUE selects IN1.
   * - ``IN0``
     - ``ANY``
     - Value returned when G is FALSE.
   * - ``IN1``
     - ``ANY``
     - Value returned when G is TRUE.

.. rubric:: Outputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - Return value
     - ``ANY``
     - IN0 if G is FALSE, IN1 if G is TRUE.

Description
-----------

``SEL(G, IN0, IN1)`` returns *IN0* if *G* is ``FALSE``, or *IN1* if
*G* is ``TRUE``.

Example
-------

.. playground-with-program::
   :vars: result : DINT;

   result := SEL(TRUE, 10, 20);     (* result = 20 *)
   result := SEL(FALSE, 10, 20);    (* result = 10 *)

The inputs can be of any of the supported types, such as durations:

.. playground-with-program::
   :vars: fast : BOOL; delay : TIME;

   delay := SEL(fast, T#5s, T#1s);  (* delay = T#5s *)

.. include:: /includes/base-set-note.rst

See Also
--------

* :doc:`mux` — multiplexer (selects from multiple inputs)
* :doc:`max` — maximum of two values
* :doc:`min` — minimum of two values

References
----------

* IEC 61131-3 §2.5.1.5.5
* `CODESYS: SEL <https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_operator_sel.html>`_
* `Beckhoff TwinCAT 3: SEL <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528956043.html>`_
* `Fernhill SCADA: SEL <https://www.fernhillsoftware.com/help/iec-61131/common-elements/selection-functions/select.html>`_
