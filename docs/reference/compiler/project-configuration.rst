=====================
Project Configuration
=====================

A file named :file:`ironplc.toml` holds the options IronPLC reads a project
with, such as the platform its code was written for. The Visual Studio Code
extension, its build task and debugger, :program:`ironplcc`, and
:doc:`ironplcmcp </reference/mcp/index>` for a project on disk, all read it, so
checking and compiling a project give the same result everywhere.

.. code-block:: toml

   profile = "iec61131-3-ed3"
   allow-c-style-comments = true

-----------------
Where the File Is
-----------------

Put the file in the project's folder. IronPLC uses the nearest
:file:`ironplc.toml`: in the folder it reads, or in the closest folder above it.

When you open a project in the editor, its type says which profile it needs, and
it has no :file:`ironplc.toml`, IronPLC creates one that names that profile. The
page of each :doc:`source format <source-formats/index>` says which profile its
projects get. IronPLC never changes an :file:`ironplc.toml` that exists, and
:program:`ironplcc` never creates one. Commit the file so that everyone who
works on the project gets the same results.

Reload the editor window after changing the file.

If you read several folders together, they share one set of options. Two files
with different options are :doc:`P6014 </reference/compiler/problems/P6014>`.

-------
Options
-------

Each key is the name of an :program:`ironplcc` option without its leading
dashes, and means what the option means. See
:doc:`/reference/compiler/ironplcc` for each one.

profile
-------

:Type: String
:Values: ``iec61131-3-ed2``, ``iec61131-3-ed3``, ``rusty``, ``codesys``, ``twincat``, ``oip``

The platform the code was written for. A profile selects a dialect, the
behavior policies and a base set.

.. include:: /includes/automatic-profile.rst

dialect
-------

:Type: String
:Values: ``iec61131-3-ed2``, ``iec61131-3-ed3``, ``rusty``, ``codesys``, ``twincat``, ``oip``

Replaces the profile's dialect: the edition of IEC 61131-3 and the extensions
the code may use. The profile's behavior policies and base set stay.

base-set
--------

:Type: String
:Values: ``iec61131-3-ed2``, ``iec61131-3-ed3``, ``rusty``, ``codesys``, ``twincat``, ``oip``

Replaces the profile's :doc:`base set </reference/base-sets/index>`: the
standard functions and function blocks a program has without naming a library.

ignore-library
--------------

:Type: Array of strings

The libraries that the project file references but that the project uses nothing
from, for example ``["MyLibrary"]``. A reference to one activates nothing and
reports nothing. Names match exactly.

.. include:: /includes/ignore-library-risk.rst

allow-*
-------

:Type: Boolean

Enables one language feature on top of the dialect's, for example
``allow-c-style-comments = true``. Only ``true`` is accepted: a flag never
disables a feature.

policy-*
--------

:Type: String, or a number for ``policy-default-string-length``

Selects what a standard operation does, in place of the profile's choice, for
example ``policy-f-trig-first-call = "edge"``.

---------------------------
Options on the Command Line
---------------------------

An option you pass to :program:`ironplcc` replaces the same option in the file.
The other options in the file still apply. ``--allow-*`` and
``--ignore-library`` add to the ones in the file.
