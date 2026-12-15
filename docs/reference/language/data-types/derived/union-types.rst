===========
Union Types
===========

A union type defines named members that all share the same storage. Every
member starts at the same place, so the union is as large as its largest
member, and writing one member changes what the others read.

.. include:: ../../../../includes/requires-dialect-extension.rst

.. |flag| replace:: ``--allow-union``
.. include:: ../../../../includes/enabled-by-flag.rst

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Not part of the standard (CODESYS and Beckhoff TwinCAT extension)
   * - **Support**
     - Parsed and analyzed: a union can be the type of a variable, a
       structure field or an array element, and its members are reached with
       dot notation like a structure's. IronPLC does not yet execute a union,
       so a program that holds one reports
       :doc:`P9999 </reference/compiler/problems/P9999>`.

Syntax
------

.. code-block:: bnf

   TYPE
       type_name : UNION
           member_name : member_type ;
           ...
       END_UNION ;
   END_TYPE

Example
-------

.. code-block::

   TYPE
       U_Value : UNION
           i : INT;
           r : REAL;
           raw : ARRAY[0..3] OF BYTE;
       END_UNION;
   END_TYPE

   PROGRAM main
       VAR
           value : U_Value;
           whole : INT;
       END_VAR

       value.i := 42;
       whole := value.i;
   END_PROGRAM

Each member name must be unique within the union. A ``CONSTANT`` variable of
a union type needs a value for at least one member, from a default in the
declaration or from the variable's initializer.

Related Problem Codes
---------------------

- :doc:`/reference/compiler/problems/P2001` — Duplicate element name in structure
- :doc:`/reference/compiler/problems/P4084` — Field is not declared

See Also
--------

- :doc:`structure-types` — record whose fields each have their own storage
- :doc:`/explanation/enabling-dialects-and-features` — enabling dialect extensions
