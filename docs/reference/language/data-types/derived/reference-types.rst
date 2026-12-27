===============
Reference Types
===============

A reference type holds a pointer to a variable. References allow indirect
access — reading or writing through the reference affects the original
variable.

.. include:: ../../../../includes/requires-edition3.rst

.. tip::

   References can also be enabled without full Edition 3 by passing
   ``--allow-ref-to``, or by selecting a dialect that includes it.
   See :doc:`/explanation/enabling-dialects-and-features`.

.. note::

   Beckhoff TwinCAT and CODESYS spell references ``REFERENCE TO`` and bind them
   with the ``REF=`` operator (``r REF= x;``) rather than ``REF_TO`` and
   ``r := REF(x);``. Enable this variant with ``--allow-reference-to``, or a
   dialect that includes it. It describes the same underlying reference,
   but — unlike ``REF_TO`` — a ``REFERENCE TO`` variable *auto-dereferences*: a
   bare use reads through the reference and a bare ``:=`` writes through it, with
   no ``^`` needed. Only the binding operator ``REF=`` and ``__ISVALIDREF(r)``
   act on the reference itself:

   .. code-block::

      r : REFERENCE TO INT;
      r REF= counter;         (* bind the reference *)
      value := r;             (* read through the reference (implicit deref) *)
      r := 99;                (* write through the reference (implicit deref) *)
      valid := __ISVALIDREF(r);  (* TRUE once bound, FALSE while unbound *)

.. note::

   Beckhoff TwinCAT and CODESYS also have a pointer type, spelled
   ``POINTER TO`` and bound with the
   :doc:`ADR() </reference/extension-library/functions/adr>` address-of
   operator. Enable it with ``--allow-pointer-to`` and ``--allow-adr``, or a
   dialect that includes them. A ``POINTER TO`` variable behaves like
   ``REF_TO``: reading or writing the target requires the explicit
   dereference operator ``^``, unlike the auto-dereferencing
   ``REFERENCE TO``:

   .. code-block::

      p : POINTER TO INT;
      p := ADR(counter);      (* point at counter *)
      value := p^;            (* read through the pointer *)
      p^ := 99;               (* write through the pointer *)

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Section 2.3.3.1 (Edition 3)
   * - **Support**
     - Supported (:doc:`Edition 3 </reference/language/edition-support>`)

Syntax
------

Declare a reference variable with ``REF_TO``:

.. code-block:: bnf

   variable_name : REF_TO element_type

You can also create a named reference type:

.. code-block::

   TYPE
       IntRef : REF_TO INT;
   END_TYPE

Operators
---------

.. _ref-operator-ref:

``REF()``
   Creates a reference to a variable:

   .. code-block::

      r := REF(counter);

.. _ref-operator-deref:

``^`` (dereference)
   Reads or writes the referenced variable:

   .. code-block::

      value := r^;    (* read through reference *)
      r^ := 99;       (* write through reference *)

   The runtime checks each read and write through a reference against the
   variable the reference names. The program stops when the reference is
   ``NULL`` (:doc:`/reference/runtime/problems/V4004`), and when the read or
   write does not fit the variable
   (:doc:`/reference/runtime/problems/V4013`), so it never reads or changes
   another variable.

.. _ref-operator-null:

``NULL``
   A literal representing an empty reference. Can be assigned to any
   ``REF_TO`` variable and compared with ``=`` or ``<>``:

   .. code-block::

      r := NULL;
      IF r <> NULL THEN
          value := r^;
      END_IF;

Example
-------

.. playground::
   :profile: iec61131-3-ed3

   PROGRAM main
     VAR
       counter : INT := 42;
       r : REF_TO INT := REF(counter);
       value : INT;
     END_VAR

     (* Read through the reference *)
     value := r^;

     (* Write through the reference — changes counter *)
     r^ := 99;
   END_PROGRAM

.. _ref-nested-references:

Nested references
-----------------

A reference can refer to a reference variable. ``REF_TO REF_TO INT`` is a
reference to a ``REF_TO INT``, ``REF(r)`` of a reference variable ``r`` is
one, and each ``^`` follows one level:

.. code-block::

   PROGRAM main
     VAR
       counter : INT := 42;
       other : INT := 7;
       value : INT;
       r : REF_TO INT := REF(counter);
       rr : REF_TO REF_TO INT := REF(r);
     END_VAR

     value := rr^^;     (* the INT r refers to: 42 *)
     rr^^ := 99;        (* writes counter *)
     rr^ := REF(other); (* r now refers to other *)
   END_PROGRAM

A reference to a reference is checked at each level: ``rr^`` is a
``REF_TO INT`` and takes only ``REF()``, ``NULL`` or another reference to an
``INT``, and ``rr^^`` is the ``INT``. Storing a reference to a reference where
a reference to a value is expected, as ``r := REF(r)`` does, is
:doc:`/reference/compiler/problems/P2032`. The TwinCAT ``REFERENCE TO`` does
not nest, as in TwinCAT: see :doc:`/reference/compiler/problems/P2036`.

.. _ref-returning-a-reference:

Returning a reference
---------------------

With ``--allow-reference-to`` or ``--allow-pointer-to``, or a dialect that
includes them, a function, method or property can spell its return type as
``REFERENCE TO`` or ``POINTER TO`` in place, as Beckhoff TwinCAT and CODESYS
allow. The body binds the result as it would bind a variable of that type:
``REF=`` for ``REFERENCE TO`` and ``ADR()`` for ``POINTER TO``. The caller
gets the reference itself:

.. code-block::

   FUNCTION_BLOCK FB_Counter
   VAR
       count : INT;
       totals : ST_Results;
   END_VAR
   METHOD GetCount : POINTER TO INT
       GetCount := ADR(count);
   END_METHOD
   METHOD GetResults : REFERENCE TO ST_Results
       GetResults REF= totals;
   END_METHOD
   END_FUNCTION_BLOCK

   p := counter.GetCount();   (* p : POINTER TO INT *)
   value := p^;

A named reference type works as a return type too, with any spelling. The
IEC ``REF_TO`` spelled in place (``FUNCTION F : REF_TO INT``) is a syntax
error: the standard reaches a reference result only through a named type.

.. _ref-binding-a-call:

Binding the reference a call returns
------------------------------------

With ``--allow-reference-to``, or a dialect that includes it, ``REF=`` binds a
``REFERENCE TO`` variable to the reference a function or method returns, as
Beckhoff TwinCAT and CODESYS allow. The function or method returns a
reference type, and binds its result with ``REF=`` in its body:

.. code-block::

   TYPE
       RINT : REFERENCE TO INT;
   END_TYPE

   FUNCTION Select : RINT
       VAR_IN_OUT
           target : INT;
       END_VAR
       Select REF= target;
   END_FUNCTION

   r REF= Select(target := count);   (* r : REFERENCE TO INT, bound to count *)
   r := 9;                           (* writes count *)

A function block's method returns a reference the same way, and is bound with
``r REF= instance.Method();``, or ``r REF= Method();`` from another method of
the same function block.

A call whose result is not a reference cannot be bound
(:doc:`/reference/compiler/problems/P2051`), and a reference to another type
than ``r`` refers to is :doc:`/reference/compiler/problems/P2032`. The
result is not a variable, so a member of it (``r REF= f.M().count``) cannot
be bound, and using a returned ``REFERENCE TO`` as a value without ``REF=``
(``n := f.M();``) is not supported yet.

A reference to a function block's field that a method returns can be read
after the call, but writing through it after the call returns does not change
the instance yet: the field is addressed through a copy that the call makes.

Restrictions
------------

- ``REF()`` accepts only simple named variables (not array elements or
  literals).
- References to temporary variables (``VAR_TEMP``, function parameters)
  are not allowed. That includes the reference a function or method returns.
- An array, a structure or a string reached through a reference to a
  reference (``rr^^[i]``) is not supported yet.
- Arithmetic on references is not supported by default. Use
  ``--allow-ref-arithmetic`` to enable it.
- Only ``=`` and ``<>`` comparison operators work with references by default.
  Use ``--allow-ref-arithmetic`` to enable ordering comparisons.

Related Problem Codes
---------------------

- :doc:`/reference/compiler/problems/P2028` — REF() operand must be a simple variable
- :doc:`/reference/compiler/problems/P2031` — Dereference requires a REF_TO type
- :doc:`/reference/compiler/problems/P2032` — Reference type mismatch
- :doc:`/reference/compiler/problems/P2034` — NULL can only be assigned to REF_TO types
- :doc:`/reference/compiler/problems/P2036` — REFERENCE TO a reference is not supported
- :doc:`/reference/compiler/problems/P2051` — REF= binds to a call whose result is not a reference
- :doc:`/reference/runtime/problems/V4004` — Dereference of a ``NULL`` reference
- :doc:`/reference/runtime/problems/V4012` — Reference names no variable
- :doc:`/reference/runtime/problems/V4013` — Access through a reference does not fit the variable

External References
-------------------

- `Beckhoff TwinCAT: POINTER <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529453451.html>`__
- `Beckhoff TwinCAT: REFERENCE <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529458827.html>`__
- `CODESYS: Data Type POINTER TO <https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_datatype_pointer.html>`__
- `Schneider Machine Expert: Pointers <https://product-help.schneider-electric.com/Machine%20Expert/V1.1/en/SoMProg/SoMProg/Data_Types/Data_Types-8.htm>`__
- `ABB: Pointers <https://help.plc.abb.com/AB270_en/_cds_datatype_pointer.html>`__

See Also
--------

- :doc:`/reference/extension-library/functions/adr` — ``ADR``, the TwinCAT/CODESYS address-of operator
- :doc:`/reference/extension-library/functions/isvalidref` — ``__ISVALIDREF``, the TwinCAT/CODESYS reference-validity builtin
- :doc:`/reference/language/edition-support` — edition flags
- :doc:`/reference/language/variables/scope` — variable scope keywords
