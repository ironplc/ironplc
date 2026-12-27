IEC 61131-3 Edition 3 adds microseconds (``us``) and nanoseconds (``ns``),
such as ``LTIME#1s5ms6us7ns``. They need the
``--allow-sub-millisecond-units`` flag, which the ``iec61131-3-ed3``,
``codesys`` and ``twincat`` profiles turn on; without it they are reported as
:doc:`P0013 </reference/compiler/problems/P0013>`. An ``LTIME`` counts
nanoseconds, so it holds such a literal exactly. A ``TIME`` counts
milliseconds, so it holds one only where the parts come to whole
milliseconds, as ``T#999us1000ns`` does; ``T#1ms500us`` is reported as
:doc:`P2052 </reference/compiler/problems/P2052>`.
