============
Tc2_Standard
============

Library definition for Beckhoff's TwinCAT 3 ``Tc2_Standard`` PLC library:
the bistables, counters, timers, edge detectors and string functions,
under the names and inputs TwinCAT declares. Activated by a project
reference or ``--library Tc2_Standard``.

``Tc2_Standard`` is a *library definition*: each of its entries runs one of
IronPLC's own standard operations, under the declaration TwinCAT gives it.
Its declarations differ from IEC 61131-3's in three ways:

* the inputs have TwinCAT's names, as in ``LEN(STR := s)`` and
  ``RS(SET := a, RESET1 := b)``;
* the string functions take and return ``STRING(255)``, and the ``W``
  functions ``WSTRING(255)``, and ``CONCAT`` takes exactly two inputs;
* the counters count in ``WORD``, where IEC 61131-3's count in ``INT``.

A call passes each argument as an assignment to its input would, and
returns its result as the declared type. A string longer than 255
characters is cut to its first 255 before the function sees it, so
``LEN`` of a ``STRING(300)`` holding 300 characters is 255, and ``CONCAT``
returns at most 255 characters.

Function Blocks
---------------

.. list-table::
   :header-rows: 1
   :widths: 12 30 22 36

   * - Name
     - Inputs
     - Outputs
     - Runs
   * - ``RS``
     - ``SET : BOOL``, ``RESET1 : BOOL``
     - ``Q1 : BOOL``
     - :doc:`RS </reference/standard-library/function-blocks/rs>`: reset
       dominant
   * - ``SR``
     - ``SET1 : BOOL``, ``RESET : BOOL``
     - ``Q1 : BOOL``
     - :doc:`SR </reference/standard-library/function-blocks/sr>`: set
       dominant
   * - ``CTU``
     - ``CU : BOOL``, ``RESET : BOOL``, ``PV : WORD``
     - ``Q : BOOL``, ``CV : WORD``
     - :doc:`CTU </reference/standard-library/function-blocks/ctu>`,
       counting in ``WORD``
   * - ``CTD``
     - ``CD : BOOL``, ``LOAD : BOOL``, ``PV : WORD``
     - ``Q : BOOL``, ``CV : WORD``
     - :doc:`CTD </reference/standard-library/function-blocks/ctd>`,
       counting in ``WORD``
   * - ``CTUD``
     - ``CU : BOOL``, ``CD : BOOL``, ``RESET : BOOL``, ``LOAD : BOOL``,
       ``PV : WORD``
     - ``QU : BOOL``, ``QD : BOOL``, ``CV : WORD``
     - :doc:`CTUD </reference/standard-library/function-blocks/ctud>`,
       counting in ``WORD``
   * - ``TOF``
     - ``IN : BOOL``, ``PT : TIME``
     - ``Q : BOOL``, ``ET : TIME``
     - :doc:`TOF </reference/standard-library/function-blocks/tof>`
   * - ``TON``
     - ``IN : BOOL``, ``PT : TIME``
     - ``Q : BOOL``, ``ET : TIME``
     - :doc:`TON </reference/standard-library/function-blocks/ton>`
   * - ``TP``
     - ``IN : BOOL``, ``PT : TIME``
     - ``Q : BOOL``, ``ET : TIME``
     - :doc:`TP </reference/standard-library/function-blocks/tp>`
   * - ``F_TRIG``
     - ``CLK : BOOL``
     - ``Q : BOOL``
     - :doc:`F_TRIG </reference/standard-library/function-blocks/f-trig>`
   * - ``R_TRIG``
     - ``CLK : BOOL``
     - ``Q : BOOL``
     - :doc:`R_TRIG </reference/standard-library/function-blocks/r-trig>`

Functions
---------

Positions count from 1.

.. list-table::
   :header-rows: 1
   :widths: 60 40

   * - Signature
     - Runs
   * - ``CONCAT(STR1 : STRING(255), STR2 : STRING(255)) : STRING(255)``
     - :doc:`CONCAT </reference/standard-library/functions/concat>`
   * - ``DELETE(STR : STRING(255), LEN : INT, POS : INT) : STRING(255)``
     - :doc:`DELETE </reference/standard-library/functions/delete>`
   * - ``FIND(STR1 : STRING(255), STR2 : STRING(255)) : INT``
     - :doc:`FIND </reference/standard-library/functions/find>`
   * - ``INSERT(STR1 : STRING(255), STR2 : STRING(255), POS : INT) : STRING(255)``
     - :doc:`INSERT </reference/standard-library/functions/insert>`
   * - ``LEFT(STR : STRING(255), SIZE : INT) : STRING(255)``
     - :doc:`LEFT </reference/standard-library/functions/left>`
   * - ``LEN(STR : STRING(255)) : INT``
     - :doc:`LEN </reference/standard-library/functions/len>`
   * - ``MID(STR : STRING(255), LEN : INT, POS : INT) : STRING(255)``
     - :doc:`MID </reference/standard-library/functions/mid>`
   * - ``REPLACE(STR1 : STRING(255), STR2 : STRING(255), L : INT, P : INT) : STRING(255)``
     - :doc:`REPLACE </reference/standard-library/functions/replace>`
   * - ``RIGHT(STR : STRING(255), SIZE : INT) : STRING(255)``
     - :doc:`RIGHT </reference/standard-library/functions/right>`
   * - ``WCONCAT(STR1 : WSTRING(255), STR2 : WSTRING(255)) : WSTRING(255)``
     - :doc:`CONCAT </reference/standard-library/functions/concat>`
   * - ``WDELETE(STR1 : WSTRING(255), LEN : INT, POS : INT) : WSTRING(255)``
     - :doc:`DELETE </reference/standard-library/functions/delete>`
   * - ``WFIND(STR1 : WSTRING(255), STR2 : WSTRING(255)) : INT``
     - :doc:`FIND </reference/standard-library/functions/find>`
   * - ``WINSERT(STR1 : WSTRING(255), STR2 : WSTRING(255), POS : INT) : WSTRING(255)``
     - :doc:`INSERT </reference/standard-library/functions/insert>`
   * - ``WLEFT(STR : WSTRING(255), SIZE : INT) : WSTRING(255)``
     - :doc:`LEFT </reference/standard-library/functions/left>`
   * - ``WLEN(STR : WSTRING(255)) : INT``
     - :doc:`LEN </reference/standard-library/functions/len>`
   * - ``WMID(STR : WSTRING(255), LEN : INT, POS : INT) : WSTRING(255)``
     - :doc:`MID </reference/standard-library/functions/mid>`
   * - ``WREPLACE(STR1 : WSTRING(255), STR2 : WSTRING(255), L : INT, P : INT) : WSTRING(255)``
     - :doc:`REPLACE </reference/standard-library/functions/replace>`
   * - ``WRIGHT(STR : WSTRING(255), SIZE : INT) : WSTRING(255)``
     - :doc:`RIGHT </reference/standard-library/functions/right>`

Example
-------

.. code-block::

   VAR
       start : RS;
       delay : TON;
       name : STRING := 'SUSI';
       count : INT;
   END_VAR

   start(SET := button, RESET1 := stop);
   delay(IN := start.Q1, PT := T#2S);
   count := LEN(STR := name);

With the ``twincat`` base set, which ``--profile twincat`` selects, these
names are declared only when ``Tc2_Standard`` is activated: without it, a
call such as ``LEN(s)`` is
:doc:`P4017 </reference/compiler/problems/P4017>`. With another base set,
activating ``Tc2_Standard`` reports each of its names that the base set
already declares as a duplicate.

Independence
------------

.. include:: ../../includes/compat-library-independence.rst

See Also
--------

* :doc:`index` — how compatibility libraries are activated
* `Beckhoff TwinCAT 3: Tc2_Standard <https://infosys.beckhoff.com/content/1033/tcplclib_tc2_standard/index.html>`_
  — the vendor documentation this interface reproduces
