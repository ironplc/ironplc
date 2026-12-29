TwinCAT and CODESYS also accept a literal that leaves out the seconds, such as
``TOD#12:30`` or ``DT#2000-01-01-00:00``; its seconds are zero. It needs the
``--allow-time-of-day-without-seconds`` flag, which the ``codesys`` and
``twincat`` profiles turn on; without it the literal is reported as
:doc:`P0014 </reference/compiler/problems/P0014>`.
