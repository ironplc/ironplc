``STRING_TO_<number>`` converts the literal at the start of the string and
stops at the first character that cannot continue it, so ``'12abc'`` converts
to 12 and ``STRING_TO_INT('12.5')`` to 12. A string that does not start with
a literal converts to 0. The profile selects ``ignore-trailing`` and
``zero`` (see
:ref:`String to Numeric Policies <string-to-numeric-policies>`).
