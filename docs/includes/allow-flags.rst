``--allow-c-style-comments``
   Allow C-style comments (``//`` line comments and ``/* */`` block comments).
   These are not part of the IEC 61131-3 standard but are supported by many
   PLC environments.

``--allow-missing-semicolon``
   Allow missing semicolons after keyword statements like ``END_IF`` and
   ``END_STRUCT``. This is an extension, not part of the IEC 61131-3
   standard. It also allows a ``CASE`` branch with no statements at
   all (a label that falls straight through to the next label, ``ELSE``,
   or ``END_CASE``) and a ``CASE`` whose ``ELSE`` is followed directly by
   ``END_CASE`` -- strict IEC 61131-3 only allows these via an explicit
   empty statement (``5: ;``, ``ELSE ;``); this fills in the dropped ``;``.

``--allow-top-level-var-global``
   Allow :code:`VAR_GLOBAL` declarations at the top level of a file,
   outside of a :code:`CONFIGURATION` block. See
   :doc:`/reference/language/variables/scope`. This is an extension, not part of the IEC 61131-3 standard.

``--allow-constant-type-params``
   Allow constant references in type parameters such as array bounds and
   string lengths (e.g., ``ARRAY[1..MY_CONST] OF INT`` or
   ``STRING[MY_CONST]``), and constant expressions as array bounds (e.g.,
   ``ARRAY[0..MY_CONST - 1] OF INT``). See :doc:`/reference/language/data-types/derived/array-types`.
   This is an extension, not part of the IEC 61131-3 standard.

``--allow-empty-var-blocks``
   Allow empty variable blocks (``VAR END_VAR``, ``VAR_INPUT END_VAR``, etc.).
   Some PLC environments permit variable blocks with no declarations.
   This is an extension, not part of the IEC 61131-3 standard.

``--allow-time-as-function-name``
   Allow ``TIME`` to be used as a function name (e.g., ``TIME()``).
   Required for programs such as the OSCAT library that call the vendor
   function ``TIME()``, which the ``codesys``, ``twincat`` and ``rusty``
   :doc:`base sets </reference/base-sets/index>` declare. This is an extension, not part of the IEC 61131-3 standard.

``--allow-long-time-types``
   Allow the IEC 61131-3:2013 long-time-type keywords
   :doc:`LTIME </reference/language/data-types/elementary/ltime>`,
   :doc:`LDATE </reference/language/data-types/elementary/ldate>`,
   :doc:`LTIME_OF_DAY </reference/language/data-types/elementary/ltime-of-day>`
   (``LTOD``), and
   :doc:`LDATE_AND_TIME </reference/language/data-types/elementary/ldate-and-time>`
   (``LDT``). Without this flag those words remain available as ordinary
   identifiers, so Edition 2 code may use them as names.

``--allow-ref-to``
   Allow ``REF_TO``, ``REF()``, and ``NULL`` syntax (standardized in
   IEC 61131-3:2013) without enabling the rest of Edition 3. This is useful
   when you need references but want to keep Edition 2 keyword handling for the
   rest of your code. See
   :doc:`/reference/language/data-types/derived/reference-types`.

``--allow-reference-to``
   Allow the Beckhoff TwinCAT / CODESYS ``REFERENCE TO`` reference type and the
   ``REF=`` binding operator. This is the TwinCAT/CODESYS-facing alternative to
   ``--allow-ref-to``: the two describe the same underlying reference but with
   different surface syntax. The compiler does not restrict flag combinations, so
   ``--allow-ref-to`` and ``--allow-reference-to`` may be set at once. See
   :doc:`/reference/language/data-types/derived/reference-types`.

``--allow-pointer-to``
   Allow the Beckhoff TwinCAT / CODESYS ``POINTER TO`` pointer type. A
   ``POINTER TO`` variable behaves like a ``REF_TO`` reference: reading or
   writing the target requires the explicit dereference operator (``^``),
   unlike ``REFERENCE TO``, which dereferences implicitly. Pointers are
   bound with the ``ADR()`` operator (``--allow-adr``) or the
   ``REF()``/``NULL`` forms from ``--allow-ref-to``. See
   :doc:`/reference/language/data-types/derived/reference-types`.

``--allow-adr``
   Allow the ``ADR()`` address-of operator, which returns a typed pointer to
   a variable for assignment to a ``POINTER TO`` variable
   (``--allow-pointer-to``). Unlike TwinCAT's untyped ``PVOID`` result,
   ``ADR(x)`` in IronPLC has the type ``POINTER TO`` *typeof(x)* and is
   type-checked against the destination pointer's target type. Addresses of
   sub-objects (array elements, structure fields) and pointer arithmetic are
   not supported and are rejected with a diagnostic. See
   :doc:`/reference/extension-library/functions/adr`.

``--allow-persistent-var``
   .. include:: /includes/persistent-var-flag.rst

``--allow-var-inst``
   Allow a ``VAR_INST`` section in a ``METHOD``, whose variables keep their
   values between calls. Running such a method is not supported yet. This is
   an extension, not part of the IEC 61131-3 standard. See
   :doc:`/reference/language/variables/scope`.

``--allow-var-stat``
   Allow a ``VAR_STAT`` section in a ``FUNCTION``, ``FUNCTION_BLOCK`` or
   ``METHOD``, whose variables exist once and keep their values between
   calls. Without this flag, ``VAR_STAT`` is an ordinary name and the
   section is a syntax error (:doc:`P0002 </reference/compiler/problems/P0002>`).
   This is an extension, not part of the IEC 61131-3 standard. See
   :doc:`/reference/language/variables/scope`.

``--allow-ref-arithmetic``
   Allow arithmetic (``+``, ``-``) and ordering comparisons (``<``, ``>``,
   ``<=``, ``>=``) on ``REF_TO`` types. By default, only ``=`` and ``<>``
   are permitted on references.

``--allow-ref-stack-variables``
   Allow ``REF()`` on stack-allocated variables (``VAR_TEMP`` and function
   ``VAR_INPUT``/``VAR_OUTPUT``). Required for OSCAT patterns where the
   reference does not escape the call. This is an extension, not part of the IEC 61131-3 standard.

``--allow-ref-type-punning``
   Allow a reference to a variable of another type that is stored the same
   way (type punning), such as reinterpreting the bits of a ``REAL`` through a
   ``REF_TO DWORD``. A reference to a type that is stored differently, such as
   a ``REF_TO BYTE`` to a ``STRING``, is :doc:`/reference/compiler/problems/P2032`
   with this flag too. This is an extension, not part of the IEC 61131-3 standard.

``--allow-sizeof``
   Allow the ``SIZEOF()`` operator that returns the size in bytes of a
   variable or type. This is an extension supported by CODESYS,
   TwinCAT, and RuSTy. See
   :doc:`/reference/extension-library/functions/sizeof`.

``--allow-system-uptime-global``
   Expose ``__SYSTEM_UP_TIME`` (``TIME``) and ``__SYSTEM_UP_LTIME``
   (``LTIME``) as implicit ``VAR_GLOBAL`` values holding the VM's monotonic
   uptime. This is an IronPLC runtime convention.

``--allow-system-time-of-day-global``
   Expose ``__SYSTEM_TIME_OF_DAY`` (``TIME_OF_DAY``) as an implicit
   ``VAR_GLOBAL`` value holding the time since midnight, UTC. This is an
   IronPLC runtime convention. See
   :doc:`/reference/extension-library/variables/system-time-of-day`.

``--allow-cross-family-widening``
   Allow implicit widening from a bit-string type to a strictly wider
   integer type. For example, passing a ``BYTE`` variable where an ``INT``
   parameter is expected, or as the count of a shift, ``SHR(w, b)``. This is an extension supported by CODESYS,
   TwinCAT, and RuSTy.

``--allow-cross-family-conversion``
   Allow implicit conversion between a bit-string type and the unsigned
   integer type of its width (``BYTE`` and ``USINT``, ``WORD`` and ``UINT``,
   ``DWORD`` and ``UDINT``, ``LWORD`` and ``ULINT``), in both directions. The
   two types share a slot, so this converts rather than widens, and it is the
   one case where an integer converts implicitly to a bit-string. See :doc:`/explanation/type-conversions`. This is an
   extension supported by CODESYS, TwinCAT, and RuSTy.

``--allow-implicit-integer-conversion``
   Allow a value of any integer or bit-string type to be assigned or passed
   where another integer or bit-string type is expected, such as a ``DINT``
   to an ``INT``. A value the target cannot hold keeps its low bits, and
   IronPLC does not report it. No dialect enables this flag. See
   :doc:`/explanation/type-conversions`.

``--allow-implicit-real-narrowing``
   Allow an ``LREAL`` value to be assigned or passed where a ``REAL`` is
   expected. The value is rounded to the nearest ``REAL``, and IronPLC does
   not report it. No dialect enables this flag. See
   :doc:`/explanation/type-conversions`.

``--allow-untyped-int-to-bit-string``
   Allow an integer whose width its context decides where a bit-string type
   is expected. Such an integer is the result of ``TRUNC``, ``BCD_TO_INT`` or
   ``SIZEOF``, or of an arithmetic operation on literals. For example,
   ``w := TRUNC(r)`` where ``w`` is a ``WORD``. An integer literal such as
   ``16#A5`` is accepted as a bit string without this flag. See
   :doc:`/explanation/type-conversions`. This is an extension; the
   ``codesys``, ``twincat`` and ``rusty`` dialects enable it.

``--allow-bit-string-arithmetic``
   Allow the arithmetic operators ``+``, ``-``, ``*``, ``/`` and ``MOD`` (and
   ``ADD``, ``SUB``, ``MUL``, ``DIV`` and ``MOD``) on bit-string operands. For
   example, ``counter := counter + 1`` where ``counter`` is a ``BYTE``. A
   ``BYTE``, ``WORD``, ``DWORD`` or ``LWORD`` operand is treated as the
   unsigned integer of its width, and the result keeps the bit-string type:
   ``BYTE#255 + 1`` is ``BYTE#0``. ``BOOL`` is not included.
   See :doc:`/explanation/type-conversions`. This is an extension supported
   by CODESYS, TwinCAT, and RuSTy.

``--allow-integer-bit-shift``
   Allow an integer as the value that ``SHL``, ``SHR``, ``ROL`` and ``ROR``
   shift, such as ``SHR(i, 1)`` where ``i`` is an ``INT``. IEC 61131-3
   defines the four for bit strings only. The bits move within the width of
   the integer's type; ``--policy-shr-negative`` selects what ``SHR`` of a
   negative integer does. Without this flag
   an integer produces
   :doc:`P4131 </reference/compiler/problems/P4131>`. This is an extension
   supported by CODESYS, TwinCAT, and RuSTy.

``--allow-partial-access-syntax``
   Allow IEC 61131-3:2013 partial-access syntax: the bit form ``.%Xn``
   (e.g., ``myByte.%X3`` to access bit 3 of a ``BYTE``, equivalent to the
   short form ``.n``) and the byte, word, double word, and long word forms
   ``.%Bn``, ``.%Wn``, ``.%Dn``, and ``.%Ln`` (e.g., ``myDword.%B2`` to
   access byte 2 of a ``DWORD``). See
   :doc:`/reference/language/structured-text/bit-access`.

``--allow-pragmas``
   Allow curly-brace pragmas such as ``{attribute 'qualified_only'}`` and
   ``{attribute 'strict'}``. These are CODESYS-core syntax (documented by
   CODESYS itself, and inherited by any IDE built on the CODESYS V3 runtime,
   including Beckhoff TwinCAT and Schneider Electric Machine Expert). A
   pragma is discarded like a comment, except for
   ``{attribute 'qualified_only'}`` on a TwinCAT global variable list (see
   :doc:`/reference/compiler/source-formats/twincat`). Pragmas do not nest; an
   unclosed ``{`` still produces a parse error.

``--allow-short-circuit-operators``
   Allow the ``AND_THEN`` and ``OR_ELSE`` short-circuit boolean
   operators, a Beckhoff/CODESYS extension. Unlike plain ``AND`` and
   ``OR`` (which always evaluate both operands), ``AND_THEN`` only
   evaluates its right operand when the left operand is ``TRUE``, and
   ``OR_ELSE`` only when the left operand is ``FALSE`` — commonly used
   to guard a dereference (``ptr <> 0 AND_THEN ptr^ = 99``). The
   spelling is preserved end to end: the operators are *not* normalized
   to ``AND``/``OR``, since the short-circuit behavior is a real,
   externally-visible difference in TwinCAT/CODESYS. Compiled code
   branches around the right operand, so the guarded expression above
   never dereferences a null pointer.

   Short-circuiting applies to ``BOOL`` operands. ``AND`` and ``OR`` are
   also the bit-string operators, and skipping an operand has no meaning
   for a bit-string result, so ``AND_THEN``/``OR_ELSE`` on bit-string
   operands evaluate both operands and produce the same value ``AND``
   and ``OR`` produce. Like ``AND`` and ``OR``, they accept only ``BOOL``
   and bit-string operands: an integer operand is :doc:`P4049
   </reference/compiler/problems/P4049>`.

``--allow-mixed-located-var-declarations``
   Allow an ``AT``-located variable (complete address like ``AT %IX0.0``,
   or incomplete/wildcard address like ``AT %I*``) inside an otherwise
   plain ``VAR``/``VAR_INPUT``/``VAR_OUTPUT`` block, instead of requiring
   located variables to live in their own dedicated block. The IEC 61131-3
   standard requires located and plain variables to be declared in
   separate blocks; real CODESYS/TwinCAT code commonly mixes them. Without
   this flag, mixing produces problem
   :doc:`P4036 </reference/compiler/problems/P4036>`. A block containing
   *only* located variables is unaffected by this flag — it is standard
   syntax and always allowed.

``--allow-structure-member-address``
   Allow an incomplete address on an element of a :doc:`structure
   </reference/language/data-types/derived/structure-types>`, such as
   ``STRUCT start AT %I* : BOOL; END_STRUCT``. IEC 61131-3:2003 gives one
   only to a variable. IronPLC does not connect the element to an input or
   output: it is an ordinary element. Without this flag, such an element
   produces :doc:`P4138 </reference/compiler/problems/P4138>`. Enabled by
   ``--dialect=rusty`` and ``--dialect=twincat``.

``--allow-constant-initializer-expressions``
   Allow a ``VAR`` initializer or a ``TYPE`` default to be a constant
   *expression* — the name of a declared ``CONSTANT`` variable
   (e.g. ``level : UDINT := DEFAULT_LEVEL;``)
   or arithmetic between literals and such names
   (e.g. ``scaled : LREAL := SCALE*4.0;``) — rather than only a bare
   literal. The IEC 61131-3 standard's initializer grammar permits only
   literals in this position; this extension folds the expression
   to a literal at compile time. Using this form without the flag produces
   :doc:`P4037 </reference/compiler/problems/P4037>`; if the expression
   does not fully reduce to a constant (e.g. it references a
   non-``CONSTANT`` variable), it produces
   :doc:`P4038 </reference/compiler/problems/P4038>`; if a named constant's
   type is not compatible with the variable's, it produces
   :doc:`P4022 </reference/compiler/problems/P4022>`.

``--allow-radix-case-labels``
   Allow a hex, binary, or octal bit-string literal (e.g. ``16#D012``,
   ``2#1010``, ``8#17``) as a ``CASE`` label. The IEC 61131-3 standard
   grammar for a case label permits only a subrange, a *decimal*
   ``signed_integer``, or an enumerated value; radix-prefixed literals are
   separate productions the standard does not include here. Real
   TwinCAT/CODESYS code uses them. The flag also allows them as the bounds
   of a subrange label (``16#01..16#0F:``). Without this flag, such a label
   produces :doc:`P4041 </reference/compiler/problems/P4041>`. A plain
   decimal label (``5:``) is standard syntax and is always allowed.

``--allow-typed-case-labels``
   Allow an integer written with its type, such as ``INT#5`` or
   ``WORD#16#5``, as a ``CASE`` label or a bound of a subrange label
   (``INT#5..INT#7:``). IEC 61131-3:2003 takes a plain integer. Without this
   flag, such a label produces
   :doc:`P4136 </reference/compiler/problems/P4136>`. Enabled by
   ``--dialect=rusty``, ``--dialect=codesys``, and ``--dialect=twincat``.

``--allow-bit-string-case-selector``
   Allow a ``BYTE``, ``WORD``, ``DWORD`` or ``LWORD`` as the selector of a
   ``CASE`` statement, compared as the unsigned integer of its width. IEC
   61131-3 selects on an integer or an enumeration only. Without this flag, a
   bit-string selector produces
   :doc:`P4133 </reference/compiler/problems/P4133>`. This is an extension
   supported by CODESYS and TwinCAT.

``--allow-paren-string-length``
   Allow a string type's maximum length to be delimited with parentheses
   (``STRING(255)``, ``WSTRING(100)``) in addition to the standard square
   brackets (``STRING[255]``). The IEC 61131-3 standard grammar declares a
   string length only with brackets; the parenthesis form is a dialect
   extension. Without this flag, the parenthesis form produces
   :doc:`P4042 </reference/compiler/problems/P4042>`. The bracket form is
   standard syntax and is always allowed, and the delimiters must match
   (``STRING[255)`` is always a syntax error). The renderer normalizes the
   parenthesis form to brackets. The flag applies in every position a string
   type can appear, including as an array element type
   (``ARRAY[1..10] OF STRING(255)``), a function return type, and a
   ``TYPE`` alias.

``--allow-string-length-expression``
   Allow a constant expression as the length of a :doc:`string
   </reference/language/data-types/elementary/string>`, such as
   ``STRING[MAX_LEN * 2]``. IEC 61131-3 takes an integer literal. Without
   this flag, such a length produces
   :doc:`P4139 </reference/compiler/problems/P4139>`. Enabled by
   ``--dialect=rusty``.

``--allow-radix-subrange-bounds``
   Allow a hex, binary, or octal literal (e.g. ``16#FF``, ``2#1010``,
   ``8#17``) as a bound of a subrange type (``INT (16#00..16#FF)``) or of an
   array dimension (``ARRAY[16#0..16#F] OF INT``). The IEC 61131-3 standard
   grammar defines a subrange's bounds as *decimal* ``signed_integer``\ s.
   Without this flag, such a bound produces
   :doc:`P4096 </reference/compiler/problems/P4096>`. The bounds of a
   ``CASE`` subrange label are allowed by ``--allow-radix-case-labels``
   instead.

``--allow-typed-subrange-default``
   Allow an integer written with its type as the default of a :doc:`subrange
   </reference/language/data-types/derived/subrange-types>`, such as
   ``INT(1..5) := INT#3``. IEC 61131-3 takes a plain integer. Without this
   flag, such a default produces
   :doc:`P4137 </reference/compiler/problems/P4137>`. Enabled by
   ``--dialect=rusty``, ``--dialect=codesys``, and ``--dialect=twincat``.

``--allow-struct-initializer-expressions``
   Allow a general (non-constant) expression — such as a pointer
   dereference plus member access (``pDevice^.Delta``) — as the value in a
   structured or call-style initializer's ``name := value`` pairs (e.g.
   ``tonDelta : TON := (PT := pDevice^.Delta);``). The IEC 61131-3 standard
   grammar for a structured initializer value permits only a constant,
   enumerated value, array initializer, or nested structure initializer;
   a value computed at instantiation time is an extension used by
   TwinCAT/CODESYS. Without this flag, such a value produces
   :doc:`P4043 </reference/compiler/problems/P4043>`. A constant value is
   standard syntax and is always allowed. The ``pDevice^.Delta`` example
   spells its pointer with ``REF_TO``, which is a separate extension needing
   ``--allow-ref-to``; not every dialect that enables one enables the other,
   and some spell the same declaration ``POINTER TO FB_Device``.
   :program:`ironplcc dialects` lists the flags each dialect enables.

``--allow-fb-inheritance``
   Allow the IEC 61131-3:2013 :doc:`object-oriented syntax
   </reference/language/object-orientation/index>`:
   ``EXTENDS``/``IMPLEMENTS`` and qualifiers (``ABSTRACT``, ``FINAL``,
   ``PUBLIC``, ...) on ``FUNCTION_BLOCK`` declarations, ``INTERFACE``
   declarations, ``METHOD`` declarations, and ``SUPER``. ``PROPERTY`` and
   ``THIS`` each need a flag of their own as well: ``--allow-property`` and
   ``--allow-this-pointer``. Support beyond parsing varies by keyword — see
   :doc:`/reference/language/object-orientation/index` for what each one
   analyzes and executes today; the parts that are parsed but not yet
   analyzed produce problem
   :doc:`P9999 </reference/compiler/problems/P9999>` rather than a parse
   error. A function block qualifier produces
   :doc:`P4062 </reference/compiler/problems/P4062>` when used without this
   flag, and a method or property in a PLCopen XML file produces
   :doc:`P4107 </reference/compiler/problems/P4107>`. Enabled by
   ``--dialect=iec61131-3-ed3``, ``--dialect=rusty``,
   ``--dialect=codesys``, and ``--dialect=twincat``.

``--allow-property``
   Allow :doc:`PROPERTY </reference/language/object-orientation/property>`
   declarations, a value on a function block that runs a ``GET`` or ``SET``
   accessor when it is read or written. Also needs
   ``--allow-fb-inheritance``, which makes ``PROPERTY`` a keyword. Without
   this flag a property produces
   :doc:`P4142 </reference/compiler/problems/P4142>`. Enabled by
   ``--dialect=iec61131-3-ed3``, ``--dialect=rusty``,
   ``--dialect=codesys``, and ``--dialect=twincat``.

``--allow-this-pointer``
   Allow :doc:`THIS </reference/language/object-orientation/this-and-super>`
   as a pointer to the function block instance: ``THIS^`` to reach the
   instance, and ``THIS`` as a value. Also needs ``--allow-fb-inheritance``,
   which makes ``THIS`` a keyword. Without this flag either form produces
   :doc:`P4143 </reference/compiler/problems/P4143>`. ``SUPER^`` does not
   need it. Enabled by ``--dialect=iec61131-3-ed3``, ``--dialect=rusty``,
   ``--dialect=codesys``, and ``--dialect=twincat``.

``--allow-program-methods``
   Allow :doc:`METHOD </reference/language/object-orientation/method>` and
   :doc:`PROPERTY </reference/language/object-orientation/property>`
   declarations in a ``PROGRAM``, between its variable blocks and its body,
   as in a function block. IEC 61131-3:2013 declares members only in a
   function block, so the ``iec61131-3-ed3`` dialect leaves this flag off.
   Members also need ``--allow-fb-inheritance``, and a property needs
   ``--allow-property``. Calling a program's method
   is not yet supported and produces
   :doc:`P9999 </reference/compiler/problems/P9999>`. Without this flag a
   member in a program produces
   :doc:`P4108 </reference/compiler/problems/P4108>`.

``--allow-unary-plus``
   Allow the unary plus operator, ``+x``, which yields its numeric operand
   unchanged: ``(+x)`` or ``( +    0.5 * x)``. IEC 61131-3 defines only
   negation (``-``) and ``NOT`` as unary operators; a plus sign is part of a
   literal only when written directly against its digits (``+0.5``), which
   is always allowed. Without this flag a unary plus produces
   :doc:`P4110 </reference/compiler/problems/P4110>`. Enabled by
   ``--dialect=codesys`` and ``--dialect=twincat``.

``--allow-function-call-statement``
   Allow a statement that calls a function and discards its result, such as
   ``F_LOG('started');``. The call's arguments are evaluated, its outputs are
   stored and its effects happen as for any other call. IEC 61131-3 calls a
   function only in an expression. A call of a standard function, such as
   ``ABS(x);``, has no effect and does nothing. Without this flag the call
   produces :doc:`P4113 </reference/compiler/problems/P4113>`. Enabled by
   ``--dialect=codesys`` and ``--dialect=twincat``.

``--allow-union``
   Allow :doc:`UNION </reference/language/data-types/derived/union-types>`
   type declarations, ``TYPE U : UNION i : INT; r : REAL; END_UNION;
   END_TYPE``, whose members all share one storage. IEC 61131-3 has no union
   type. IronPLC does not yet execute a union, so a program that holds one
   produces :doc:`P9999 </reference/compiler/problems/P9999>`. Without this
   flag ``UNION`` and ``END_UNION`` are ordinary names, so a union
   declaration is a :doc:`syntax error </reference/compiler/problems/P0002>`.
   Enabled by ``--dialect=codesys`` and ``--dialect=twincat``.

``--allow-function-without-return-type``
   Allow a function declared without a return type, such as
   ``FUNCTION F_LOG`` followed directly by its ``VAR_INPUT``. The function
   returns no value, so it is called only as a statement, and calling it in an
   expression produces :doc:`P4115 </reference/compiler/problems/P4115>`.
   IEC 61131-3 declares every function with a return type. Without this flag
   the declaration produces :doc:`P4114 </reference/compiler/problems/P4114>`.
   Enabled by ``--dialect=codesys`` and ``--dialect=twincat``.

``--allow-array-subrange-element``
   Allow the element type of an :doc:`array
   </reference/language/data-types/derived/array-types>` to be a subrange
   written in place, such as ``ARRAY[1..3] OF UINT(1..10)``. IEC 61131-3
   gives an array's element type by name. Without this flag such an element
   type produces :doc:`P4116 </reference/compiler/problems/P4116>`. A subrange
   written in place as a variable's own type (``n : UINT(0..10)``) is
   standard syntax and is always allowed.
   Enabled by ``--dialect=codesys`` and ``--dialect=twincat``.

``--allow-subrange-return-type``
   Allow a subrange spelled in place as the return type of a function, method
   or property, such as ``METHOD GetOrder : UINT(0..100)``. The result is a
   value of that subrange, as if the subrange had been declared as a named
   type and returned by name, which is the only form IEC 61131-3 allows.
   Without this flag the return type produces
   :doc:`P4118 </reference/compiler/problems/P4118>`. Enabled by
   ``--dialect=codesys`` and ``--dialect=twincat``.

``--allow-in-out-constant``
   Allow a ``VAR_IN_OUT CONSTANT`` block in a function, function block,
   method or program; a property accessor never allows one
   (:doc:`P4122 </reference/compiler/problems/P4122>`). Its parameters are passed like ``VAR_IN_OUT``
   parameters, but the POU may only read them: writing one or taking its
   address is an error, as it is for any constant. A caller passes a
   variable: a literal is an error
   (:doc:`P4058 </reference/compiler/problems/P4058>`), and so is a variable
   declared ``CONSTANT`` or a property
   (:doc:`P4121 </reference/compiler/problems/P4121>`). Without this flag the
   block produces :doc:`P4120 </reference/compiler/problems/P4120>`. Enabled
   by ``--dialect=codesys`` and ``--dialect=twincat``.

``--allow-input-constant``
   Allow a ``VAR_INPUT CONSTANT`` block. Its inputs take their values from the
   caller, by name or by position, like other ``VAR_INPUT`` inputs, and an
   initial value is only the default, so it is optional. The POU may only read
   them: writing one or taking its address is an error, as it is for any
   constant. A function block instance's initializer may set one
   (``c : Control := (gain := 3.0)``), but a statement may not assign one
   through the instance (``c.gain := 3.0``, which produces
   :doc:`P4064 </reference/compiler/problems/P4064>`). Without this flag the
   block produces :doc:`P4126 </reference/compiler/problems/P4126>`. Enabled
   by ``--dialect=codesys`` and ``--dialect=twincat``.

``--allow-variable-length-arrays``
   Allow a ``VAR_IN_OUT`` parameter of a function, function block or method to
   be a :ref:`variable-length array <variable-length-arrays>`, such as
   ``ARRAY[*] OF INT``, which takes an array of any bounds, and declare the
   :doc:`LOWER_BOUND </reference/standard-library/functions/array_bounds>` and
   :doc:`UPPER_BOUND </reference/standard-library/functions/array_bounds>`
   functions. A call that passes an array for such a parameter is not compiled
   yet. Without this flag the array produces
   :doc:`P4128 </reference/compiler/problems/P4128>`, and the two names are
   free for a program to declare. Enabled by ``--dialect=iec61131-3-ed3``,
   ``--dialect=codesys`` and ``--dialect=twincat``.

``--allow-time-of-day-without-seconds``
   Allow a time-of-day or date-and-time literal that leaves out the seconds,
   such as ``TOD#12:30`` or ``DT#2000-01-01-00:00``; its seconds are zero.
   IEC 61131-3 requires the seconds. Without this flag the literal produces
   :doc:`P0014 </reference/compiler/problems/P0014>`. Enabled by
   ``--dialect=codesys`` and ``--dialect=twincat``.

``--allow-sub-millisecond-units``
   Allow the microsecond (``us``) and nanosecond (``ns``) units in a duration
   literal, such as ``LTIME#1s5ms6us7ns``. An ``LTIME`` holds the value
   exactly; a ``TIME``, which counts milliseconds, holds it only when it is
   whole milliseconds. IEC 61131-3 has these units since Edition 3. Without this flag the unit
   produces :doc:`P0013 </reference/compiler/problems/P0013>`. Enabled by
   ``--dialect=iec61131-3-ed3``, ``--dialect=codesys`` and
   ``--dialect=twincat``.

``--allow-function-fb-instances``
   Allow a function block instance declared in a function's ``VAR`` or
   ``VAR_TEMP``, and calls of it and of its methods. IEC 61131-3 lets a
   function invoke only functions. The instance starts again in its initial
   state on every call of the function. An instance in the function's
   ``VAR_TEMP`` also needs ``--allow-var-temp-fb-instances``, and one passed
   by value as an input is still
   :doc:`P4054 </reference/compiler/problems/P4054>`. Without this flag the
   instance produces :doc:`P4124 </reference/compiler/problems/P4124>`.
   Enabled by ``--dialect=twincat``.

``--allow-bit-type``
   Allow the :doc:`BIT </reference/language/data-types/elementary/bit>` data
   type, a one-bit Boolean, as the type of a structure or union member or of a
   function block's variable. With this flag ``BIT`` is a keyword; without it,
   ``BIT`` is an ordinary name and a program may declare a type or a variable
   with it. ``BIT`` used anywhere else produces
   :doc:`P2050 </reference/compiler/problems/P2050>`. Enabled by
   ``--dialect=codesys`` and ``--dialect=twincat``.

``--allow-array-element-fb-call``
   Allow calling an element of an array of
   :doc:`function block </reference/language/pous/function-block>` instances,
   such as ``timers[i](IN := TRUE, PT := T#1S)``. IEC 61131-3 calls a function
   block instance by its name alone. Without this flag such a call produces
   :doc:`P4123 </reference/compiler/problems/P4123>`. Reading an element's
   output, such as ``timers[i].Q``, is always allowed. Enabled by
   ``--dialect=twincat``.

``--allow-array-element-for-control``
   Allow an element of an array as the control variable of a
   :doc:`FOR </reference/language/structured-text/for>` loop, such as
   ``FOR offset[1] := 0 TO 9 DO``. IEC 61131-3 counts with a variable named by
   a plain identifier. Without this flag such a loop produces
   :doc:`P4134 </reference/compiler/problems/P4134>`. Each subscript must be
   an integer literal, or an expression of literals; any other subscript
   produces :doc:`P4135 </reference/compiler/problems/P4135>`. Enabled by
   ``--dialect=twincat``.

``--allow-enum-explicit-values``
   Allow a member of an :doc:`enumeration
   </reference/language/data-types/derived/enumerated-types>` declaration to
   be given an explicit value (e.g. ``(Deutsch := 1, English := 2)``). The
   IEC 61131-3:2003 (Edition 2) grammar lets an enumeration list only bare
   member names, which take consecutive values starting at zero; explicit
   values were added in Edition 3. Without this flag, an explicit value
   produces
   :doc:`P4055 </reference/compiler/problems/P4055>`. A list of bare member
   names is standard syntax and is always allowed, as is a default value
   (``(RED, GREEN, BLUE) := GREEN``), which selects the initial member rather
   than renumbering one.

``--allow-enum-base-type``
   Allow the base-type suffix on an :doc:`enumeration
   </reference/language/data-types/derived/enumerated-types>` declaration
   (e.g. ``(A, B) WORD``), naming a base type; IronPLC stores every
   enumeration as a ``DINT`` whatever it names. IEC 61131-3 has no such form — an enumerated specification is a list
   of member names or another enumerated type's name, and nothing may follow
   it — so the suffix is an extension. Unlike
   ``--allow-enum-explicit-values`` above it is not an Edition 3 addition;
   the two constructs often appear together but are separate questions.
   Without this flag it produces
   :doc:`P4056 </reference/compiler/problems/P4056>`, and the compiler sizes
   the type from the members instead.

``--allow-continue``
   Allow the :doc:`CONTINUE </reference/language/structured-text/continue>`
   statement, which goes on with the next iteration of the innermost ``FOR``,
   ``WHILE``, or ``REPEAT`` loop.
   ``CONTINUE`` was added in Edition 3. Without this flag, ``CONTINUE`` is an
   ordinary identifier, so a ``CONTINUE;`` statement is a syntax error and a
   variable may be named ``continue``.

``--allow-keywords-as-names``
   Allow the keywords ``ON``, ``STEP``, ``R_EDGE``, ``F_EDGE``, ``EN`` and
   ``ENO`` as names of variables and enumeration members, as in
   ``TYPE M : (Off, On); END_TYPE`` or ``VAR_INPUT step : DINT; END_VAR``.
   IEC 61131-3 reserves its keywords for their own use, while other
   toolchains do not reserve these six.
   Each keyword keeps its keyword role in the same program
   (``RESOURCE r ON PLC``, an ``R_EDGE`` input). Without this flag, a name
   from the first four produces
   :doc:`P4095 </reference/compiler/problems/P4095>`. ``EN`` and ``ENO``
   are then names only where the standard uses them: as the enable input and
   output that a function or function block declares, in its body, as a
   call's ``EN :=`` and ``ENO =>`` arguments, and as ``instance.ENO``.
   Anywhere else they are a syntax error.

``--allow-at-as-name``
   Allow the keyword ``AT`` as the name of a variable or an enumeration
   member, as in ``VAR at : INT; END_VAR``. ``AT`` before an address
   (``start AT %IX0.0 : BOOL``) is still the keyword. IEC 61131-3 reserves its
   keywords. Without this flag, such a name produces
   :doc:`P4141 </reference/compiler/problems/P4141>`. No dialect enables this
   flag.

``--allow-conditional-return``
   Allow :doc:`RETURN(condition) </reference/language/structured-text/return>`,
   a ``RETURN`` that happens only when the ``BOOL`` condition is ``TRUE``, as
   if written ``IF condition THEN RETURN; END_IF;``. IEC 61131-3 defines
   ``RETURN`` with no operand. The condition is never the return value of a
   function. Without this flag it produces
   :doc:`P4098 </reference/compiler/problems/P4098>`.

``--allow-pou-header-semicolon``
   Allow a semicolon after the header of a ``PROGRAM``, ``FUNCTION``,
   ``FUNCTION_BLOCK`` or ``METHOD``, before its first variable block, as in
   ``FUNCTION_BLOCK FB_Motor EXTENDS FB_Base;``. The IEC 61131-3 standard
   grammar puts no terminator after a header. The semicolon has no meaning:
   the declaration is the same as without it. Without this flag it produces
   :doc:`P4100 </reference/compiler/problems/P4100>`. A semicolon that a
   variable block does not follow is the standard empty statement at the start
   of the body and is always allowed. A method of an ``INTERFACE`` has no body,
   so the semicolon after its header (``METHOD GetCount : INT;``) needs this
   flag whatever follows it.

``--allow-omitted-call-argument``
   Allow a call argument with no value (``b :=,`` for an input, ``Error=> ,``
   for an output). It is the same as leaving the argument out. The IEC 61131-3
   standard grammar gives every argument a value. Without this flag it produces
   :doc:`P4102 </reference/compiler/problems/P4102>`.

``--allow-trailing-call-comma``
   Allow a comma before the closing parenthesis of a call's argument list. The
   IEC 61131-3 standard grammar has no comma after the last argument. Without
   this flag it produces :doc:`P4103 </reference/compiler/problems/P4103>`.

``--allow-positional-prefix-call``
   Allow a call that passes its first inputs by position and the rest by name,
   as in ``F(x, P := 2.0)``. The positional inputs supply the function's,
   function block's or method's first inputs in declaration order, and an
   input neither supplies is left out as from a call that names its inputs.
   The IEC 61131-3 standard has only calls that name every input and calls
   that give every input by position. Without this flag it produces
   :doc:`P4001 </reference/compiler/problems/P4001>`.

``--allow-positional-after-named-call``
   Allow a call that passes its first inputs by name, in declaration order,
   and the rest by position, as in ``FIND(STR1 := s, '.')``. The positional
   inputs supply the inputs after the named ones, in declaration order, and an
   input neither supplies is left out as from a call that names its inputs.
   The named inputs must be the first inputs, in order: any other positional
   input after a named one, as in ``F(B := 2, 1)``, is still
   :doc:`P4001 </reference/compiler/problems/P4001>`. The IEC 61131-3
   standard has only calls that name every input and calls that give every
   input by position. Without this flag it produces
   :doc:`P4145 </reference/compiler/problems/P4145>`.

``--allow-dotted-enum-value``
   Allow ``Type.value`` as the spelling of a qualified enumerated value,
   besides the standard ``Type#value``. Without this flag it produces
   :doc:`P4104 </reference/compiler/problems/P4104>`.

``--allow-qualified-names``
   Allow a library prefix on a type name, as in ``TcUnit.FB_TestSuite``,
   ``BROTLib.E_Blink.slow`` or, through a library's own references,
   ``SysFile.SysTypes.RTS_IEC_HANDLE``
   (:doc:`P2054 </reference/compiler/problems/P2054>`), and on a function call, as in
   ``Tc2_Math.LTRUNC(x)``, or ``TcUnit.RUN();`` with
   ``--allow-function-call-statement``, and on a global variable, as in
   ``Tc2_System.PI`` or ``STRING(Tc2_System.MAX_STRING_LENGTH)``. IEC 61131-3
   Edition 2 names a type, a function or a variable by its bare identifier.
   The prefix must name the library or project that declares the type
   (:doc:`P2046 </reference/compiler/problems/P2046>`), the function
   (:doc:`P2048 </reference/compiler/problems/P2048>`) or the variable
   (:doc:`P2055 </reference/compiler/problems/P2055>`), and not the one the
   name is written in (:doc:`P2047 </reference/compiler/problems/P2047>`,
   :doc:`P2049 </reference/compiler/problems/P2049>`,
   :doc:`P2056 </reference/compiler/problems/P2056>`). A variable, instance,
   type or program in scope with the prefix's name keeps its meaning:
   ``Lib.F(x)`` is then a method call, and ``Lib.C`` a field. Without this
   flag a prefix on a type name produces
   :doc:`P4105 </reference/compiler/problems/P4105>`, on a function call
   :doc:`P4111 </reference/compiler/problems/P4111>`, and on a global
   variable :doc:`P4146 </reference/compiler/problems/P4146>`.

``--allow-var-temp-fb-instances``
   Allow a function block instance declared in ``VAR_TEMP``. IEC 61131-3
   declares no instance there. Like any temporary variable, the instance
   starts again on every execution of the POU that declares it, in its
   initial state: a program's at the head of every scan, and a function
   block's or a method's at the head of every call. Without this flag it
   produces :doc:`P4106 </reference/compiler/problems/P4106>`.
