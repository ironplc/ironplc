A |string_type| declared without a length holds the default string length,
which the profile selects:

.. list-table::
   :header-rows: 1
   :widths: 50 50

   * - Profile
     - Default length
   * - ``iec61131-3-ed2``, ``iec61131-3-ed3``
     - 254 characters
   * - ``rusty``, ``codesys``, ``twincat``, ``oip``
     - 80 characters

``--policy-default-string-length`` replaces the profile's length with any
length from 0 to 65535 (see :doc:`/reference/compiler/ironplcc`). A value
longer than the string is cut to its length when it is stored, and
``SIZEOF`` of the string is one character more than its length.
