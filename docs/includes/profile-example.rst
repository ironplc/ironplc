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
   * - :profiles-selecting:`--policy-string-to-num-failure trap`
     - Stops with runtime error :doc:`V4006 </reference/runtime/problems/V4006>`
   * - :profiles-selecting:`--policy-string-to-num-non-numeric reject, --policy-string-to-num-failure zero`
     - 0
   * - :profiles-selecting:`--policy-string-to-num-non-numeric ignore-trailing`
     - 12
