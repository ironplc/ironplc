===
BIT
===

One-bit Boolean value: ``TRUE`` or ``FALSE``, for the members of a structure
or union and the variables of a function block.

.. include:: ../../../../includes/requires-dialect-extension.rst

.. list-table::
   :widths: 30 70

   * - **Size**
     - 1 bit in a structure on the platforms that have it; IronPLC stores it as a :doc:`bool`
   * - **Values**
     - ``TRUE``, ``FALSE``
   * - **Default**
     - ``FALSE``
   * - **IEC 61131-3**
     - Not part of the standard (extension)
   * - **Support**
     - Supported with ``--allow-bit-type``

Example
-------

.. playground::
   :profile: twincat

   TYPE
       Flags : STRUCT
           ready : BIT;
           busy : BIT;
       END_STRUCT;
   END_TYPE

   PROGRAM main
       VAR
           flags : Flags;
           same : BOOL;
       END_VAR

       flags.ready := TRUE;
       flags.busy := flags.ready;
       same := flags.ready = flags.busy;  (* same = TRUE *)
   END_PROGRAM

Where BIT is allowed
--------------------

A ``BIT`` can be the type of a structure member, a union member, or a variable
a function block declares. Anywhere else, including an array of ``BIT``, a
``POINTER TO BIT`` and a ``REFERENCE TO BIT``, is
:doc:`P2050 </reference/compiler/problems/P2050>`.

BIT is not BOOL
---------------

A ``BIT`` is a type of its own. It takes ``TRUE`` and ``FALSE``, the literals
``1`` and ``0`` that stand for them, and the value of another ``BIT``, but not the value of a ``BOOL``, and a ``BOOL`` does not
take the value of a ``BIT``. Nor is a ``BIT`` an operand of ``AND``, ``OR``,
``XOR`` or ``NOT``, or the condition of an ``IF``. Two ``BIT`` values compare
with ``=`` and ``<>``.

A ``BIT`` is accepted where ``ANY`` is expected, and not where a narrower
generic type, such as ``ANY_BIT``, is.

Memory layout
-------------

The platforms that have ``BIT`` pack its members declared one after another into
bytes. IronPLC does not yet: it stores each ``BIT`` as a :doc:`bool`, so the
value is the same, but ``SIZEOF`` of a structure with several ``BIT`` members
is larger than on those platforms.

See Also
--------

- :doc:`bool` — Boolean
- :doc:`/reference/language/data-types/derived/structure-types` — structures
