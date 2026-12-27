======
STRING
======

Single-byte character string with a maximum length.

.. list-table::
   :widths: 30 70

   * - **Size**
     - Variable (default max length selected by the profile)
   * - **Default**
     - ``''`` (empty string)
   * - **IEC 61131-3**
     - Section 2.3.1
   * - **Support**
     - Supported

Literals
--------

.. code-block::

   'Hello, world!'
   'It$'s escaped'
   STRING#'typed literal'
   '$41$42 costs $$5'

.. include:: ../../../../includes/string-escapes.rst

The maximum length can be specified in the declaration:

.. code-block::

   VAR
       name : STRING[50];   (* max 50 characters *)
       msg  : STRING;       (* default max length *)
   END_VAR

.. |string_type| replace:: ``STRING``

.. include:: ../../../../includes/default-string-length.rst

Example
-------

.. playground-with-program::
   :vars: name : STRING[50]; msg: STRING;

   name := 'my name';
   msg := 'a message';

Constant Length (Language Extension)
------------------------------------

.. include:: ../../../../includes/requires-dialect-extension.rst

With the ``--allow-constant-type-params`` flag, you can
use a global constant for the maximum length instead of a literal:

.. code-block::

   VAR_GLOBAL CONSTANT
       MAX_NAME_LEN : INT := 50;
   END_VAR

   FUNCTION_BLOCK fb1
       VAR_EXTERNAL CONSTANT
           MAX_NAME_LEN : INT;
       END_VAR
       VAR
           name : STRING[MAX_NAME_LEN];
       END_VAR
   END_FUNCTION_BLOCK

With the ``--allow-string-length-expression`` flag, the length can also be a
constant expression, such as ``STRING[MAX_NAME_LEN * 2]``. The expression may
use integer literals, integer constants, ``+``, ``-``, ``*`` and parentheses.

See Also
--------

- :doc:`wstring` — double-byte character string
- :doc:`/reference/standard-library/functions/len` — string length
- :doc:`/reference/standard-library/functions/concat` — string concatenation
