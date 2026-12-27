IEC 61131-3 declares |fn| extensible: a call can take any number of inputs
after ``IN2``, and compares each input with the next. The result is ``TRUE``
when every comparison is: |chain|. Each input is evaluated once, in order,
even an input compared twice, and every input is evaluated whatever an earlier
comparison gives.

The ``codesys`` and ``twincat`` base sets take exactly two inputs, so a third
input there is :doc:`P4018 </reference/compiler/problems/P4018>`; join
two-input comparisons with ``AND`` instead. The ``iec61131-3-ed2``,
``iec61131-3-ed3``, ``rusty`` and ``oip`` base sets take the extensible form.
