IEC 61131-3 Edition 3 adds microseconds (``us``) and nanoseconds (``ns``),
such as ``T#1ms500us`` or ``LTIME#1s5ms6us7ns``. They need the
``--allow-sub-millisecond-units`` flag, which the ``iec61131-3-ed3``,
``codesys`` and ``twincat`` profiles turn on; without it they are reported as
:doc:`P0013 </reference/compiler/problems/P0013>`. A duration is stored in
whole milliseconds, so the part of a literal below a millisecond is dropped:
``T#1ms500us`` holds 1 ms.
