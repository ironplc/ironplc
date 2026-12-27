The same Structured Text can give different results on different platforms.
For example, platforms disagree about what this conversion returns:

.. code-block::

   parsed := STRING_TO_INT('12abc');

IronPLC gives the result of the platform you choose:

.. list-table::
   :header-rows: 1
   :widths: 50 50

   * - Profile
     - Result
   * - ``iec61131-3-ed2``, ``iec61131-3-ed3``
     - Stops with runtime error :doc:`V4006 </reference/runtime/problems/V4006>`
   * - ``rusty``
     - 0
   * - ``codesys``, ``twincat``, ``oip``
     - 12
