============
Tc2_BuiltIns
============

Compatibility library for the operators and data types that TwinCAT 3
provides to every PLC project *without* any library reference. Because the vendor
environment treats these as implicitly available, IronPLC activates this
library automatically whenever it discovers a TwinCAT project — no
project reference or ``--library`` option is needed.

Functions
---------

.. list-table::
   :header-rows: 1
   :widths: 25 30 45

   * - Name
     - Signature
     - Description
   * - ``BOOL_TO_STRING``
     - ``BOOL_TO_STRING(IN : BOOL) : STRING``
     - Converts a boolean to its text form: ``TRUE`` returns
       ``'TRUE'``, ``FALSE`` returns ``'FALSE'``.

Data Types
----------

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Name
     - Description
   * - ``ST_LibVersion``
     - The version of a PLC library. Its members, in this order:
       ``iMajor``, ``iMinor``, ``iBuild``, and ``iRevision`` (``UINT``,
       the parts of the version number); ``nFlags`` (``DWORD``, ``1``
       when the library is enabled and ``0`` when it is not); and
       ``sVersion`` (``STRING[23]``, the whole version as text). Every
       member starts at ``0``, and ``sVersion`` starts empty. No value is
       checked on assignment.

Examples
--------

.. code-block::

   statusText := BOOL_TO_STRING(running);

.. code-block::

   VAR_GLOBAL CONSTANT
       stLibVersion_MyLib : ST_LibVersion := (
           iMajor := 1, iMinor := 2, iBuild := 0, iRevision := 0,
           nFlags := 1, sVersion := '1.2.0');
   END_VAR

Independence
------------

.. include:: ../../includes/compat-library-independence.rst

See Also
--------

* :doc:`index` — how compatibility libraries are activated
* :doc:`/reference/standard-library/functions/type-conversions` — the IEC
  standard conversion functions
* `Beckhoff TwinCAT 3: type conversion operators <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/3998090635.html>`_
  — the vendor documentation this interface reproduces
* `Beckhoff TwinCAT 3: ST_LibVersion <https://infosys.beckhoff.com/english.php?content=../content/1033/tc3_plc_intro/714823819.html&id=>`_
  — the vendor documentation of the version structure
