.. meta::
   :description: PLC platforms differ in syntax, behavior and built-in functions. Learn why IronPLC has profiles for TwinCAT, CODESYS, RuSTy and strict IEC 61131-3.

=============
Why Profiles?
=============

IEC 61131-3 gives PLC platforms a common language, but the platforms don't
fully agree on what it means. Each one extends the language, chooses its own
answer where the standard leaves a choice, and decides which functions every
program has.

IronPLC is built to work with the code you already have. You choose a
**profile**, and IronPLC follows that platform's syntax, behavior and standard
functions where they differ. There are profiles for TwinCAT, CODESYS, RuSTy,
and strict IEC 61131-3 (Edition 2 and Edition 3), and an experimental one for
the :doc:`Open Industry Project </reference/compiler/oip-profile>`.

You get your platform's rules without needing the platform. IronPLC is free
and open source, and it runs on Windows, macOS, Linux and in CI/CD pipelines,
with no vendor license or PLC required.

--------------------------------------
The Same Code, Different Results
--------------------------------------

.. include:: ../includes/profile-example.rst

None of these results is a mistake. The strict profiles stop because
``'12abc'`` is not a number. The others follow what each platform does.

A difference like this is easy to miss, because the code compiles
everywhere. If you test a TwinCAT program with a tool that follows different
rules, a passing test does not tell you what the program does in TwinCAT.

Try it with the ``codesys`` profile:

.. playground::
   :profile: codesys

   PROGRAM main
      VAR
         parsed : INT;
      END_VAR

      parsed := STRING_TO_INT('12abc');

   END_PROGRAM

Then open the same program with a different profile:

.. playground-link::
   :profile: rusty
   :text: Run it with the rusty profile

   PROGRAM main
      VAR
         parsed : INT;
      END_VAR

      parsed := STRING_TO_INT('12abc');

   END_PROGRAM

.. playground-link::
   :profile: iec61131-3-ed2
   :text: Run it with the strict iec61131-3-ed2 profile

   PROGRAM main
      VAR
         parsed : INT;
      END_VAR

      parsed := STRING_TO_INT('12abc');

   END_PROGRAM

--------------------------------------
Where Platforms Differ
--------------------------------------

Syntax
^^^^^^

Platforms add to the language, and not always in the same way. TwinCAT
declares a pointer with ``POINTER TO``. RuSTy and Edition 3 of the standard
have ``REF_TO`` instead, and CODESYS code can use both. A compiler that knows
only the standard rejects ``POINTER TO`` as a syntax error.

In a profile, this part is the **dialect**.

Behavior
^^^^^^^^

Platforms can accept the same code and run it differently:

- ``F_TRIG`` detects a falling edge. When its input is ``FALSE`` on the very
  first call, the strict profiles report an edge. The
  :profiles-selecting:`--policy-f-trig-first-call no-edge` do not. In a real program, that is the difference
  between an action running at startup or not.
- A ``STRING`` declared without a length holds 80 characters under the
  :profiles-selecting:`--policy-default-string-length 80`, and 254 under the strict profiles.
  Longer text is cut.

In a profile, these choices are the **behavior policies**.

Standard Functions
^^^^^^^^^^^^^^^^^^

Platforms differ in what a program has before it names any library. The
standard includes the ``TON`` timer. In TwinCAT, ``TON`` comes from the
``Tc2_Standard`` library, and a project that does not reference that library
does not have it.

In a profile, this part is the **base set**.

--------------------------------------
What This Makes Possible
--------------------------------------

- **Check code with the right rules.** IronPLC reports problems in your code,
  not the places where your platform differs from the standard.
- **Test every change automatically.** A CI/CD pipeline can check and run
  your control logic on an ordinary build machine. See
  :doc:`/how-to-guides/coming-from/twincat/run-twincat-projects` for a TwinCAT example.
- **See what changes between platforms.** Run the same code under two
  profiles and compare the results before you move it.

--------------------------------------
What a Profile Does Not Do
--------------------------------------

A profile does not reproduce everything about a platform:

- It covers the differences IronPLC knows about. Run ``ironplcc profiles`` to
  list the behaviors each profile selects, and ``ironplcc dialects`` to list
  the language features.
- It does not include every vendor library. See
  :doc:`/reference/compatibility-libraries/index` for the ones IronPLC
  bundles.
- It does not provide I/O mapping or the timing of the platform's hardware.

Test on the target platform before you rely on a program there.

IronPLC is an independent project. It is not affiliated with or endorsed by
the vendors of these platforms. See :doc:`/trademarks`.

--------------------------------------
See Also
--------------------------------------

- :doc:`enabling-dialects-and-features` — how to choose a profile and change
  what it selects
- :doc:`/how-to-guides/coming-from/twincat/index` — using IronPLC with TwinCAT projects
- :doc:`/reference/base-sets/index` — the standard functions each profile has
