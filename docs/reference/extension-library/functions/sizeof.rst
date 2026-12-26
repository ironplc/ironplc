======
SIZEOF
======

Returns the size in bytes of a variable or type.

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Not part of the standard (language extension)
   * - **Support**
     - Supported (requires ``--allow-sizeof``)

Signatures
----------

.. list-table::
   :header-rows: 1
   :widths: 10 30 30 30

   * - #
     - Input (IN)
     - Return Type
     - Support
   * - 1
     - ``ANY``
     - ``ANY_INT``
     - Supported

Description
-----------

``SIZEOF`` returns the size in bytes of the argument's type as a
compile-time constant. It is not part of the IEC 61131-3 standard but is
a widely supported language extension available in CODESYS, TwinCAT/Beckhoff,
and RuSTy. It is commonly used in buffer management functions that work with
``REF_TO`` pointers, such as those in the OSCAT library.

For elementary types, ``SIZEOF`` returns the number of bytes the type
occupies:

- ``BOOL`` / ``BYTE`` / ``SINT`` / ``USINT`` → 1
- ``WORD`` / ``INT`` / ``UINT`` → 2
- ``DWORD`` / ``DINT`` / ``UDINT`` / ``REAL`` → 4
- ``LWORD`` / ``LINT`` / ``ULINT`` / ``LREAL`` → 8
- ``TIME`` / ``DATE`` / ``TIME_OF_DAY`` / ``DATE_AND_TIME`` → 4
- ``LTIME`` / ``LDATE`` / ``LTIME_OF_DAY`` / ``LDATE_AND_TIME`` → 8

The argument may be a variable or the name of a type: ``SIZEOF(LREAL)`` is the
size of any ``LREAL``. The names ``STRING``, ``WSTRING`` and ``BIT`` are not
accepted; use a variable of the type instead. A typed literal, such as
``SIZEOF(INT#5)``, gives the size of its type.

The size is the one the language gives the type, not the memory IronPLC uses
to store it.

For arrays, ``SIZEOF`` returns the total number of bytes occupied by all
elements (element count × element size).

A Type the Program Declares
---------------------------

``SIZEOF`` of a type's name is the size TwinCAT gives the type, so that a
buffer sized from it matches TwinCAT's. A ``STRING[n]`` takes ``n + 1`` bytes, a
``WSTRING[n]`` ``2 * (n + 1)``, and an enumeration its base type's size (an
``INT`` when it names none). A string without a length has the default length
that the profile selects (see
:doc:`/reference/language/data-types/elementary/string`).

A structure is sized only when its members need no padding: each member
starts at a multiple of its alignment (its size for an elementary type, one
byte for a ``STRING``, two for a ``WSTRING``), and the structure's size is a
multiple of its largest member's alignment. Such a size is the same whatever
``pack_mode`` the structure has.

``SIZEOF`` is error :doc:`P9997 </reference/compiler/problems/P9997>`, rather
than a size that might differ from TwinCAT's, for:

- a structure that needs padding, such as
  ``STRUCT a : DINT; b : BYTE; END_STRUCT``
- a type that holds a ``BIT``, a ``UNION``, a pointer or a function block
- an array type whose own bound uses ``SIZEOF``

A variable hides a type of the same name: ``SIZEOF`` is then of the variable.
``SIZEOF`` of a variable that is a structure is not implemented; use the name
of its type.

In a Constant Expression
------------------------

``SIZEOF`` of a type's name is a constant. It may size an array, in a bound
(with ``--allow-constant-type-params``), or initialize a ``VAR CONSTANT``
(with ``--allow-constant-initializer-expressions``):

.. playground::
   :allows: sizeof,constant-type-params,constant-initializer-expressions

   TYPE Record :
   STRUCT
       mask : DWORD;
       text : STRING[255];
   END_STRUCT;
   END_TYPE

   PROGRAM main
     VAR CONSTANT
       RECORD_SIZE : UDINT := SIZEOF(Record);   (* 260 *)
     END_VAR
     VAR
       buffer : ARRAY[0..(4 * SIZEOF(Record)) - 1] OF BYTE;
       size : UDINT;
     END_VAR
     size := SIZEOF(Record);                    (* 260 *)
   END_PROGRAM

``SIZEOF`` of a variable is not a constant: in a bound it is error
:doc:`P4117 </reference/compiler/problems/P4117>`, and in an initializer error
:doc:`P4038 </reference/compiler/problems/P4038>`.

Enabling
--------

``SIZEOF`` is a language extension and must be explicitly enabled:

.. code-block:: shell

   ironplcc check --allow-sizeof main.st

.. |flag| replace:: ``--allow-sizeof``
.. include:: /includes/enabled-by-flag.rst

Example
-------

.. playground-with-program::
   :vars: x : INT; arr : ARRAY[1..10] OF INT; s : DINT;
   :allows: sizeof

   s := SIZEOF(x);     (* s = 2 *)
   s := SIZEOF(arr);   (* s = 20 *)
   s := SIZEOF(LREAL); (* s = 8 *)

See Also
--------

- :doc:`/explanation/enabling-dialects-and-features` — enabling language extensions
