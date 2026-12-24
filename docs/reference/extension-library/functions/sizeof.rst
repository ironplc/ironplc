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

The argument may be a variable or the name of an elementary type:
``SIZEOF(LREAL)`` is the size of any ``LREAL``. The names ``STRING``,
``WSTRING`` and ``BIT`` are not accepted; use a variable of the type instead.
A typed literal, such as ``SIZEOF(INT#5)``, gives the size of its type.

The size is the one the language gives the type, not the memory IronPLC uses
to store it.

For arrays, ``SIZEOF`` returns the total number of bytes occupied by all
elements (element count × element size).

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
