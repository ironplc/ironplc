====
BOOL
====

Boolean value: ``TRUE`` or ``FALSE``.

.. list-table::
   :widths: 30 70

   * - **Size**
     - 1 bit
   * - **Values**
     - ``TRUE``, ``FALSE``
   * - **Default**
     - ``FALSE``
   * - **IEC 61131-3**
     - Section 2.3.1
   * - **Support**
     - Supported

Literals
--------

.. code-block::

   TRUE
   FALSE
   BOOL#1
   BOOL#0
   1
   0

The integer literals ``1`` and ``0`` stand for ``TRUE`` and ``FALSE`` where a
``BOOL`` is stored: in an assignment, an argument, an input of a function
block or an initial value. Any other number there is an error
(:doc:`P2052 </reference/compiler/problems/P2052>`):

.. playground-with-program::
   :vars: ready : BOOL := 1; running : BOOL;

   running := 1;  (* running = TRUE *)

A number is not a ``BOOL`` anywhere else. Comparing a ``BOOL`` with one
(``ready = 1``), combining them (``ready AND 1``) and using a number as a
condition (``IF 1 THEN``) are errors, and so is storing the result of an
operation on numbers (``running := NOT 1``).

Example
-------

.. playground-with-program::
   :vars: sensor : BOOL; enabled : BOOL; run : BOOL;

   sensor := TRUE;
   enabled := TRUE;
   run := sensor AND enabled;  (* run = TRUE *)

See Also
--------

- :doc:`/reference/language/structured-text/logical-operators` — AND, OR, XOR, NOT
