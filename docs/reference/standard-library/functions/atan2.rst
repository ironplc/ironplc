=====
ATAN2
=====

Returns the arc tangent of the quotient of two numeric inputs, using the sign
of each to choose the quadrant of the result.

Signature
---------

.. code-block:: text

            ┌─────────┐
       IN1 ─┤  ATAN2  ├─ OUT
       IN2 ─┤         │
            └─────────┘

.. code-block:: text

   FUNCTION ATAN2 : ANY_REAL
     VAR_INPUT
       IN1 : ANY_REAL;
       IN2 : ANY_REAL;
     END_VAR
   END_FUNCTION

The return type is the type both inputs widen to. ``ATAN2`` accepts ``REAL``,
``LREAL``.

.. rubric:: Inputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - ``IN1``
     - ``ANY_REAL``
     - The Y coordinate of the point.
   * - ``IN2``
     - ``ANY_REAL``
     - The X coordinate of the point.

.. rubric:: Outputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - Return value
     - ``ANY_REAL``
     - The angle in radians from the positive X axis to the point
       (*IN2*, *IN1*), in the range [-pi, pi].

Description
-----------

Returns the angle in radians from the positive X axis to the point whose Y
coordinate is *IN1* and whose X coordinate is *IN2*. Unlike
:doc:`ATAN <atan>` of *IN1* / *IN2*, the result is in the right quadrant
whatever the signs of the inputs, and *IN2* may be zero.

``ATAN2`` is a standard function in IEC 61131-3 Edition 3. Edition 2 does not
have it, so there ``ATAN2`` is an ordinary name a program may give a function
of its own.

.. |base_set| replace:: ``iec61131-3-ed3`` and ``rusty``
.. include:: /includes/in-base-set.rst

Example
-------

.. playground-with-program::
   :profile: iec61131-3-ed3
   :vars: result : REAL; value : LREAL;

   result := ATAN2(REAL#1.0, REAL#1.0);      (* result ~ 0.7853982 *)
   value := ATAN2(LREAL#1.0, LREAL#-1.0);    (* value ~ 2.3561945 *)

.. include:: /includes/base-set-note.rst

See Also
--------

* :doc:`atan` — arc tangent
* :doc:`tan` — tangent

References
----------

* IEC 61131-3:2013 (Edition 3), numerical functions
