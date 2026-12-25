The return type matches the type of *IN*, which is a ``BYTE``, ``WORD``,
``DWORD`` or ``LWORD``; a ``BOOL`` for *IN* is :doc:`/reference/compiler/problems/P4087`.
*N* is ``INT``.

With ``--allow-integer-bit-shift``, *IN* can also be any integer type, whose
bits move within the width of the type. With ``--allow-cross-family-widening``,
*N* can also be a ``BYTE``, ``WORD`` or ``DWORD``. See
:doc:`/explanation/enabling-dialects-and-features`.
