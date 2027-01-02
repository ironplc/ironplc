======
F_TRIG
======

Falling edge detector. Output ``Q`` is ``TRUE`` for one scan cycle when the
input ``CLK`` transitions from ``TRUE`` to ``FALSE``.

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Section 2.5.2.3.2
   * - **Support**
     - Supported

.. rubric:: Inputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - ``CLK``
     - ``BOOL``
     - Signal to monitor for falling edge

.. rubric:: Outputs

.. list-table::
   :header-rows: 1
   :widths: 20 20 60
   :align: left

   * - Name
     - Type
     - Description
   * - ``Q``
     - ``BOOL``
     - Edge output (TRUE for one scan on falling edge)

Behavior
--------

The function block remembers whether ``CLK`` was ``TRUE`` at its previous
call. When ``CLK`` changes from ``TRUE`` to ``FALSE``, the output ``Q`` is
``TRUE`` for one scan cycle. On all subsequent scans where ``CLK`` remains
``FALSE``, ``Q`` is ``FALSE``. When ``CLK`` is ``TRUE``, ``Q`` is always
``FALSE``.

First Call
----------

The first call has no previous call to compare with, and real platforms
disagree about it. IEC 61131-3 Edition 2 and Edition 3 declare ``F_TRIG``
as though ``CLK`` had been ``TRUE`` before the first call, so a first call
with ``CLK`` ``FALSE`` is a falling edge. Edition 1 declared it as though
``CLK`` had been ``FALSE``, and some platforms still behave that
way. The ``--policy-f-trig-first-call`` behavior policy selects which, at
compile time. A profile selects the alternative its platform uses, and the
flag replaces the profile's selection.

``edge`` *(default)*
   A first call with ``CLK`` ``FALSE`` sets ``Q`` to ``TRUE``; ``Q`` is
   ``FALSE`` after the next call if ``CLK`` stays ``FALSE``. Selected by
   the :profiles-selecting:`--policy-f-trig-first-call edge`.

``no-edge``
   ``Q`` stays ``FALSE`` until ``CLK`` has been ``TRUE``. Selected by the
   :profiles-selecting:`--policy-f-trig-first-call no-edge`.

Under both alternatives, a first call with ``CLK`` ``TRUE`` leaves ``Q``
``FALSE``, and every later call behaves as described under `Behavior`_.

Example
-------

Under the default ``edge`` alternative, ``CLK`` starting ``FALSE`` is a
falling edge on the first scan.

.. playground::
   :profile: iec61131-3-ed2

   PROGRAM main
      VAR
         edge1 : F_TRIG;
         detected : BOOL;
      END_VAR

      edge1(CLK := FALSE, Q => detected);
      (* detected is TRUE on the first scan only *)
   END_PROGRAM

Under ``no-edge``, selected here by the ``codesys`` profile, the same
program detects nothing, because ``CLK`` never was ``TRUE``.

.. playground::
   :profile: codesys

   PROGRAM main
      VAR
         edge1 : F_TRIG;
         detected : BOOL;
      END_VAR

      edge1(CLK := FALSE, Q => detected);
      (* detected stays FALSE: CLK never fell from TRUE to FALSE *)
   END_PROGRAM

.. include:: /includes/base-set-note.rst

See Also
--------

- :doc:`r-trig` — rising edge detector
