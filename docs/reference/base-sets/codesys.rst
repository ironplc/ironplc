=======
codesys
=======

The base set of the ``codesys`` profile. Select it with
``--profile codesys``, or with ``--base-set codesys`` under any profile.

It has every standard function and function block of IEC 61131-3 Edition 2.
``CONCAT`` and the comparisons ``GT``, ``GE``, ``EQ``, ``LE`` and ``LT`` take
exactly two inputs.

Functions
---------

Besides the standard functions, the base set declares this one.

.. list-table::
   :header-rows: 1
   :widths: 25 30 45

   * - Name
     - Signature
     - Description
   * - ``TIME``
     - ``TIME() : TIME``
     - The time since the runtime started.

.. include:: ../../includes/vendor-time-function.rst

``TIME`` reads the
:doc:`system uptime variables </reference/extension-library/variables/system-uptime>`,
so a program that selects this base set has them.

Conversions from STRING
-----------------------

.. include:: ../../includes/string-to-num-ignore-trailing.rst

.. include:: ../../includes/string-to-num-codesys-range.rst

Independence
------------

.. include:: ../../includes/compat-library-independence.rst

See Also
--------

* :doc:`index` — the other base sets
* :doc:`/explanation/system-clock-and-uptime` — how programs read time
* `CODESYS: functions <https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_operands_functions.html>`_
  — the vendor documentation of ``TIME()``
* `CODESYS: Operators (overview) <https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_struct_reference_operators.html>`_
  — the vendor documentation of the conversions
