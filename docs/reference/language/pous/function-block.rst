==============
FUNCTION_BLOCK
==============

A function block is a stateful callable unit with input and output
parameters. Function block instances retain their state between calls.

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Section 2.5.2
   * - **Support**
     - Partial

Syntax
------

.. code-block:: bnf

   FUNCTION_BLOCK fb_name
       variable_declarations
       statement_list
   END_FUNCTION_BLOCK

Example
-------

.. code-block::

   FUNCTION_BLOCK Counter
       VAR_INPUT
           reset : BOOL;
       END_VAR
       VAR_OUTPUT
           count : INT;
       END_VAR
       VAR
           internal : INT := 0;
       END_VAR

       IF reset THEN
           internal := 0;
       ELSE
           internal := internal + 1;
       END_IF;
       count := internal;
   END_FUNCTION_BLOCK

Using a Function Block
----------------------

Function blocks must be instantiated as variables before use:

.. code-block::

   PROGRAM main
       VAR
           my_counter : Counter;
           value : INT;
       END_VAR

       my_counter(reset := FALSE);
       value := my_counter.count;
   END_PROGRAM

Outputs are accessed using dot notation on the instance.

Arrays of Instances
-------------------

An array can hold function block instances, each with state of its own.
With ``--allow-array-element-fb-call``, a program calls an element by its
subscripts, and reads its outputs the same way:

.. code-block::

   PROGRAM main
       VAR
           counters : ARRAY[1..3] OF Counter;
           i : INT;
           total : INT;
       END_VAR

       FOR i := 1 TO 3 DO
           counters[i](reset := FALSE);
       END_FOR;
       total := counters[1].count + counters[2].count + counters[3].count;
   END_PROGRAM

A call evaluates the subscripts once, before its inputs, so every part of
the call acts on the same element. A subscript outside the array stops the
program with a runtime error. Calling an element is not part of IEC 61131-3:
without the flag it produces :doc:`P4123 </reference/compiler/problems/P4123>`.

An array of instances can be declared in a program, in either ``VAR`` or
``VAR_TEMP``, as a global, or in a function block's ``VAR``, where each
instance of the block has an array of its own. An array of instances
declared in a function, a method or a function block's ``VAR_TEMP`` cannot
be compiled yet, and neither can a copy of a whole array, of one element, or
of an instance of a function block that holds an array of instances.

Calling Through a Pointer or Reference
--------------------------------------

A call can run the instance that a ``REF_TO`` or ``POINTER TO`` variable
refers to. Write ``^`` after the variable, then the arguments:

.. code-block::

   PROGRAM main
       VAR
           my_counter : Counter;
           p : REF_TO Counter;
       END_VAR

       p := REF(my_counter);
       p^(reset := FALSE);
   END_PROGRAM

What the variable refers to must be a function block instance
(:doc:`P4012 </reference/compiler/problems/P4012>`), and the arguments are
checked against that block. A call through a dereference is checked, but
reports :doc:`P9999 </reference/compiler/problems/P9999>` when compiled: the
instance it refers to may be the one whose body is running.

.. _function-block-arguments:

Arguments
---------

A call passes its inputs by name (``step := 2``) or by position, and reads its
outputs with ``=>``:

- **Positional inputs** go to the ``VAR_INPUT`` parameters in the order the
  function block declares them, and a positional call supplies every one
  (:doc:`/reference/compiler/problems/P4003`).
- **Named and positional inputs** may not be mixed in one call
  (:doc:`/reference/compiler/problems/P4001`).
- **Each parameter** is named at most once in a call
  (:doc:`/reference/compiler/problems/P4024`).
- **An omitted input** keeps its value from the previous call, or its initial
  value on the first call: an instance keeps its variables between calls.
- **A negated output**, ``NOT over => ok``, stores the inverse of a ``BOOL``
  output (:doc:`/reference/compiler/problems/P4083` for any other type).

A call evaluates its inputs in the order the function block declares them,
whatever order the call writes them in, then runs the function block, then
stores its outputs in declaration order.

.. playground::

   FUNCTION_BLOCK Counter
     VAR_INPUT
       step : INT;
       reset : BOOL;
     END_VAR
     VAR_OUTPUT
       count : INT;
     END_VAR
     IF reset THEN
       count := 0;
     ELSE
       count := count + step;
     END_IF;
   END_FUNCTION_BLOCK

   PROGRAM main
     VAR
       counter : Counter;
       value : INT;
     END_VAR
     counter(step := 2, reset := FALSE);  (* named *)
     counter(3, FALSE);                   (* positional, in declaration order *)
     counter(reset := FALSE);             (* step keeps 3 from the previous call *)
     value := counter.count;
   END_PROGRAM

In/Out Variables
----------------

A ``VAR_IN_OUT`` of a function block refers to a variable of the caller, which
each call names by name. The function block reads and writes that variable
itself, so a change inside the function block is in the caller's variable
when the call returns, and one call can name another variable than the last.

.. playground::

   FUNCTION_BLOCK Accumulate
     VAR_IN_OUT
       total : INT;
     END_VAR
     VAR_INPUT
       step : INT;
     END_VAR
     total := total + step;
   END_FUNCTION_BLOCK

   PROGRAM main
     VAR
       acc : Accumulate;
       apples : INT;
       pears : INT;
     END_VAR
     acc(total := apples, step := 2);   (* apples grows by 2 every cycle *)
     acc(total := pears, step := 5);    (* pears grows by 5 every cycle *)
   END_PROGRAM

The rules for the variable a call names are those of a function's
``VAR_IN_OUT`` (see :doc:`function`): a variable, an element of an array or a
field of a structure (:doc:`P4058 </reference/compiler/problems/P4058>`), of
the declared type, where a string may also be longer and a function block
derived (:doc:`P4059 </reference/compiler/problems/P4059>`), that the compiler
can prove is writable
(:doc:`P4060 </reference/compiler/problems/P4060>`). Because the function block
keeps no variable from one call to the next, every call names every
``VAR_IN_OUT``, and from outside the instance ``acc.total`` names nothing.

A ``VAR_IN_OUT`` of an elementary type, a ``STRING`` or an array compiles. One
of a structure type, whose fields the function block reads or writes, and
one of a function block type do not compile yet.

Enable Input and Output
-----------------------

A function block may declare an enable input ``EN`` and an enable output
``ENO``, either or both, and a call names them as arguments:

.. playground::

   FUNCTION_BLOCK Count
       VAR_INPUT
           EN : BOOL := TRUE;
           inc : INT;
       END_VAR
       VAR_OUTPUT
           ENO : BOOL;
           total : INT;
       END_VAR
       total := total + inc;
   END_FUNCTION_BLOCK

   PROGRAM main
       VAR
           c : Count;
           run : BOOL;
           done : BOOL;
       END_VAR
       c(EN := run, inc := 5, ENO => done);
   END_PROGRAM

IEC 61131-3 gives them a meaning: when ``EN`` is ``FALSE`` the body does not
run, the outputs keep the values the last call left them, and ``ENO`` is
``FALSE``; otherwise ``ENO`` is ``TRUE`` and the body runs, and may set
``ENO`` itself. ``EN`` and ``ENO`` must be ``BOOL``
(:doc:`P4127 </reference/compiler/problems/P4127>`). Some platforms instead
treat them as variables like any other. The ``--policy-en-eno`` behavior
policy selects which, at compile time. A profile selects the alternative its
platform uses, and the flag replaces the profile's selection.

``execution-control`` *(default)*
   ``EN`` decides whether the body runs, and ``ENO`` says whether it ran.
   Selected by the :profiles-selecting:`--policy-en-eno execution-control`.

``ordinary``
   ``EN`` and ``ENO`` are variables like any other: the body runs on every
   call, and ``ENO`` is only what the body assigns it. Selected by the
   :profiles-selecting:`--policy-en-eno ordinary`.

``EN`` and ``ENO`` are keywords. They name the enable input and output, and
anywhere else are names only with ``--allow-keywords-as-names``, which the
:dialects-enabling:`--allow-keywords-as-names` enable. Under
``execution-control``, a function or a method that declares them, and a
function block that inherits them, do not compile yet.

See Also
--------

- :doc:`function` — stateless callable unit
- :doc:`program` — top-level executable unit
- :doc:`/reference/standard-library/function-blocks/index` — standard function blocks
