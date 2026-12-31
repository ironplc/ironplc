=========
Base Sets
=========

A base set is the standard functions and function blocks a program has
without naming a library. Exactly one is selected for each compilation:
the profile selects the base set of its platform, and ``--base-set``
replaces that selection. See
:doc:`/explanation/enabling-dialects-and-features` for how to choose one,
and run ``ironplcc profiles`` for the same information from your build of
:program:`ironplcc`.

Each page under :doc:`/reference/standard-library/index` shows a name as
IEC 61131-3 declares it. A base set decides whether a program has that
name; a :doc:`library </reference/compatibility-libraries/index>` the
program references may declare it differently.

.. list-table::
   :header-rows: 1
   :widths: 20 20 60

   * - Base set
     - Selected by
     - What it has
   * - ``iec61131-3-ed2``
     - ``--profile iec61131-3-ed2`` (the default)
     - Every standard function and function block of IEC 61131-3 Edition 2.
       ``CONCAT`` and the comparisons ``GT``, ``GE``, ``EQ``, ``LE`` and
       ``LT`` take any number of inputs.
   * - ``iec61131-3-ed3``
     - ``--profile iec61131-3-ed3``
     - Every standard function and function block of IEC 61131-3 Edition 3:
       Edition 2's, and ``ATAN2`` and the ``INT`` counters ``CTU_INT``,
       ``CTD_INT`` and ``CTUD_INT``. ``CONCAT`` and the comparisons take any
       number of inputs.
   * - ``rusty``
     - ``--profile rusty``
     - The functions and function blocks RuSTy provides, ``ATAN2`` and the
       ``INT`` counters among them, and ``TIME()``. ``CONCAT`` and the
       comparisons take any number of inputs. See :doc:`rusty`.
   * - ``codesys``
     - ``--profile codesys``
     - Every standard function and function block of IEC 61131-3 Edition 2.
       ``CONCAT`` and the comparisons take exactly two inputs. It also has
       ``TIME()``. See :doc:`codesys`.
   * - ``twincat``
     - ``--profile twincat``
     - The operators TwinCAT has in every project, and
       ``BOOL_TO_STRING``, ``TIME()``, ``ST_LibVersion`` and the overloaded
       ``TO_STRING``. See :doc:`twincat`.
   * - ``oip``
     - ``--profile oip`` (experimental)
     - The functions and function blocks of Edition 3 that the Open Industry
       Project documents. ``CONCAT`` and the comparisons take any number of
       inputs. See :doc:`oip`.

.. toctree::
   :maxdepth: 1

   rusty <rusty>
   codesys <codesys>
   twincat <twincat>
   oip <oip>
