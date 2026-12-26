A duration counts whole milliseconds, so a literal with a part finer than a
millisecond, such as ``T#1.5ms``, is not a value the type holds. It is
reported as :doc:`P2052 </reference/compiler/problems/P2052>` rather than cut
to ``T#1ms``.
