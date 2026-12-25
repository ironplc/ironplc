.. meta::
   :description: Type conversion rules in IronPLC, including implicit type widening for integers, reals, and bit-strings, and explicit conversion functions.

================
Type Conversions
================

IronPLC follows the IEC 61131-3 type hierarchy for conversions between
elementary data types. Some conversions happen implicitly (the compiler inserts
them automatically); others require an explicit conversion function call.

--------------------------
Implicit Type Widening
--------------------------

A value of a narrower type can be passed wherever a wider type is expected.
This applies to function arguments, function return values assigned to
variables, the outputs a call stores (``fb(Q => target)``,
``F(X := 1, Q => target)``), and bare integer literals.

The general rule is: an implicit conversion is allowed when the source type's
full value range is exactly representable in the target type.

IronPLC supports four categories of implicit widening:

1. **Integer widening** — within signed, unsigned, and cross-sign integer types
2. **Integer to real widening** — when the conversion is lossless
3. **Real widening** — ``REAL`` to ``LREAL``, which is always lossless
4. **Bit-string widening** — within the ``ANY_BIT`` family (``BOOL`` excluded)

Integer widening
~~~~~~~~~~~~~~~~

.. list-table:: Implicit integer widening matrix
   :header-rows: 1
   :stub-columns: 1

   * -
     - SINT
     - INT
     - DINT
     - LINT
     - USINT
     - UINT
     - UDINT
     - ULINT
   * - **SINT**
     - =
     - Yes
     - Yes
     - Yes
     - No
     - No
     - No
     - No
   * - **INT**
     - No
     - =
     - Yes
     - Yes
     - No
     - No
     - No
     - No
   * - **DINT**
     - No
     - No
     - =
     - Yes
     - No
     - No
     - No
     - No
   * - **LINT**
     - No
     - No
     - No
     - =
     - No
     - No
     - No
     - No
   * - **USINT**
     - No
     - Yes
     - Yes
     - Yes
     - =
     - Yes
     - Yes
     - Yes
   * - **UINT**
     - No
     - No
     - Yes
     - Yes
     - No
     - =
     - Yes
     - Yes
   * - **UDINT**
     - No
     - No
     - No
     - Yes
     - No
     - No
     - =
     - Yes
   * - **ULINT**
     - No
     - No
     - No
     - No
     - No
     - No
     - No
     - =

Read each row as "source type" and each column as "target type". **Yes** means
the compiler accepts the conversion implicitly. **No** means an explicit
conversion function is required.

Integer to real widening
~~~~~~~~~~~~~~~~~~~~~~~~

An integer type can implicitly widen to a real type when every value of the
source type is exactly representable in the target type. ``REAL`` is a 32-bit
float with a 23-bit mantissa, so it covers integers up to 16 bits. ``LREAL``
is a 64-bit float with a 52-bit mantissa, so it covers all standard integer
types.

.. list-table:: Implicit integer to real widening matrix
   :header-rows: 1
   :stub-columns: 1

   * -
     - REAL
     - LREAL
   * - **SINT**
     - Yes
     - Yes
   * - **INT**
     - Yes
     - Yes
   * - **DINT**
     - No
     - Yes
   * - **LINT**
     - No
     - Yes
   * - **USINT**
     - Yes
     - Yes
   * - **UINT**
     - Yes
     - Yes
   * - **UDINT**
     - No
     - Yes
   * - **ULINT**
     - No
     - Yes

``DINT``, ``LINT``, ``UDINT``, and ``ULINT`` cannot implicitly widen to
``REAL`` because their value ranges exceed the 23-bit mantissa precision. Use
an explicit conversion such as ``DINT_TO_REAL(x)`` or widen to ``LREAL``
instead.

Real to integer is never implicit. Use explicit conversion functions such as
``REAL_TO_INT``.

Real widening
~~~~~~~~~~~~~

A ``REAL`` value (from a variable, field, or return value, not just a bare
literal) can implicitly widen to ``LREAL``. This is always lossless: every
32-bit ``REAL`` value is exactly representable in 64-bit ``LREAL``.

The reverse direction, ``LREAL`` to ``REAL``, can lose precision. Use an
explicit conversion such as ``LREAL_TO_REAL(x)``, or see
:ref:`narrowing-conversions` for the flag that makes it implicit.

Bit-string widening
~~~~~~~~~~~~~~~~~~~

Bit-string types widen by zero-extending to a wider container. ``BOOL`` is
excluded because it has boolean semantics (``TRUE``/``FALSE``), not
numeric bit-container semantics.

.. list-table:: Implicit bit-string widening matrix
   :header-rows: 1
   :stub-columns: 1

   * -
     - BYTE
     - WORD
     - DWORD
     - LWORD
   * - **BYTE**
     - =
     - Yes
     - Yes
     - Yes
   * - **WORD**
     - No
     - =
     - Yes
     - Yes
   * - **DWORD**
     - No
     - No
     - =
     - Yes
   * - **LWORD**
     - No
     - No
     - No
     - =

Widening chains
~~~~~~~~~~~~~~~

- **Signed:** ``SINT`` |rarr| ``INT`` |rarr| ``DINT`` |rarr| ``LINT``
- **Unsigned:** ``USINT`` |rarr| ``UINT`` |rarr| ``UDINT`` |rarr| ``ULINT``
- **Cross-sign:** an unsigned type can widen to a signed type of strictly
  greater bit width (e.g. ``USINT`` |rarr| ``INT``, ``UINT`` |rarr| ``DINT``).
- **Bit-string:** ``BYTE`` |rarr| ``WORD`` |rarr| ``DWORD`` |rarr| ``LWORD``
- **Integer to REAL (lossless):** ``SINT``, ``INT``, ``USINT``, ``UINT`` |rarr| ``REAL``
- **Integer to LREAL (lossless):** all integer types |rarr| ``LREAL``
- **Real (lossless):** ``REAL`` |rarr| ``LREAL``

.. |rarr| unicode:: U+2192

Example
~~~~~~~

.. code-block::

   FUNCTION TAKES_DINT : BOOL
   VAR_INPUT
       in : DINT;
   END_VAR
       TAKES_DINT := in > 0;
   END_FUNCTION

   PROGRAM main
   VAR
       i : INT := 5;
       r : BOOL;
   END_VAR
       (* Accepted: INT widens to DINT *)
       r := TAKES_DINT(in := i);
   END_PROGRAM

Arithmetic on mixed types
~~~~~~~~~~~~~~~~~~~~~~~~~

The same widening decides an arithmetic expression whose operands have
different types. The narrower operand widens to the wider one, the operation
is carried out at the wider type, and the result has that type: ``INT + DINT``
is a ``DINT``, and ``INT + REAL`` is a ``REAL`` computed in floating point. A
bare integer literal takes the other operand's type, so ``d + 1`` is a
``DINT`` and ``r * 2`` a ``REAL``. A bare real literal takes a real operand's
type, ``REAL`` or ``LREAL``; next to an integer it is a ``REAL``, so
``i * 1.5`` on an ``INT`` is a ``REAL`` computed in floating point, while
``d * 1.5`` on a ``DINT`` is an error because ``DINT`` does not widen to
``REAL``. Type the literal as ``LREAL#1.5``, which a ``DINT`` widens to, or
convert the ``DINT``.

When neither operand widens to the other, the expression is an error
(:doc:`P4049 </reference/compiler/problems/P4049>`). ``DINT + REAL`` is one
such pair, because a 32-bit integer does not fit exactly in ``REAL``; so is
``DINT + UDINT``, because neither type holds every value of the other.
Convert one operand explicitly, or widen to a type that holds both, such as
``LREAL`` or ``LINT``. The selection functions ``MIN``, ``MAX``, ``LIMIT``,
``SEL`` and ``MUX`` widen their inputs the same way, and report the same error
for inputs that widen to no one type.

The result is then assigned like any other value, so assigning a ``DINT``
result to an ``INT`` needs an explicit conversion:

.. code-block::

   VAR
       i : INT := 3;
       d : DINT := 100000;
       r : REAL := 1.5;
       x : REAL;
       y : DINT;
   END_VAR
       x := i + r;              (* 4.5: i widens to REAL *)
       x := i * 1.5;            (* 4.5: the literal is a REAL *)
       y := i + d;              (* a DINT result *)
       i := DINT_TO_INT(i + d); (* narrowing needs a conversion *)

----------------------------
Aliases
----------------------------

A type declared as another name for an existing type, such as
``TYPE Speed : INT; END_TYPE``, is compatible wherever the type it names is.
No conversion is needed in either direction, or between two aliases of the
same type. This applies to assignments, to the inputs and results of functions
and to the inputs of function blocks and methods, in every dialect:

.. code-block::

   TYPE
       Speed : INT;
       Name : STRING[80];
   END_TYPE

   FUNCTION SET_SPEED : BOOL
   VAR_INPUT
       target : Speed;
       label : Name;
   END_VAR
       SET_SPEED := target > 0;
   END_FUNCTION

   PROGRAM main
   VAR
       i : INT := 5;
       ok : BOOL;
   END_VAR
       (* Accepted: an INT for a Speed, a string literal for a Name *)
       ok := SET_SPEED(target := i, label := 'conveyor');
   END_PROGRAM

The implicit conversions described above apply through the alias too, and so do
their limits: a ``DINT`` does not fit a ``Speed``, because it does not fit an
``INT``. An alias of an enumeration is the same enumeration, while two
enumerations declared separately are different types.

.. _narrowing-conversions:

----------------------------
Narrowing Conversions
----------------------------

Converting from a wider type to a narrower type (e.g. ``DINT`` to ``INT``) can
lose data, so IronPLC requires an explicit conversion function:

.. code-block::

   VAR
       big : DINT := 100000;
       small : INT;
   END_VAR
       small := DINT_TO_INT(big);  (* explicit narrowing *)

Some compilers, RuSTy among them, narrow an integer without a conversion
function. To compile code that relies on this, pass
``--allow-implicit-integer-conversion``. Any integer or bit-string type then
converts to any other where a value is assigned or passed, including between
signed and unsigned types. The target keeps the low bits of the value:

.. code-block::

   VAR
       big : DINT := 100000;
       small : INT;
       negative : DINT := -1;
       unsigned : UDINT;
   END_VAR
       small := big;          (* -31072, the low 16 bits of 100000 *)
       unsigned := negative;  (* 4294967295, the same 32 bits *)

.. warning::

   With this flag, IronPLC does not report a value that changes. No profile
   enables it, not even ``rusty``: RuSTy itself warns about these
   conversions. Prefer an explicit conversion function in code you can change.

The flag does not apply to ``BOOL``, ``REAL`` or ``LREAL``, to a
``VAR_IN_OUT``, or to the operands of an operator. A constant that the target
cannot hold is still :doc:`P2026 </reference/compiler/problems/P2026>`.

LREAL to REAL
~~~~~~~~~~~~~

An ``LREAL`` does not fit a ``REAL`` either, so IronPLC requires
``LREAL_TO_REAL``. TwinCAT converts without it. Code written for TwinCAT relies
on this where it stores the result of ``EXPT``, which returns ``LREAL`` in the
``twincat`` profile, in a ``REAL``. To compile such code, pass
``--allow-implicit-real-narrowing``. An ``LREAL`` then converts to ``REAL``
where a value is assigned or passed. The target receives the nearest ``REAL``,
the value ``LREAL_TO_REAL`` returns:

.. list-table::
   :header-rows: 1
   :widths: 30 30 40

   * - ``LREAL`` value
     - ``REAL`` value
     - Reason
   * - ``16777217.0``
     - ``16777216.0``
     - ``REAL`` holds about 7 significant digits.
   * - ``1.0E-300``
     - ``0.0``
     - The value is too small for ``REAL``.
   * - ``1.0E300``
     - infinity
     - The value is too large for ``REAL``.

.. warning::

   With this flag, IronPLC does not report a value that changes. No profile
   enables it, not even ``twincat``: TwinCAT itself warns about this
   conversion. Prefer ``LREAL_TO_REAL`` in code you can change.

The flag does not apply to integers: a ``DINT`` still needs ``DINT_TO_REAL``.
Nor does it apply to a ``VAR_IN_OUT``, or to the operands of an operator. A
literal that is too large for ``REAL``, such as ``LREAL#1.0E300``, is always
:doc:`P2040 </reference/compiler/problems/P2040>`, also as an initial value.

----------------------------
Bit-String Types
----------------------------

Bit-string types (``BYTE``, ``WORD``, ``DWORD``, ``LWORD``) support implicit
widening within the bit-string family — see the bit-string widening matrix
above.

``BOOL`` is excluded from bit-string widening. Although IEC 61131-3 places
``BOOL`` under ``ANY_BIT``, it has boolean semantics and is not treated as a
numeric bit container.

Integer literals as bit strings
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

IEC 61131-3 lets an integer literal represent a bit-string value. IronPLC
accepts an integer literal written without a type prefix wherever a ``BYTE``,
``WORD``, ``DWORD`` or ``LWORD`` is expected. The literal can be decimal or
based (``2#``, ``8#``, ``16#``):

.. playground-with-program::
   :vars: flags : WORD := 16#1255; mask : BYTE; low_byte : WORD; is_55 : BOOL;

   mask := 16#0F;                         (* mask = 16#0F *)
   low_byte := flags AND 255;             (* low_byte = 16#0055 *)
   is_55 := (flags AND 16#00FF) = 16#0055;  (* is_55 = TRUE *)

A literal with a sign, such as ``-1``, is an integer and not a bit-string
literal. A bitwise operation on literals, such as ``16#0F AND 16#F0``, is a
bit string, so a bit-string variable accepts it and an integer variable does
not. An arithmetic operation on literals, such as ``16#0F + 1``, is an
integer.

Cross-family widening
~~~~~~~~~~~~~~~~~~~~~

Widening from a bit-string type to an integer type crosses the ``ANY_BIT`` /
``ANY_INT`` boundary and is not part of the IEC 61131-3 standard. IronPLC
supports this as an extension behind three flags, one per rule:
``--allow-cross-family-widening`` for widening to a strictly wider integer,
``--allow-cross-family-conversion`` for the equal-width pairs, and
``--allow-untyped-int-to-bit-string`` for an integer whose width its context
decides. All three are
enabled by default in the ``Rusty``, ``CODESYS`` and ``TwinCAT`` dialects. See
:doc:`/explanation/enabling-dialects-and-features` for how to enable them.

When the flag is enabled, a bit-string type can widen to an integer type of
strictly greater bit width. A bit string and the unsigned integer of its
width, such as ``WORD`` and ``UINT``, convert under a separate flag,
described after the table:

.. list-table:: Cross-family widening: bit-string to integer (requires ``--allow-cross-family-widening``)
   :header-rows: 1
   :stub-columns: 1

   * -
     - SINT
     - INT
     - DINT
     - LINT
     - USINT
     - UINT
     - UDINT
     - ULINT
   * - **BYTE**
     - No
     - Yes
     - Yes
     - Yes
     - No
     - Yes
     - Yes
     - Yes
   * - **WORD**
     - No
     - No
     - Yes
     - Yes
     - No
     - No
     - Yes
     - Yes
   * - **DWORD**
     - No
     - No
     - No
     - Yes
     - No
     - No
     - No
     - Yes
   * - **LWORD**
     - No
     - No
     - No
     - No
     - No
     - No
     - No
     - No

The reverse direction (integer to bit-string) is not implicit, apart from the
equal-width pairs below. Use explicit conversion functions such as
``INT_TO_BYTE``.

A bit string and the unsigned integer of its width — ``BYTE`` and ``USINT``,
``WORD`` and ``UINT``, ``DWORD`` and ``UDINT``, ``LWORD`` and ``ULINT`` —
convert implicitly in both directions, and this is the one case where integer
to bit-string is implicit. It requires the ``--allow-cross-family-conversion``
flag — this converts rather than widens, which is why it is not the widening
flag. The two types of a pair share a slot, so the conversion leaves the bit
pattern unchanged:

.. code-block::

   VAR
       udValue : UDINT := 3000000000;
       dwValue : DWORD := 16#FFFFFFFF;
       dwFromUdint : DWORD;
       udFromDword : UDINT;
   END_VAR
       dwFromUdint := udValue;  (* 16#B2D05E00, the same 32 bits *)
       udFromDword := dwValue;  (* 4294967295, the same 32 bits *)

Signed integer types need an explicit conversion function in both
directions, even at equal width, and so does a bit string and an unsigned
integer of different widths, such as ``UINT`` to ``DWORD``. Without the flag,
IronPLC reports :doc:`P4035 </reference/compiler/problems/P4035>` for the
equal-width pairs too.

An integer whose width its context decides is accepted where a bit-string
type is expected only when ``--allow-untyped-int-to-bit-string`` is enabled.
Such an integer is the result of ``TRUNC``, ``BCD_TO_INT`` or ``SIZEOF``, or
of an arithmetic operation on literals: ``w := TRUNC(r)`` and
``b := 16#0F + 1`` need the flag. An integer literal itself needs no flag
(see `Integer literals as bit strings`_).

Bit-string arithmetic
~~~~~~~~~~~~~~~~~~~~~

IEC 61131-3 defines no arithmetic on bit strings, so ``counter + 1`` where
``counter`` is a ``BYTE`` is an error
(:doc:`P4049 </reference/compiler/problems/P4049>`) unless
``--allow-bit-string-arithmetic`` is enabled. See
:doc:`/explanation/enabling-dialects-and-features` for how to enable it.

With the flag, a ``BYTE``, ``WORD``, ``DWORD`` or ``LWORD`` operand of ``+``,
``-``, ``*``, ``/`` or ``MOD`` is treated as the unsigned integer of its width
(``USINT``, ``UINT``, ``UDINT``, ``ULINT``), and the ordinary widening rules
apply to it:

- Two bit strings give the wider bit string: ``BYTE + WORD`` is a ``WORD``.
- A bit string and a literal keep the bit-string type: ``BYTE#255 + 1`` is
  ``BYTE#0``, wrapping at the width.
- A bit string and a number give what the widening picks: ``BYTE + INT`` is an
  ``INT``, because ``USINT`` widens to ``INT``, but ``WORD + INT`` is an
  error, because ``UINT`` and ``INT`` do not widen to each other.

``MOD`` gives the unsigned remainder: ``DWORD#16#FFFFFFFF MOD 10`` is ``5``.
``BOOL`` is never treated as a number.

----------------------------
Integer and Real Types
----------------------------

Integer types can implicitly widen to ``REAL`` or ``LREAL`` when the conversion
is lossless — see the integer to real widening matrix above.

Converting from a real type to an integer type is never implicit because it
loses the fractional part. Use an explicit conversion function such as
``REAL_TO_INT``, which rounds to the nearest integer, or ``TRUNC``, which
truncates toward zero. See
:doc:`/reference/standard-library/functions/type-conversions` for how a tie
rounds.

Bare (untyped) integer literals like ``0`` or ``42`` can be passed to ``REAL``
or ``LREAL`` parameters because the literal has no declared type and the
compiler infers the target type.

-----------------------------
Explicit Conversion Functions
-----------------------------

IEC 61131-3 defines conversion functions for all type pairs. The naming
convention is ``<SOURCE>_TO_<TARGET>``:

.. code-block::

   INT_TO_REAL(x)      (* integer to real *)
   DINT_TO_INT(x)      (* narrowing: DINT to INT *)
   BYTE_TO_INT(x)      (* bit-string to integer *)
   REAL_TO_INT(x)      (* real to integer, rounds to nearest *)
