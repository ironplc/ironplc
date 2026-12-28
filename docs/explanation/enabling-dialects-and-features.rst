===============================
Profiles, Dialects and Features
===============================

IronPLC lets you take code from another PLC environment and use it
without changes. To do that, it needs to know which platform the code was
written for. You tell it by choosing a **profile**.

A profile is one choice that selects three things for the platform it
names:

- a **dialect**: the language the code is written in, as the edition of
  IEC 61131-3 and the extensions (``--allow-*`` flags) the platform
  accepts;
- the **behavior policies**: what a standard operation does where
  platforms disagree, such as what ``STRING_TO_INT('12abc')`` returns;
- a **base set**: the standard functions and function blocks a program
  has without naming a library.

Choose the profile for your platform first. You only need the other
options when your code needs something the profile does not select. See
:doc:`why-profiles` for how platforms differ and why it matters.

---------------------------------
Choose a Profile
---------------------------------

Run ``ironplcc profiles`` to list the profiles, with the dialect and base
set each selects. If you do not choose one, IronPLC uses
``iec61131-3-ed2``, strict IEC 61131-3:2003.

Command Line
^^^^^^^^^^^^

Pass ``--profile`` when running :program:`ironplcc`:

.. code-block:: shell

   ironplcc check --profile twincat main.st

See :doc:`/reference/compiler/ironplcc` for all compiler options.

Visual Studio Code
^^^^^^^^^^^^^^^^^^

Set the :code:`ironplc.profile` setting:

1. Open :menuselection:`File --> Preferences --> Settings`
   (or :menuselection:`Code --> Preferences --> Settings` on macOS).
2. Search for ``ironplc``.
3. Change :guilabel:`Profile` to the platform your code was written for.

Or add it directly to your :file:`settings.json`:

.. code-block:: json

   {
     "ironplc.profile": "twincat"
   }

See :doc:`/reference/editor/settings` for all extension settings.

---------------------------------
Change What a Profile Selects
---------------------------------

When your code needs something the profile does not select, change that
one thing:

- to accept one more language feature, add its ``--allow-*`` flag
  (`Enabling Specific Features`_);
- to change what a standard operation does, add a ``--policy-*``
  selection (`Selecting Behavior Policies`_);
- to change which standard functions and function blocks exist, pass
  ``--base-set`` (`Choosing a Base Set`_);
- to use a different language altogether, pass ``--dialect``
  (`Supported Dialects`_). It replaces only the language: the profile's
  behavior policies and base set stay.

IronPLC applies the options in this order: the profile, then
``--dialect``, then the ``--allow-*`` flags, the ``--policy-*``
selections and ``--base-set``. Each later option changes only what it
names.

---------------------------------
Supported Dialects
---------------------------------

A dialect is the language part of a profile. Each one below lists the
``--allow-*`` flags it enables. A dialect selects no behavior policy and
no base set: the profile does. Run ``ironplcc dialects`` for the same
information from your build of :program:`ironplcc`.

**iec61131-3-ed2** *(default)*
   Strict IEC 61131-3:2003 (Edition 2). No extensions are enabled.
   This is the dialect of the default profile.

   **Enables:** nothing beyond strict IEC 61131-3 (no extensions).


**iec61131-3-ed3**
   Strict IEC 61131-3:2013 (Edition 3). Enables Edition 3 keywords
   including :doc:`LTIME </reference/language/data-types/elementary/ltime>`,
   :doc:`LDATE </reference/language/data-types/elementary/ldate>`,
   :doc:`LTIME_OF_DAY </reference/language/data-types/elementary/ltime-of-day>`,
   :doc:`LDATE_AND_TIME </reference/language/data-types/elementary/ldate-and-time>`,
   :doc:`REF_TO </reference/language/data-types/derived/reference-types>`,
   :doc:`REF </reference/language/data-types/derived/reference-types>`,
   :doc:`NULL </reference/language/data-types/derived/reference-types>`, and the
   :doc:`object-oriented keywords </reference/language/object-orientation/index>`
   (``EXTENDS``, ``IMPLEMENTS``, ``ABSTRACT``, ``INTERFACE``, ``METHOD``,
   ``PROPERTY``, ``THIS``, and ``SUPER``). No extensions.

   **Enables:** ``--allow-long-time-types``, ``--allow-ref-to`` (the
   Edition 3 keywords), ``--allow-partial-access-syntax``,
   ``--allow-fb-inheritance``, ``--allow-property``,
   ``--allow-this-pointer``, ``--allow-enum-explicit-values``,
   ``--allow-continue``, ``--allow-variable-length-arrays``, and
   ``--allow-sub-millisecond-units``.


**rusty**
   RuSTy-compatible dialect. Uses Edition 2 as a base (so Edition 3 type
   names like :doc:`LDT </reference/language/data-types/elementary/ldate-and-time>` remain available as identifiers) and enables
   :doc:`REF_TO </reference/language/data-types/derived/reference-types>` support together with the extensions that RuSTy accepts (listed below).

   **Enables:** ``--allow-c-style-comments``, ``--allow-missing-semicolon``,
   ``--allow-top-level-var-global``, ``--allow-constant-type-params``,
   ``--allow-empty-var-blocks``, ``--allow-time-as-function-name``,
   ``--allow-ref-to``, ``--allow-ref-arithmetic``,
   ``--allow-ref-stack-variables``, ``--allow-ref-type-punning``,
   ``--allow-sizeof``, ``--allow-system-uptime-global``,
   ``--allow-system-time-of-day-global``, ``--allow-cross-family-widening``,
   ``--allow-cross-family-conversion``, ``--allow-untyped-int-to-bit-string``,
   ``--allow-bit-string-arithmetic``, ``--allow-integer-bit-shift``,
   ``--allow-partial-access-syntax``, ``--allow-pragmas``,
   ``--allow-short-circuit-operators``,
   ``--allow-mixed-located-var-declarations``,
   ``--allow-structure-member-address``,
   ``--allow-constant-initializer-expressions``,
   ``--allow-radix-case-labels``, ``--allow-paren-string-length``,
   ``--allow-typed-case-labels``,
   ``--allow-string-length-expression``,
   ``--allow-struct-initializer-expressions``,
   ``--allow-fb-inheritance``, ``--allow-property``,
   ``--allow-this-pointer``, ``--allow-enum-explicit-values``,
   ``--allow-enum-base-type``, ``--allow-continue``,
   ``--allow-keywords-as-names``, ``--allow-radix-subrange-bounds``,
   ``--allow-typed-subrange-default``,
   ``--allow-var-temp-fb-instances``, and ``--allow-program-methods``.


**codesys**
   CODESYS-compatible dialect. Uses Edition 2 as a base and enables the
   long-time-type keywords
   (:doc:`LTIME </reference/language/data-types/elementary/ltime>`,
   :doc:`LDT </reference/language/data-types/elementary/ldate-and-time>`, etc.)
   and :doc:`REF_TO </reference/language/data-types/derived/reference-types>`
   together with the extensions that the CODESYS IDE accepts. The
   implicit :doc:`__SYSTEM_UP_TIME </reference/extension-library/variables/system-uptime>`
   globals are an IronPLC runtime convention rather than a CODESYS feature,
   so this dialect does not enable them. The ``codesys`` base set does,
   because its function ``TIME()`` reads them.

   **Enables:** ``--allow-c-style-comments``, ``--allow-missing-semicolon``,
   ``--allow-top-level-var-global``, ``--allow-constant-type-params``,
   ``--allow-empty-var-blocks``, ``--allow-time-as-function-name``,
   ``--allow-long-time-types``,
   ``--allow-ref-to``, ``--allow-reference-to``, ``--allow-pointer-to``,
   ``--allow-adr``, ``--allow-persistent-var``, ``--allow-var-inst``,
   ``--allow-var-stat``, ``--allow-ref-arithmetic``,
   ``--allow-ref-stack-variables``, ``--allow-ref-type-punning``,
   ``--allow-sizeof``,
   ``--allow-cross-family-widening``,
   ``--allow-cross-family-conversion``, ``--allow-untyped-int-to-bit-string``,
   ``--allow-bit-string-arithmetic``, ``--allow-integer-bit-shift``, ``--allow-partial-access-syntax``,
   ``--allow-pragmas``, ``--allow-short-circuit-operators``,
   ``--allow-mixed-located-var-declarations``,
   ``--allow-constant-initializer-expressions``,
   ``--allow-radix-case-labels``, ``--allow-bit-string-case-selector``,
   ``--allow-typed-case-labels``,
   ``--allow-paren-string-length``,
   ``--allow-struct-initializer-expressions``,
   ``--allow-fb-inheritance``, ``--allow-property``,
   ``--allow-this-pointer``, ``--allow-enum-explicit-values``,
   ``--allow-enum-base-type``, ``--allow-continue``,
   ``--allow-keywords-as-names``, ``--allow-radix-subrange-bounds``,
   ``--allow-typed-subrange-default``,
   ``--allow-conditional-return``, ``--allow-omitted-call-argument``,
   ``--allow-trailing-call-comma``, ``--allow-positional-prefix-call``,
   ``--allow-dotted-enum-value``,
   ``--allow-qualified-names``, ``--allow-var-temp-fb-instances``,
   ``--allow-program-methods``, ``--allow-unary-plus``,
   ``--allow-function-call-statement``, ``--allow-union``,
   ``--allow-function-without-return-type``,
   ``--allow-array-subrange-element``,
   ``--allow-subrange-return-type``, ``--allow-in-out-constant``,
   ``--allow-input-constant``, ``--allow-bit-type``,
   ``--allow-variable-length-arrays``,
   ``--allow-time-of-day-without-seconds``, and
   ``--allow-sub-millisecond-units``.


**twincat**
   Beckhoff TwinCAT-compatible dialect. TwinCAT 3 is built on the CODESYS V3
   runtime, so it uses an Edition 2 base and enables the long-time-type
   keywords
   (:doc:`LTIME </reference/language/data-types/elementary/ltime>`,
   :doc:`LDT </reference/language/data-types/elementary/ldate-and-time>`, etc.)
   along with the extensions TwinCAT shares with CODESYS,
   such as curly-brace pragmas, C-style comments, and the ``AND_THEN`` /
   ``OR_ELSE`` short-circuit operators. Unlike ``codesys``, it does **not** enable the
   ``REF_TO`` / ``REF()`` / ``NULL`` reference extensions: TwinCAT spells
   references ``REFERENCE TO`` (bound with ``REF=``) and pointers
   ``POINTER TO`` (bound with ``ADR()``), which this dialect enables instead
   via ``--allow-reference-to``, ``--allow-pointer-to``, and
   ``--allow-adr``. As with ``codesys``,
   the implicit
   :doc:`__SYSTEM_UP_TIME </reference/extension-library/variables/system-uptime>`
   globals are an IronPLC runtime convention that this dialect does not
   enable, and the ``twincat`` base set does.

   **Enables:** ``--allow-c-style-comments``, ``--allow-missing-semicolon``,
   ``--allow-top-level-var-global``, ``--allow-constant-type-params``,
   ``--allow-empty-var-blocks``, ``--allow-time-as-function-name``,
   ``--allow-long-time-types``,
   ``--allow-reference-to``, ``--allow-pointer-to``, ``--allow-adr``,
   ``--allow-persistent-var``, ``--allow-var-inst``, ``--allow-var-stat``,
   ``--allow-sizeof``, ``--allow-cross-family-widening``,
   ``--allow-cross-family-conversion``, ``--allow-untyped-int-to-bit-string``,
   ``--allow-bit-string-arithmetic``, ``--allow-integer-bit-shift``,
   ``--allow-partial-access-syntax``, ``--allow-pragmas``,
   ``--allow-short-circuit-operators``,
   ``--allow-mixed-located-var-declarations``,
   ``--allow-structure-member-address``,
   ``--allow-constant-initializer-expressions``,
   ``--allow-radix-case-labels``, ``--allow-bit-string-case-selector``,
   ``--allow-typed-case-labels``,
   ``--allow-paren-string-length``,
   ``--allow-struct-initializer-expressions``,
   ``--allow-fb-inheritance``, ``--allow-property``,
   ``--allow-this-pointer``, ``--allow-enum-explicit-values``,
   ``--allow-enum-base-type``, ``--allow-continue``,
   ``--allow-keywords-as-names``, ``--allow-radix-subrange-bounds``,
   ``--allow-typed-subrange-default``,
   ``--allow-conditional-return``, ``--allow-pou-header-semicolon``,
   ``--allow-omitted-call-argument``, ``--allow-trailing-call-comma``,
   ``--allow-positional-prefix-call``,
   ``--allow-positional-after-named-call``,
   ``--allow-dotted-enum-value``, ``--allow-qualified-names``,
   ``--allow-var-temp-fb-instances``, ``--allow-program-methods``,
   ``--allow-unary-plus``, ``--allow-function-call-statement``,
   ``--allow-union``, ``--allow-function-without-return-type``,
   ``--allow-array-subrange-element``, ``--allow-subrange-return-type``,
   ``--allow-in-out-constant``, ``--allow-input-constant``,
   ``--allow-bit-type``, ``--allow-array-element-fb-call``,
   ``--allow-array-element-for-control``,
   ``--allow-function-fb-instances``, ``--allow-variable-length-arrays``,
   ``--allow-time-of-day-without-seconds``, and
   ``--allow-sub-millisecond-units``.


**oip**
   Open Industry Project-compatible dialect, for programs written in the
   simulator's own editor. Experimental. Uses Edition 3 as a base, without
   its ``PROPERTY`` and ``THIS^``, and enables the other forms that OIP
   documents that it reads. It is about the language of your program, not
   about ``--output-format oip``, which works with any dialect. See
   :doc:`/reference/compiler/oip-profile`.

   **Enables:** ``--allow-missing-semicolon``,
   ``--allow-top-level-var-global``, ``--allow-constant-type-params``,
   ``--allow-long-time-types``, ``--allow-ref-to``,
   ``--allow-persistent-var``, ``--allow-ref-stack-variables``,
   ``--allow-partial-access-syntax``, ``--allow-pragmas``,
   ``--allow-mixed-located-var-declarations``,
   ``--allow-structure-member-address``,
   ``--allow-constant-initializer-expressions``,
   ``--allow-typed-case-labels``, ``--allow-paren-string-length``,
   ``--allow-string-length-expression``, ``--allow-fb-inheritance``,
   ``--allow-enum-explicit-values``, ``--allow-continue``,
   ``--allow-enum-base-type``, ``--allow-keywords-as-names``,
   ``--allow-at-as-name``, ``--allow-typed-subrange-default``,
   ``--allow-omitted-call-argument``, ``--allow-dotted-enum-value``,
   ``--allow-qualified-names``, ``--allow-in-out-constant``,
   ``--allow-input-constant``, ``--allow-array-element-fb-call``,
   ``--allow-variable-length-arrays``, and ``--allow-sub-millisecond-units``.


Editions are additive — enabling a later edition includes all features from
earlier editions.

See :doc:`/reference/language/edition-support` for a complete list of
features that require a specific edition.

.. tip::

   Run ``ironplcc dialects`` to see which features each dialect enables.

---------------------------------
Enabling Specific Features
---------------------------------

Individual ``--allow-*`` flags can be combined with any profile to enable
additional features on top of the ones its dialect enables. Flags can only
enable features — they never disable features that a dialect already
includes. To see which flags a dialect already enables, see
`Supported Dialects`_.

.. include:: /includes/allow-flags.rst


Pass the flag when running :program:`ironplcc`:

.. code-block:: shell

   ironplcc check --allow-c-style-comments --allow-empty-var-blocks main.st

Or combine with a profile:

.. code-block:: shell

   ironplcc check --profile iec61131-3-ed3 --allow-c-style-comments main.st

See :doc:`/reference/compiler/ironplcc` for all compiler options.

---------------------------------
Selecting Behavior Policies
---------------------------------

An extension is syntax the parser accepts. A **behavior policy** is
different: it selects what a standard operation *does* where real
platforms disagree, either because IEC 61131-3 leaves the result to the
implementer or because platforms keep a result the standard has since
changed. Each policy has a small set of alternatives, each one what a real
platform documents or is observed to do. The strict default is the
standard's result (or a runtime error where the standard says "error" or
says nothing), and each profile selects the alternative its platform
documents or is observed to do.

Unlike a flag, which can only enable, a ``--policy-*`` selection replaces
the profile's. Policies compose freely with each other and with any
profile, and the selected alternative is compiled into the program, so a
:file:`.iplc` file behaves the same on every runtime that runs it.

``--policy-string-to-num-non-numeric``
   What ``STRING_TO_<numeric>`` treats as convertible when the string has
   characters that are not part of a numeric literal: ``reject`` (default),
   ``ignore-trailing``, or ``ignore-surrounding``.

``--policy-string-to-num-failure``
   What ``STRING_TO_<numeric>`` does when the string is not convertible:
   ``trap`` (default, runtime error
   :doc:`V4006 </reference/runtime/problems/V4006>`) or ``zero``.

``--policy-f-trig-first-call``
   Whether ``F_TRIG`` reports a falling edge on its first call when ``CLK``
   is ``FALSE``: ``edge`` (default, as IEC 61131-3 Edition 2 and 3 declare
   the block) or ``no-edge`` (as Edition 1 did).

``--policy-bcd-invalid-digit``
   What ``BCD_TO_INT`` and a typed decode such as ``WORD_BCD_TO_UINT`` do
   with a nibble above 9: ``trap`` (default,
   runtime error :doc:`V4008 </reference/runtime/problems/V4008>`),
   ``zero``, or ``digit-value``.

``--policy-bcd-overflow``
   What ``INT_TO_BCD`` and a typed encode such as ``UINT_TO_BCD_WORD`` do
   with a value that has more digits than its bit
   string holds: ``trap`` (default, runtime error
   :doc:`V4009 </reference/runtime/problems/V4009>`) or ``low-digits``.

``--policy-shr-negative``
   What ``SHR`` of a negative integer does: ``trap`` (default, runtime error
   :doc:`V4011 </reference/runtime/problems/V4011>`) or ``sign-fill``.

``--policy-library-global-conflict``
   What a bare name means when the project and a library it references both
   declare a global variable of that name: ``ambiguous`` (default, using the
   name is :doc:`P4132 </reference/compiler/problems/P4132>`) or
   ``project-first`` (the project's variable, as CODESYS and TwinCAT
   document).

``--policy-default-string-length``
   The most characters a ``STRING`` or ``WSTRING`` declared without a
   length holds. Unlike the others, this policy takes a length, from 0 to
   65535, rather than one of a set of alternatives.

``--policy-en-eno``
   What an ``EN`` input and an ``ENO`` output that a function block declares
   do: ``execution-control`` (default, the body runs only while ``EN`` is
   ``TRUE``, as IEC 61131-3 says) or ``ordinary`` (variables like any
   other).

``--policy-ltime-storage``
   Whether an ``LTIME``, a 64-bit count of nanoseconds, is signed:
   ``signed-ns`` (default, about ±292 years) or ``unsigned-ns`` (0 to about
   584 years).

``--policy-time-storage``
   Whether a ``TIME``, a 32-bit count of milliseconds, is signed:
   ``signed-ms`` (default, about ±24.8 days) or ``unsigned-ms`` (0 to about
   49.7 days).

The alternatives, their results, and the profiles' selections are on
:doc:`/reference/standard-library/functions/type-conversions`,
:doc:`/reference/standard-library/function-blocks/f-trig`,
:doc:`/reference/standard-library/functions/bcd`,
:doc:`/reference/language/data-types/elementary/string`,
:doc:`/reference/language/pous/function-block`,
:doc:`/reference/language/data-types/elementary/ltime` and
:doc:`/reference/language/data-types/elementary/time`. To compile a
CODESYS program with the strict failure behavior:

.. code-block:: shell

   ironplcc compile --profile codesys --policy-string-to-num-failure trap -o main.iplc main.st

---------------------------------
Choosing a Base Set
---------------------------------

The base set decides which standard functions and function blocks a
program has without naming a library. Platforms differ here: TwinCAT, for
example, declares the string functions and the standard function blocks
in its ``Tc2_Standard`` library, not in the language. A program for such
a platform names the library, and IronPLC reads the reference from the
project file (see :doc:`/reference/compatibility-libraries/index`).

The profile selects the base set of its platform. To compile against a
different one, pass ``--base-set``; it replaces the profile's selection:

.. code-block:: shell

   ironplcc check --profile codesys --base-set iec61131-3-ed2 main.st

Run ``ironplcc profiles`` to list the base sets, and see
:doc:`/reference/base-sets/index` for what each one has.
