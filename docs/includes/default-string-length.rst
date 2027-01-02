A |string_type| declared without a length holds the default string length,
which the profile selects:

.. list-table::
   :header-rows: 1
   :widths: 50 50

   * - Profile
     - Default length
   * - :profiles-selecting:`--policy-default-string-length 254`
     - 254 characters
   * - :profiles-selecting:`--policy-default-string-length 80`
     - 80 characters

``--policy-default-string-length`` replaces the profile's length with any
length from 0 to 65535 (see :doc:`/reference/compiler/ironplcc`). A value
longer than the string is cut to its length when it is stored, and
``SIZEOF`` of the string is one character more than its length.
