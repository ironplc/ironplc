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
   * - ``ADSLOG_MSGTYPE_HINT``
     - ``DWORD``
     - ``16#01``, a hint.
   * - ``ADSLOG_MSGTYPE_WARN``
     - ``DWORD``
     - ``16#02``, a warning.
   * - ``ADSLOG_MSGTYPE_ERROR``
     - ``DWORD``
     - ``16#04``, an error.
   * - ``ADSLOG_MSGTYPE_LOG``
     - ``DWORD``
     - ``16#10``, to the log.
   * - ``ADSLOG_MSGTYPE_MSGBOX``
     - ``DWORD``
     - ``16#20``, in a message box.
   * - ``ADSLOG_MSGTYPE_RESOURCE``
     - ``DWORD``
     - ``16#40``.
   * - ``ADSLOG_MSGTYPE_STRING``
     - ``DWORD``
     - ``16#80``, a string given directly.

The ``ADSLOG_MSGTYPE_*`` constants are message types for ``ADSLOGSTR``'s
``msgCtrlMask``, and can be combined with ``OR``. Beckhoff's documentation
gives their values but not their type. IronPLC declares them ``DWORD``,
the type of ``msgCtrlMask``.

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

Functions
---------

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Name
     - Description
   * - ``ADSLOGSTR``
     - ``ADSLOGSTR(msgCtrlMask : DWORD, msgFmtStr : T_MaxString, strArg : T_MaxString) : DINT``.
       Logs ``msgFmtStr`` with ``strArg`` in place of ``%s``, as the message
       type ``msgCtrlMask`` says. :program:`ironplcc test` prints the
       message (see :doc:`/reference/compiler/ironplcc`). When another tool
       runs the program, the call does nothing visible. IronPLC shows no
       message box. The function returns ``0``, the result TwinCAT documents
       for success.

A program that uses this library also has four global variables that hold its
latest messages: ``__LOG_COUNT``, ``__LOG_SEVERITY``, ``__LOG_TEXT`` and
``__LOG_ARGUMENT``. They are not part of TwinCAT's library. Do not use them in
your program. They appear where a tool lists the variables of a program.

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

.. code-block::

   FUNCTION_BLOCK FB_Reporter
   VAR_INPUT
       failed : BOOL;
   END_VAR
   VAR
       failedEdge : R_TRIG;
       result : DINT;
   END_VAR
   failedEdge(CLK := failed);
   IF failedEdge.Q THEN
       result := ADSLOGSTR(msgCtrlMask := ADSLOG_MSGTYPE_ERROR,
                           msgFmtStr := 'Test %s failed',
                           strArg := 'T1');
   END_IF;
   END_FUNCTION_BLOCK

Independence
------------

.. include:: ../../includes/compat-library-independence.rst

See Also
--------

* :doc:`index` — how compatibility libraries are activated
* `Beckhoff TwinCAT 3: Tc2_System constants <https://infosys.beckhoff.com/english.php?content=../content/1033/tcplclib_tc2_system/31084171.html&id=>`_,
  `T_MaxString <https://infosys.beckhoff.com/content/1033/tcplclib_tc2_system/31062795.html>`_
  and `ADSLOGSTR <https://infosys.beckhoff.com/content/1033/tcplclib_tc2_system/31033611.html>`_
  — the vendor documentation this interface reproduces
