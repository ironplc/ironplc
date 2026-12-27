================
Standard Library
================

IEC 61131-3 defines a set of standard functions and function blocks. Which of
them a program has depends on the selected
:doc:`base set </reference/base-sets/index>`.

.. tip::

   Examples on supported function pages are interactive — you can edit and run
   them directly in the `IronPLC Playground <https://playground.ironplc.com>`_.

.. _standard-library-availability:

Availability
------------

A base set is the standard functions and function blocks a program has without
naming a library. Platforms differ here, so the profile selects the base set of
its platform. ``--base-set`` replaces that selection.

The ``twincat`` base set, for example, has ``ABS`` but not ``LEN`` or ``TON``.
In TwinCAT, the string functions and the function blocks come from a library,
so a program has them only when it references
:doc:`Tc2_Standard </reference/compatibility-libraries/tc2-standard>`.

The pages in this section show each name as IEC 61131-3 declares it. A base
set or a library may declare it differently. See
:doc:`/reference/base-sets/index` for what each base set has, and
:doc:`/explanation/enabling-dialects-and-features` for how to choose a profile
or a base set.

Functions
---------

.. list-table::
   :header-rows: 1
   :widths: 20 80

   * - Function
     - Description
   * - :doc:`ABS <functions/abs>`
     - Absolute value
   * - :doc:`SQRT <functions/sqrt>`
     - Square root
   * - :doc:`LN <functions/ln>`
     - Natural logarithm
   * - :doc:`LOG <functions/log>`
     - Base-10 logarithm
   * - :doc:`EXP <functions/exp>`
     - Natural exponential
   * - :doc:`EXPT <functions/expt>`
     - Exponentiation
   * - :doc:`SIN <functions/sin>`
     - Sine
   * - :doc:`COS <functions/cos>`
     - Cosine
   * - :doc:`TAN <functions/tan>`
     - Tangent
   * - :doc:`ASIN <functions/asin>`
     - Arc sine
   * - :doc:`ACOS <functions/acos>`
     - Arc cosine
   * - :doc:`ATAN <functions/atan>`
     - Arc tangent
   * - :doc:`ADD <functions/add>`
     - Addition
   * - :doc:`SUB <functions/sub>`
     - Subtraction
   * - :doc:`MUL <functions/mul>`
     - Multiplication
   * - :doc:`DIV <functions/div>`
     - Division
   * - :doc:`MOD <functions/mod>`
     - Modulo
   * - :doc:`GT <functions/gt>`
     - Greater than
   * - :doc:`GE <functions/ge>`
     - Greater than or equal
   * - :doc:`EQ <functions/eq>`
     - Equal
   * - :doc:`LE <functions/le>`
     - Less than or equal
   * - :doc:`LT <functions/lt>`
     - Less than
   * - :doc:`NE <functions/ne>`
     - Not equal
   * - :doc:`SEL <functions/sel>`
     - Binary selection
   * - :doc:`MAX <functions/max>`
     - Maximum
   * - :doc:`MIN <functions/min>`
     - Minimum
   * - :doc:`LIMIT <functions/limit>`
     - Clamp to range
   * - :doc:`MUX <functions/mux>`
     - Multiplexer
   * - :doc:`SHL <functions/shl>`
     - Shift left
   * - :doc:`SHR <functions/shr>`
     - Shift right
   * - :doc:`ROL <functions/rol>`
     - Rotate left
   * - :doc:`ROR <functions/ror>`
     - Rotate right
   * - :doc:`LEN <functions/len>`
     - String length
   * - :doc:`LEFT <functions/left>`
     - Left substring
   * - :doc:`RIGHT <functions/right>`
     - Right substring
   * - :doc:`MID <functions/mid>`
     - Middle substring
   * - :doc:`CONCAT <functions/concat>`
     - String concatenation
   * - :doc:`INSERT <functions/insert>`
     - String insertion
   * - :doc:`DELETE <functions/delete>`
     - String deletion
   * - :doc:`REPLACE <functions/replace>`
     - String replacement
   * - :doc:`FIND <functions/find>`
     - String search
   * - :doc:`Type conversions <functions/type-conversions>`
     - Type conversion functions

Function Blocks
---------------

.. list-table::
   :header-rows: 1
   :widths: 20 80

   * - Function Block
     - Description
   * - :doc:`TON <function-blocks/ton>`
     - On-delay timer
   * - :doc:`TOF <function-blocks/tof>`
     - Off-delay timer
   * - :doc:`TP <function-blocks/tp>`
     - Pulse timer
   * - :doc:`CTU <function-blocks/ctu>`
     - Count up
   * - :doc:`CTD <function-blocks/ctd>`
     - Count down
   * - :doc:`CTUD <function-blocks/ctud>`
     - Count up/down
   * - :doc:`R_TRIG <function-blocks/r-trig>`
     - Rising edge detection
   * - :doc:`F_TRIG <function-blocks/f-trig>`
     - Falling edge detection
   * - :doc:`SR <function-blocks/sr>`
     - Set/reset flip-flop
   * - :doc:`RS <function-blocks/rs>`
     - Reset/set flip-flop

.. toctree::
   :maxdepth: 1
   :hidden:

   functions/index
   function-blocks/index
