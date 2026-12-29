==========
Tc2_System
==========

Compatibility library for Beckhoff's TwinCAT 3 ``Tc2_System`` PLC
library. Activated by a project reference or ``--library Tc2_System``.

Constants
---------

.. list-table::
   :header-rows: 1
   :widths: 20 20 60

   * - Name
     - Type
     - Description
   * - ``PI``
     - ``LREAL``
     - The mathematical constant π (3.14159265358979...), as a global
       constant.
   * - ``MAX_STRING_LENGTH``
     - ``UDINT``
     - ``255``, the length of ``T_MaxString``.

Data Types
----------

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Name
     - Description
   * - ``T_MaxString``
     - A string of ``MAX_STRING_LENGTH`` characters, declared as
       ``STRING(MAX_STRING_LENGTH)``. A longer value is cut to 255
       characters. ``SIZEOF(T_MaxString)`` is 256: a string takes one byte
       more than its length. The type is an alias, so a ``T_MaxString``
       passes wherever a ``STRING`` does, and the other way round. The type
       can also be written ``Tc2_System.T_MaxString`` when qualified type
       names are allowed.

``T_MaxString`` belongs to ``Tc2_System``, although ``Tc2_Utilities``
documents it as the result of functions such as ``LREAL_TO_FMTSTR``. A
project that uses it references ``Tc2_System``. IronPLC reports ``Tc2_Utilities.T_MaxString`` as a prefix
that does not name the library that declares the type
(:doc:`P2046 </reference/compiler/problems/P2046>`).

Examples
--------

.. code-block::

   FUNCTION F_DegreesToRadians : LREAL
   VAR_INPUT
       degrees : LREAL;
   END_VAR
   F_DegreesToRadians := degrees * PI / 180.0;
   END_FUNCTION

.. code-block::

   FUNCTION F_Greet : T_MaxString
   VAR_INPUT
       name : T_MaxString;
   END_VAR
   F_Greet := CONCAT('Hello, ', name);
   END_FUNCTION

Independence
------------

.. include:: ../../includes/compat-library-independence.rst

See Also
--------

* :doc:`index` — how compatibility libraries are activated
* `Beckhoff TwinCAT 3: Tc2_System constants <https://infosys.beckhoff.com/english.php?content=../content/1033/tcplclib_tc2_system/31084171.html&id=>`_
  and `T_MaxString <https://infosys.beckhoff.com/content/1033/tcplclib_tc2_system/31062795.html>`_
  — the vendor documentation this interface reproduces
