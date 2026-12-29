===========
Array Types
===========

An array is a fixed-size indexed collection of elements of the same type.

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Section 2.3.3.1
   * - **Support**
     - Supported

Syntax
------

.. code-block:: bnf

   ARRAY [ lower_bound .. upper_bound ] OF element_type

Arrays can be declared inline in variable declarations or as named types.

Example
-------

.. playground::

   TYPE
       TenInts : ARRAY [1..10] OF INT;
   END_TYPE

   PROGRAM main
       VAR
           values : ARRAY [0..9] OF DINT;
           matrix : ARRAY [1..3, 1..3] OF REAL;
       END_VAR

       values[0] := 42;
       values[5] := values[0] + 1;
   END_PROGRAM

Multi-dimensional arrays use comma-separated ranges in the index
specification.

Each subscript is an integer. A ``BOOL`` subscript is error
:doc:`P4086 </reference/compiler/problems/P4086>`, and a real literal
subscript such as ``values[1.5]`` is error
:doc:`P4094 </reference/compiler/problems/P4094>`.

Only an array can be subscripted. A subscript on anything else, such as a
``DINT``, a ``STRING`` or a structure, is error
:doc:`P4097 </reference/compiler/problems/P4097>`.

Arrays of Arrays
----------------

The element type of an array can be another array type. Each subscript list
selects from one array. An element of an array of arrays takes one list for
each array, and an element of a multi-dimensional array takes one list with a
subscript for each dimension:

.. playground::

   TYPE
       Row : ARRAY [1..3] OF DINT;
   END_TYPE

   PROGRAM main
       VAR
           rows : ARRAY [1..2] OF Row;
           matrix : ARRAY [1..2, 1..3] OF DINT;
           row : Row;
       END_VAR

       rows[2][3] := 7;    (* an element of the inner array *)
       row := rows[2];     (* a whole inner array, a Row *)
       matrix[2, 3] := 7;  (* one list for both dimensions *)
   END_PROGRAM

``rows[2, 3]`` and ``matrix[2][3]`` give the wrong number of subscripts for
their arrays, which is error :doc:`P4085 </reference/compiler/problems/P4085>`.

Initial Values
--------------

An array takes its initial values as a list in brackets. The list gives the
element values in order, and for a multi-dimensional array it gives them row
by row. A count before a value in parentheses repeats the value: ``3(0)``
gives three zeros. The list may give fewer values than the array has
elements. Each remaining element starts at its type's default value.

The list follows the array's type, whether the type is an ``ARRAY`` written in
place or the name of an array type. The declaration of an array type and a
structure field of an array type take a list the same way.

.. playground::

   TYPE
       Triple : ARRAY [1..3] OF DINT;
   END_TYPE

   PROGRAM main
       VAR
           limits : ARRAY [1..3] OF DINT := [10, 20, 30];
           offsets : Triple := [2(0), 5];
           grid : ARRAY [1..2, 1..2] OF INT := [11, 12, 21, 22];
           total : DINT;
       END_VAR

       total := limits[2] + offsets[3] + grid[2, 1];  (* 20 + 5 + 21 *)
   END_PROGRAM

An element that is a structure takes a structure initializer: field values in
parentheses, such as ``(x := 5)``. Each field the initializer leaves out starts
at its default, and a count repeats a structure initializer as it repeats any
other value.

.. playground::

   TYPE
       Point : STRUCT
           x : DINT;
           y : DINT := 1;
       END_STRUCT;
   END_TYPE

   PROGRAM main
       VAR
           corners : ARRAY [1..4] OF Point := [(x := 0, y := 0), 2((x := 5)), (y := 9)];
           total : DINT;
       END_VAR

       total := corners[2].x + corners[3].y + corners[4].y;  (* 5 + 1 + 9 *)
   END_PROGRAM

An element that is itself an array takes a list of its own, inside the list
of the outer array. Each inner list gives the values of one element, and may
give fewer values than the element has: the rest start at their type's
default. A count repeats an inner list as it repeats any other value, and
``n()`` leaves ``n`` elements at their default.

.. playground::

   TYPE
       Row : ARRAY [1..3] OF DINT;
   END_TYPE

   PROGRAM main
       VAR
           rows : ARRAY [1..4] OF Row := [[1, 2, 3], 2([4, 5]), [6]];
           total : DINT;
       END_VAR

       total := rows[1][3] + rows[3][2] + rows[4][1] + rows[4][3];  (* 3 + 5 + 6 + 0 *)
   END_PROGRAM

The list of an array of arrays can instead give the values of the innermost
elements in order, as the list of a multi-dimensional array does, but one
list does not mix the two.

More values than the array has elements is error
:doc:`P4077 </reference/compiler/problems/P4077>`. A list after the name of a
type that is not an array, such as a structure, is error
:doc:`P4022 </reference/compiler/problems/P4022>`. So is a constant for an
element that is a structure, or a structure initializer for an element that
is not. So is an inner list for an element that is not an array, or a list
that gives both inner lists and values of the innermost elements.

Constant Bounds (Language Extension)
------------------------------------

.. include:: ../../../../includes/requires-dialect-extension.rst

Many PLC vendors allow global constants in place of literal values for
array bounds. IronPLC supports this with the ``--allow-constant-type-params``
flag. The constant must be an integer constant with a literal value,
declared in a ``VAR_GLOBAL CONSTANT`` block or in a ``VAR CONSTANT`` block
of the POU that declares the array. An array that a method declares may
also use a constant from the method's own ``VAR CONSTANT`` block, which may
come before or after the array's declaration.

With the same flag, a bound may also be a constant expression, such as
``ARRAY[0..ARRAY_SIZE - 1] OF INT``. The expression may use integer
literals, integer constants, the operators ``+``, ``-`` and ``*``, unary
minus and parentheses, and, with ``--allow-sizeof``, ``SIZEOF`` of a type's
name (see :doc:`/reference/extension-library/functions/sizeof`). Any other
expression, including one that uses ``/``,
``MOD`` or ``**``, is error
:doc:`P4117 </reference/compiler/problems/P4117>`.

.. playground::
   :allows: constant-type-params

   PROGRAM main
     VAR CONSTANT
       SIZE : INT := 4;
     END_VAR
     VAR
       data : ARRAY[0..SIZE - 1] OF INT;
       last : INT;
     END_VAR
     data[SIZE - 1] := 42;
     last := data[3];
   END_PROGRAM

.. playground::

   VAR_GLOBAL CONSTANT
     ARRAY_SIZE : INT := 10;
   END_VAR

   FUNCTION_BLOCK fb1
     VAR_EXTERNAL CONSTANT
       ARRAY_SIZE : INT;
     END_VAR
     VAR
       data : ARRAY[1..ARRAY_SIZE] OF INT;
     END_VAR
   END_FUNCTION_BLOCK

   PROGRAM main
     VAR
       instance : fb1;
     END_VAR
   END_PROGRAM

.. include:: ../../../../includes/gvl-constant-bounds.rst

Radix Bounds (Language Extension)
---------------------------------

.. include:: ../../../../includes/requires-dialect-extension.rst

With the ``--allow-radix-subrange-bounds`` flag, a bound can be written in
hex, binary, or octal. Without the flag, such a bound is reported as
:doc:`P4096 </reference/compiler/problems/P4096>`.

.. code-block::

   PROGRAM main
     VAR
       nibbles : ARRAY[16#0..16#F] OF BYTE;
     END_VAR
   END_PROGRAM

.. _variable-length-arrays:

Variable-Length Arrays (Edition 3)
----------------------------------

A ``VAR_IN_OUT`` parameter can take an array of any bounds. ``*`` stands for
the bounds of one dimension: ``ARRAY[*] OF INT`` takes any one-dimensional
array of ``INT``, and ``ARRAY[*, *] OF INT`` any two-dimensional one. The array
passed must have the same number of dimensions and the same element type, or
the call is error :doc:`P4059 </reference/compiler/problems/P4059>`.

:doc:`LOWER_BOUND </reference/standard-library/functions/array_bounds>` and
:doc:`UPPER_BOUND </reference/standard-library/functions/array_bounds>` give the
bounds of the array that was passed.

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

Only a ``VAR_IN_OUT`` parameter of a function, function block or method can be
a variable-length array; anywhere else it is error
:doc:`P4129 </reference/compiler/problems/P4129>`. One list cannot mix ``*``
with stated bounds.

IronPLC checks these declarations and calls but does not compile a call that
passes an array for such a parameter yet. A program that declares such a
function or method compiles as long as it does not call it.

The ``--allow-variable-length-arrays`` flag enables variable-length arrays, as
do the ``iec61131-3-ed3``, ``codesys`` and ``twincat`` dialects. Without it,
such an array is reported as
:doc:`P4128 </reference/compiler/problems/P4128>`.

Subrange Element Type (Language Extension)
------------------------------------------

.. include:: ../../../../includes/requires-dialect-extension.rst

With the ``--allow-array-subrange-element`` flag, the element type can be a
subrange written in place, as a variable's type can be. Each element is
then a value of the subrange: it starts at the lower bound, and a constant
outside the range is error :doc:`P2026 </reference/compiler/problems/P2026>`.
Without the flag, such an element type is reported as
:doc:`P4116 </reference/compiler/problems/P4116>`.

.. code-block::

   PROGRAM main
     VAR
       channels : ARRAY[1..3] OF UINT(1..10);  (* each starts at 1 *)
     END_VAR
     channels[2] := 7;
   END_PROGRAM

See Also
--------

- :doc:`subrange-types` — integer type restricted to a range
- :doc:`structure-types` — record with named fields
