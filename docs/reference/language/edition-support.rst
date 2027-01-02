===============
Edition Support
===============

Some IEC 61131-3 features require enabling a specific edition of the standard.
See :doc:`/explanation/enabling-dialects-and-features` for how to enable an edition in the
compiler or VS Code extension.

Edition 3 (2013) Features
=========================

Edition 3 introduced the following features, which require
``--profile iec61131-3-ed3``, or ``profile = "iec61131-3-ed3"`` in the project's
:doc:`ironplc.toml </reference/compiler/project-configuration>`.

.. list-table::
   :header-rows: 1
   :widths: 25 25 50

   * - Feature
     - Category
     - Description
   * - :doc:`LTIME <data-types/elementary/ltime>`
     - Data type
     - 64-bit duration
   * - :doc:`LDATE <data-types/elementary/ldate>`
     - Data type
     - 64-bit calendar date
   * - :doc:`LTIME_OF_DAY <data-types/elementary/ltime-of-day>`
     - Data type
     - 64-bit time of day
   * - :doc:`LDATE_AND_TIME <data-types/elementary/ldate-and-time>`
     - Data type
     - 64-bit date and time of day
   * - :doc:`REF_TO <data-types/derived/reference-types>`
     - Data type
     - Reference (pointer) to a variable
   * - :ref:`REF() <ref-operator-ref>`
     - Operator
     - Create a reference to a variable
   * - :ref:`^ <ref-operator-deref>`
     - Operator
     - Dereference a reference
   * - :ref:`NULL <ref-operator-null>`
     - Literal
     - Null reference value
   * - :doc:`.%Xn, .%Bn, .%Wn, .%Dn, .%Ln <structured-text/bit-access>`
     - Partial access
     - Select a bit (equivalent to the ``.n`` short form), byte, word,
       double word, or long word of a wider value
   * - :doc:`EXTENDS <object-orientation/extends>`
     - Object orientation
     - Derive a function block type or interface from a base type
   * - :doc:`IMPLEMENTS <object-orientation/implements>`
     - Object orientation
     - Declare that a function block type provides one or more interfaces
   * - :doc:`ABSTRACT <object-orientation/abstract>`
     - Object orientation
     - Mark a function block type as not directly instantiable
   * - :doc:`INTERFACE <object-orientation/interface>`
     - Object orientation
     - Declare an interface — a named set of method signatures
   * - :doc:`METHOD <object-orientation/method>`
     - Object orientation
     - Declare a method on a function block type
   * - :doc:`THIS and SUPER <object-orientation/this-and-super>`
     - Object orientation
     - Name the instance a method runs on, or that instance seen as its
       base type
   * - :doc:`Explicit enumeration values <data-types/derived/enumerated-types>`
     - Data type
     - Give an enumeration member its own value instead of the one its
       declaration order implies

Edition 2 (2003) Features
=========================

All other supported features use the default Edition 2 and require no
additional flags. See :doc:`index` for the complete language reference.
