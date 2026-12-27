=========
Variables
=========

Extension variables provided by IronPLC. These are implicit global
variables injected by the compiler and updated by the VM at runtime.

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Variable
     - Description
   * - :doc:`__SYSTEM_UP_TIME / __SYSTEM_UP_LTIME <system-uptime>`
     - Monotonic uptime since VM start
   * - :doc:`__SYSTEM_TIME_OF_DAY <system-time-of-day>`
     - Time since midnight, UTC

.. toctree::
   :maxdepth: 1
   :hidden:

   system-uptime
   system-time-of-day
