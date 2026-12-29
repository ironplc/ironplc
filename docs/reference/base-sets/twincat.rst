=======
twincat
=======

The base set of the ``twincat`` profile: the standard functions TwinCAT 3
has in every PLC project, with no library reference. Select it with
``--profile twincat``, or with ``--base-set twincat`` under any profile.

What It Leaves Out
------------------

It starts from the standard functions and function blocks of IEC 61131-3
Edition 2, and leaves out:

* the members of ``Tc2_Standard``: ``RS``, ``SR``, ``R_TRIG``, ``F_TRIG``,
  ``CTU``, ``CTD``, ``CTUD``, ``TP``, ``TON``, ``TOF``, ``CONCAT``,
  ``DELETE``, ``FIND``, ``INSERT``, ``LEFT``, ``LEN``, ``MID``,
  ``REPLACE`` and ``RIGHT``. A program has them when it references
  :doc:`/reference/compatibility-libraries/tc2-standard`;
* the counters of other widths, such as ``CTU_DINT`` and ``CTUD_ULINT``;
* the time functions, such as ``ADD_TIME``, ``SUB_DT_DT`` and
  ``MUL_TIME``, and ``CONCAT_DATE_TOD``. Write ``ADD``, ``SUB``, ``MUL``
  and ``DIV`` instead;
* the BCD conversions, such as ``WORD_BCD_TO_UINT`` and
  ``UINT_TO_BCD_WORD``.

The comparisons ``GT``, ``GE``, ``EQ``, ``LE`` and ``LT`` take exactly two
inputs.

Declared as TwinCAT Declares Them
---------------------------------

Two functions it keeps have TwinCAT's declarations, not IEC 61131-3's:

.. list-table::
   :header-rows: 1
   :widths: 25 35 40

   * - Name
     - Signature
     - Differs from IEC 61131-3
   * - ``TRUNC``
     - ``TRUNC(IN : REAL) : DINT``
     - IEC 61131-3's takes any real and returns any integer.
   * - ``EXPT``
     - ``EXPT(IN1 : LREAL, IN2 : LREAL) : LREAL``
     - IEC 61131-3's returns the type of its arguments. Any integer or
       ``REAL`` argument converts to ``LREAL``. TwinCAT also takes bit
       string arguments, such as ``WORD``; IronPLC reports those as
       :doc:`P4026 </reference/compiler/problems/P4026>`.

A call converts its arguments and its result as assignments would.
``TRUNC`` stored at an ``LINT`` truncates to a ``DINT`` that is then
widened, and ``EXPT`` of a ``REAL`` raises its ``LREAL`` conversion.

To store the result of ``EXPT`` in a ``REAL``, convert it:

.. code-block::

   root := LREAL_TO_REAL(EXPT(x, 0.5));

TwinCAT accepts ``root := EXPT(x, 0.5)`` with a warning. IronPLC reports it as
:doc:`P4027 </reference/compiler/problems/P4027>`. To compile existing code
that relies on it, pass ``--allow-implicit-real-narrowing``. See
:doc:`/explanation/type-conversions`.

Functions
---------

Besides the standard functions, the base set declares these.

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
   * - ``TIME``
     - ``TIME() : TIME``
     - A time for measuring intervals: subtract one result from a later
       one. IronPLC returns the time since the runtime started.

.. include:: ../../includes/vendor-time-function.rst

``TIME`` reads the
:doc:`system uptime variables </reference/extension-library/variables/system-uptime>`,
so a program that selects this base set has them.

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

Overloaded TO_STRING
--------------------

``TO_STRING`` converts its one input to a ``STRING`` with the conversion of
the input's type: ``TO_STRING(x)`` is ``UINT_TO_STRING(x)`` when ``x`` is a
``UINT``, and ``BOOL_TO_STRING(x)`` when it is a ``BOOL``. It takes an input
of any of these types:

``BOOL``, ``SINT``, ``INT``, ``DINT``, ``LINT``, ``USINT``, ``UINT``,
``UDINT``, ``ULINT``, ``REAL``, ``LREAL``, ``BYTE``, ``WORD``, ``DWORD``,
``LWORD``, ``TIME``, ``LTIME``, ``DATE``, ``TOD`` and ``DT``.

* An input of a subrange type converts as its base type, and an input of a
  type declared as one of these types converts as that type.
* An input never converts to another type to find a conversion. An input of
  any other type, such as ``STRING`` or an enumeration, is
  :doc:`P4144 </reference/compiler/problems/P4144>`. TwinCAT writes an
  enumeration's name or number; IronPLC does not yet.
* An integer literal with no type converts as a ``DINT``, or as a ``LINT``
  when it does not fit a ``DINT``. A real literal with no type converts as an
  ``LREAL``. TwinCAT's choice for these has not been observed, so the text
  IronPLC writes for a real literal may differ from TwinCAT's.
* Pass the input by position, as in ``TO_STRING(x)``. A named input, as in
  ``TO_STRING(IN := x)``, is :doc:`P4023 </reference/compiler/problems/P4023>`.

A program that selects this base set cannot declare its own ``TO_STRING``
(:doc:`P4016 </reference/compiler/problems/P4016>`).

Conversions of Times and Dates to STRING
----------------------------------------

``TIME_TO_STRING``, ``LTIME_TO_STRING``, ``TOD_TO_STRING``,
``DATE_TO_STRING`` and ``DT_TO_STRING`` write the text TwinCAT 3 writes for
the values it has been observed with, as in ``T#12h34m15s10ms`` and
``DT#1996-05-06-15:36:30``. See
:doc:`/reference/standard-library/functions/type-conversions` for the text.

TwinCAT has not been observed to write a duration with a zero unit in the
middle, a zero duration, a ``TIME`` of a day or more, or a time of day with
zero milliseconds, so the text IronPLC writes for these may differ from
TwinCAT's. Versions of TwinCAT before 3.1.4024 write a ``TIME``'s hours as
minutes, as in ``T#754m15s10ms``; IronPLC writes hours.

Examples
--------

.. code-block::

   statusText := BOOL_TO_STRING(running);

.. code-block::

   countText := TO_STRING(testCount);

.. code-block::

   VAR_GLOBAL CONSTANT
       stLibVersion_MyLib : ST_LibVersion := (
           iMajor := 1, iMinor := 2, iBuild := 0, iRevision := 0,
           nFlags := 1, sVersion := '1.2.0');
   END_VAR

Conversions from STRING
-----------------------

.. include:: ../../includes/string-to-num-ignore-trailing.rst

.. include:: ../../includes/string-to-num-codesys-range.rst

Beckhoff documents the same conversion: characters after the digits are
allowed, as in ``'34abc'``, which converts to 34, and none before them.

Independence
------------

.. include:: ../../includes/compat-library-independence.rst

The same holds for the functions and data types of this base set.

See Also
--------

* :doc:`index` — the other base sets
* :doc:`/reference/compatibility-libraries/index` — the libraries a
  TwinCAT project references
* :doc:`/reference/standard-library/functions/type-conversions` — the IEC
  standard conversion functions
* `Beckhoff TwinCAT 3: operators <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528853899.html>`_
  — the operators every TwinCAT project has
* `Beckhoff TwinCAT 3: type conversion operators <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/3998090635.html>`_
  — the vendor documentation this interface reproduces
* `Beckhoff TwinCAT 3: ST_LibVersion <https://infosys.beckhoff.com/english.php?content=../content/1033/tc3_plc_intro/714823819.html&id=>`_
  — the vendor documentation of the version structure
* `Beckhoff TwinCAT 3: functions <https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529365899.html>`_
  — the vendor documentation of ``TIME()``
