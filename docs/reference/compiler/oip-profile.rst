===============
The oip Profile
===============

The ``oip`` profile is for programs written in the Structured Text editor of
the Open Industry Project (OIP), a plant simulator. OIP runs those programs
with an engine of its own. The profile makes IronPLC read them and run them
as that engine does, for the features IronPLC supports.

.. code-block:: shell

   ironplcc check --profile oip main.st

.. warning::

   This profile is experimental. OIP's language changes quickly, and what the
   profile accepts may change in any release. It follows OIP's
   `language documentation <https://github.com/Open-Industry-Project/Open-Industry-Project/blob/cd4b1d420df19aea7884d25b668b9ac65b511ae1/docs/st-conformance.md>`_
   as of commit ``cd4b1d4``, from December 2026.

--------------------------------------
Profile or Output Format
--------------------------------------

Two options are named ``oip``. They do different things, and neither turns
the other on:

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - What it does
   * - ``--profile oip``
     - Says what language your program is *written in*: the one OIP's own
       editor uses.
   * - ``--output-format oip``
     - Says what IronPLC *writes*: a controller module that OIP loads. Your
       program can use any profile.

To test a TwinCAT program in an OIP scene, use
``--profile twincat --output-format oip``. To compile a program written in
OIP's editor into a module, use ``--profile oip --output-format oip``. See
:doc:`/how-to-guides/integrations/open-industry-project/run-a-program` for how
to load a module.

--------------------------------------
What It Selects
--------------------------------------

- The ``oip`` dialect: IEC 61131-3 Edition 3, and the other forms OIP
  documents that it reads. :doc:`/explanation/enabling-dialects-and-features`
  lists them.
- The behavior policies OIP documents. For example, ``STRING_TO_INT('12abc')``
  is 12, a ``STRING`` with no length holds 80 characters, and ``F_TRIG``
  reports no edge on its first call. Run ``ironplcc profiles`` for all of them.
- The :doc:`oip base set </reference/base-sets/oip>`.

It leaves out what OIP refuses by name, such as ``POINTER TO``,
``REFERENCE TO``, ``VAR_INST``, ``AND_THEN``, ``OR_ELSE``, ``PROPERTY`` with
``GET`` and ``SET``, and ``THIS^``.

OIP's documentation does not say whether it reads ``//`` comments, or a
function called as a statement (``F(x);``). The dialect accepts neither. If
your program needs them, add ``--allow-c-style-comments`` or
``--allow-function-call-statement``.

--------------------------------------
What Does Not Compile
--------------------------------------

The profile does not make every OIP program compile. IronPLC does not support
these features of OIP under any profile:

- ladder, function block diagram and sequential function chart text
  (``LADDER``, ``FBD``, ``INITIAL_STEP``)
- ``CLASS``, ``NAMESPACE`` and ``USING``
- ``THIS.x`` without a ``^``, and the ``PROPERTY_GET`` and ``PROPERTY_SET``
  accessors
- calling a method through an interface
- more than one program instance, connections between programs and globals
  (``PROGRAM P : T(a := b)``), event tasks and ``VAR_ACCESS``
- functions with generic parameters, such as ``ANY_NUM``
- ``CHAR``, ``WCHAR``, ``UCHAR`` and ``USTRING``
- the ``LT#`` prefix. Write ``LTIME#`` instead.
- the last declaration of a ``TYPE`` block without its ``;``, as in
  ``TYPE Mode : (Idle, Run) END_TYPE``. Write ``(Idle, Run);`` instead. A
  structure does not need the ``;``.
- a library prefix that does not name the library that declares the type, as
  in ``JsonLib.Parser``. IronPLC reports
  :doc:`P2046 </reference/compiler/problems/P2046>`. Leave out the prefix.
- the function blocks ``RTC``, ``SEMA`` and ``MUTEX``, the ``MC_`` motion
  blocks, ``ASSERT``, and the other functions :doc:`/reference/base-sets/oip`
  lists

--------------------------------------
What Gives a Different Result
--------------------------------------

These programs compile, but do not do in IronPLC what OIP documents:

.. list-table::
   :header-rows: 1
   :widths: 34 33 33

   * - Program
     - OIP
     - IronPLC
   * - A ``FOR`` loop whose body changes the end value
     - Uses the end value from before the first pass
     - Reads the end value again on every pass
   * - ``MUX`` with a selector out of range
     - 0
     - The nearest input
   * - ``SHL`` or ``SHR`` of a ``DWORD`` or ``LWORD`` by its whole width or
       more
     - 0
     - Shifts by the remainder, so a shift by the whole width changes nothing
   * - ``CTD`` counting down from 0
     - Stops at 0
     - Counts below 0
   * - Storing a value outside a subrange while the program runs
     - Stops the program
     - Stores the value
   * - ``BCD_TO_INT`` of a digit above 9
     - Counts the digit at its raw value
     - The result is 0
   * - ``INT_TO_BCD`` of a negative value
     - 0
     - Encodes the value's bits as an unsigned number
   * - ``TIME``, and the ``ET`` of a timer
     - Can hold a fraction of a millisecond
     - Holds whole milliseconds
   * - ``VAR_CONFIG``
     - Sets the starting value or the address of a program's variable
     - Ignores it, with no message. Set the starting value or the address
       where the program declares the variable.
   * - A function block on a task of its own, such as ``counter`` in
       ``PROGRAM Line WITH Slow : Worker(counter WITH Fast)``
     - Runs the function block on that task
     - Never runs the function block, with no message

IronPLC also differs in what it reports:

- In OIP, a function block of your own named ``TON`` replaces the standard
  one. IronPLC reports :doc:`P4013 </reference/compiler/problems/P4013>` and
  :doc:`P4015 </reference/compiler/problems/P4015>`. Rename your function
  block.
- OIP converts between signed and unsigned integers of the same size.
  IronPLC reports :doc:`P4049 </reference/compiler/problems/P4049>`. Call a
  conversion function such as ``INT_TO_UINT``.
- OIP refuses an assignment to the control variable of a ``FOR`` loop, and
  two ``%M`` variables that share bytes. IronPLC accepts both.

--------------------------------------
Independence
--------------------------------------

IronPLC is not a product of, affiliated with, or endorsed by the Open Industry
Project.

--------------------------------------
See Also
--------------------------------------

- :doc:`/how-to-guides/integrations/open-industry-project/run-a-program`: run
  a program of any profile in OIP
- :doc:`/explanation/why-profiles`: how platforms differ and why it matters
