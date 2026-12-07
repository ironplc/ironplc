=============
PLCopen XML
=============

IronPLC supports the PLCopen XML interchange format (TC6 XML) for importing
IEC 61131-3 programs from other development environments. The supported version
is **PLCopen TC6 XML version 2.01** (namespace: ``http://www.plcopen.org/xml/tc6_0201``).

---------------
File Extensions
---------------

PLCopen XML files use the ``.xml`` extension. IronPLC detects PLCopen XML files
by the presence of the TC6 XML namespace, not by file extension alone.

-------------------
Supported Languages
-------------------

.. include:: ../../../includes/supported-languages.rst

------------------
Supported Elements
------------------

.. include:: ../../../includes/supported-elements.rst

----------------------
Methods and Properties
----------------------

TC6 has no element for a method or a property. IronPLC reads the ones
CODESYS exports in a POU's ``<addData>``, for a function block and for a
program, along with a method's access modifier. Without
``--allow-fb-inheritance`` a method or property is reported as
:doc:`P4107 </reference/compiler/problems/P4107>`, as one written in
Structured Text is rejected. CODESYS also exports ``EXTENDS`` and
``IMPLEMENTS`` in ``<addData>``. IronPLC does not read those yet.

CODESYS writes ``ABSTRACT`` only in the copy of a member's declaration that
it exports as text, ``<InterfaceAsPlainText>``. IronPLC reads that copy for
``ABSTRACT`` alone, and reports an abstract method or property as
:doc:`P9999 </reference/compiler/problems/P9999>` rather than reading it as
a member that does nothing.

-----------------
Project Discovery
-----------------

When you point IronPLC at a directory, it automatically detects Beremiz projects
by the presence of a :file:`plc.xml` file. If found, IronPLC loads :file:`plc.xml`
as a PLCopen XML file.
