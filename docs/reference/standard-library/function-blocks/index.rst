===============
Function Blocks
===============

Standard function blocks defined by IEC 61131-3.

Which of these function blocks a program has depends on the selected base set.
See :ref:`standard-library-availability`.

Timers
------

.. list-table::
   :header-rows: 1
   :widths: 20 80

   * - Function Block
     - Description
   * - :doc:`TON <ton>`
     - On-delay timer
   * - :doc:`TOF <tof>`
     - Off-delay timer
   * - :doc:`TP <tp>`
     - Pulse timer

Counters
--------

.. list-table::
   :header-rows: 1
   :widths: 20 80

   * - Function Block
     - Description
   * - :doc:`CTU <ctu>`
     - Count up
   * - :doc:`CTD <ctd>`
     - Count down
   * - :doc:`CTUD <ctud>`
     - Count up/down

Edge Detection
--------------

.. list-table::
   :header-rows: 1
   :widths: 20 80

   * - Function Block
     - Description
   * - :doc:`R_TRIG <r-trig>`
     - Rising edge detection
   * - :doc:`F_TRIG <f-trig>`
     - Falling edge detection

Bistable
--------

.. list-table::
   :header-rows: 1
   :widths: 20 80

   * - Function Block
     - Description
   * - :doc:`SR <sr>`
     - Set-dominant flip-flop
   * - :doc:`RS <rs>`
     - Reset-dominant flip-flop

.. toctree::
   :maxdepth: 1
   :hidden:

   ton
   tof
   tp
   ctu
   ctd
   ctud
   r-trig
   f-trig
   sr
   rs
