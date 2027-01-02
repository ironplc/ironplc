A literal can also leave out the seconds, which is an extension, such as
``TOD#12:30`` or ``DT#2000-01-01-00:00``; its seconds are zero. It needs the
``--allow-time-of-day-without-seconds`` flag, which the
:dialects-enabling:`--allow-time-of-day-without-seconds` enable; without it the literal is reported as
:doc:`P0014 </reference/compiler/problems/P0014>`.
