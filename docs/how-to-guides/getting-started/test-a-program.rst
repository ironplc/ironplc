==============
Test a Program
==============

This guide shows how to test a program from the command line and in a
continuous integration (CI) job with :program:`ironplcc test`. The command
compiles and runs the program on simulated time, so a test of a five-minute
timer does not take five minutes.

.. include:: /includes/test-exit-status.rst

--------------------
Write a Test Program
--------------------

A test is a ``PROGRAM`` that uses the code under test and logs what it finds.
The ``ADSLOGSTR`` function of the
:doc:`Tc2_System </reference/compatibility-libraries/tc2-system>` library logs a
message. This program checks that a five-minute timer ends on time. Save it as
:file:`timer_test.st`:

.. literalinclude:: ../../../compiler/ironplc-cli/resources/test/test_command/timer_test.st

Log a failed check with ``ADSLOG_MSGTYPE_ERROR``, so that you can tell it from
the other messages.

.. include:: /includes/single-program-limitation.rst

If you have several test programs, keep each one in its own file and run the
command once for each.

------------
Run the Test
------------

Run the program for six minutes of simulated time:

.. code-block:: shell

   ironplcc test --profile twincat --library Tc2_System --library Tc2_Standard --duration 6m timer_test.st

The command prints the messages and says how the run ended:

.. code-block:: text

   [hint] Testing a five-minute timer
   [hint] PASSED: the timer ended on time
   Ran for 360 s of simulated time

To test code that is in other files, give those files too. For a TwinCAT
project, give the project folder and leave out ``--library``: the project names
its libraries.

----------------------
Set the Scan Interval
----------------------

The test program above has a task that runs every 10 ms. A program with no
``CONFIGURATION``, or a task with no ``INTERVAL``, does not say how often it
runs, so give the time between scans:

.. code-block:: shell

   ironplcc test --freewheeling-interval 10ms --duration 1m main.st

-----------
Test in CI
-----------

Because a failed test does not change the exit status, a CI job also has to
look for the messages that your program logs when a check fails. This GitHub
Actions workflow fails when the program does not compile, when it stops with a
runtime problem, and when it logs an error:

.. code-block:: yaml

   name: Test
   on: push
   jobs:
     test:
       runs-on: ubuntu-latest
       steps:
         - uses: actions/checkout@v4
         - name: Install IronPLC
           run: |
             curl -fsSL https://www.ironplc.com/install.sh | sh
             echo "$HOME/.ironplc/bin" >> "$GITHUB_PATH"
         - name: Run the test program
           shell: bash
           run: |
             ironplcc test --profile twincat --library Tc2_System --library Tc2_Standard --duration 6m timer_test.st | tee messages.txt
             ! grep -E '^\[error\]|message\(s\) lost' messages.txt

- ``shell: bash`` matters. It makes the step fail when :program:`ironplcc`
  fails, although its output goes to ``tee``.
- The last line fails the step when a message of error severity is in the
  output, or when the output is not complete.

This works for a program that logs an error only when a check fails. A test
framework may log errors for another reason, such as to print a summary. For
one of those, look for the text that it prints for a failed test.

--------
See Also
--------

- :doc:`/reference/compiler/ironplcc` --- the options, output and exit status of
  :program:`ironplcc test`
- :doc:`check-compile-run-from-cli` --- check, compile and run a program
