========
FUNCTION
========

A function is a stateless callable unit that returns a single value.
Functions do not retain state between calls.

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Section 2.5.1
   * - **Support**
     - Partial

Syntax
------

.. code-block:: bnf

   FUNCTION function_name : return_type
       variable_declarations
       statement_list
   END_FUNCTION

The function returns a value by assigning to the function name.

Example
-------

.. code-block::

   FUNCTION Square : DINT
       VAR_INPUT
           x : DINT;
       END_VAR

       Square := x * x;
   END_FUNCTION

Functions may have ``VAR_INPUT``, ``VAR_IN_OUT`` and ``VAR_OUTPUT``
parameters and local ``VAR`` variables. Because a function has no state, it
cannot declare or invoke a function block instance; that is reported as
:doc:`P4054 </reference/compiler/problems/P4054>`.

Output Parameters
-----------------

A ``VAR_OUTPUT`` parameter gives the caller a value besides the function's
result. A call stores it in a variable with ``=>`` after the function
returns:

.. code-block::

   FUNCTION DivMod : DINT
       VAR_INPUT
           a : DINT;
           b : DINT;
       END_VAR
       VAR_OUTPUT
           remainder : DINT;
       END_VAR

       DivMod := a / b;
       remainder := a MOD b;
   END_FUNCTION

   quotient := DivMod(a := 7, b := 2, remainder => rest);

An output starts from its initial value on every call, as a local variable
does. It is converted to the type of the variable it is stored in, as an
assigned value is, and one that variable cannot hold is
:doc:`P4035 </reference/compiler/problems/P4035>`. ``NOT done => idle``
stores the inverse of a ``BOOL`` output.

In/Out Parameters
-----------------

A ``VAR_IN_OUT`` parameter is passed by reference: the function reads and
writes the caller's variable, so a change inside the function is visible to
the caller after the call returns.

.. code-block::

   FUNCTION AddTo : DINT
       VAR_INPUT
           amount : DINT;
       END_VAR
       VAR_IN_OUT
           total : DINT;
       END_VAR
       total := total + amount;
       AddTo := total;
   END_FUNCTION

   PROGRAM main
       VAR
           sum : DINT := 100;
           result : DINT;
       END_VAR
       result := AddTo(amount := 42, total := sum);   (* sum is now 142 *)
   END_PROGRAM

The argument for a ``VAR_IN_OUT`` parameter must be a variable
(:doc:`P4058 </reference/compiler/problems/P4058>`) of exactly the
parameter's type (:doc:`P4059 </reference/compiler/problems/P4059>`) that
the compiler can prove is writable: not ``CONSTANT``, and not a ``VAR_INPUT``
of the calling POU (:doc:`P4060 </reference/compiler/problems/P4060>`).

Functions Without a Return Type
-------------------------------

With ``--allow-function-without-return-type``, a function may be declared
without a return type. Such a function returns no value: it is called as a
statement, which ``--allow-function-call-statement`` allows, for what it does,
such as writing its ``VAR_OUTPUT`` and ``VAR_IN_OUT`` parameters.

.. code-block:: bnf

   FUNCTION function_name
       variable_declarations
       statement_list
   END_FUNCTION

.. code-block::

   FUNCTION Increment
       VAR_IN_OUT
           count : DINT;
       END_VAR
       count := count + 1;
   END_FUNCTION

   PROGRAM main
       VAR
           n : DINT;
       END_VAR
       Increment(count := n);   (* n is now 1 *)
   END_PROGRAM

The function's name is not a variable in its body, so there is no result to
assign: assigning to it reports
:doc:`P4007 </reference/compiler/problems/P4007>`. Calling the function in an expression reports
:doc:`P4115 </reference/compiler/problems/P4115>`, and declaring one without
the flag reports :doc:`P4114 </reference/compiler/problems/P4114>`.

Calling a Function
------------------

Functions can be called using positional or named (formal) arguments:

.. code-block::

   (* Positional *)
   result := Square(42);

   (* Named *)
   result := Square(x := 42);

Positional arguments go to the ``VAR_INPUT`` and ``VAR_IN_OUT`` parameters in
the order the function declares them. A positional call supplies every one of
them (:doc:`P4018 </reference/compiler/problems/P4018>`). Named arguments may
be written in any order, each parameter at most once
(:doc:`P4024 </reference/compiler/problems/P4024>`), and the call evaluates
them in the order the function declares its parameters.

A named call may leave out a ``VAR_INPUT``. The input then starts from its
initial value: the one it declares, or its type's initial value when it
declares none. A named call always supplies each ``VAR_IN_OUT``
(:doc:`P4018 </reference/compiler/problems/P4018>`), because the parameter
refers to the caller's variable.

.. playground::

   FUNCTION SCALE : INT
     VAR_INPUT
       x : INT;
       k : INT := 3;
       off : INT := -1;
     END_VAR
     SCALE := x * k + off;
   END_FUNCTION

   PROGRAM main
     VAR
       a : INT;
       b : INT;
     END_VAR
     a := SCALE(x := 4);   (* k is 3 and off is -1, so a is 11 *)
     b := SCALE(k := 5);   (* x is 0, the initial value of an INT, so b is -1 *)
   END_PROGRAM

A named call of a standard function may leave out an input too. A standard
function declares no initial values, so the input starts from the initial
value of the type it has in the call: ``0``, ``FALSE``, ``''`` or ``T#0s``.
An input of a generic type, such as ``MN`` of ``LIMIT``, has the type of the
inputs the call supplies with it. An input such as ``MUX``'s selector ``K`` is
an integer, so it is 0.

.. playground::

   PROGRAM main
     VAR
       b : INT := 9;
       a : INT;
       m : INT;
     END_VAR
     a := LIMIT(IN := b, MX := 5);   (* MN is 0, so a is 5 *)
     m := MUX(IN0 := 4, IN1 := 6);   (* K is 0, so m is 4 *)
   END_PROGRAM

A call that leaves out every input that gives the function its type, such as
``MAX()`` or ``SEL(G := TRUE)``, has no type for the inputs to start from, and
reports :doc:`P4018 </reference/compiler/problems/P4018>`. An input of an
array or a structure type that ``SEL`` or ``MUX`` leaves out starts from the
initial value of its type, field by field and element by element:
``SEL(G := FALSE, IN1 := p)`` gives the initial value of ``p``'s type.

Related Problem Codes
---------------------

- :doc:`/reference/compiler/problems/P4001` — Mixed named and positional arguments
- :doc:`/reference/compiler/problems/P4004` — Output assignment names no output
- :doc:`/reference/compiler/problems/P4018` — Wrong number of arguments
- :doc:`/reference/compiler/problems/P4023` — Named argument is not a parameter
- :doc:`/reference/compiler/problems/P4024` — Parameter named twice
- :doc:`/reference/compiler/problems/P4035` — Output does not fit the variable it is stored in
- :doc:`/reference/compiler/problems/P4083` — Negated output is not a ``BOOL``
- :doc:`/reference/compiler/problems/P4058` — ``VAR_IN_OUT`` argument is not a variable
- :doc:`/reference/compiler/problems/P4059` — ``VAR_IN_OUT`` argument type is not the parameter type
- :doc:`/reference/compiler/problems/P4060` — ``VAR_IN_OUT`` argument cannot be proved writable
- :doc:`/reference/compiler/problems/P4114` — Function without a return type is not enabled
- :doc:`/reference/compiler/problems/P4115` — Function without a return type is called in an expression

See Also
--------

- :doc:`function-block` — stateful callable unit
- :doc:`program` — top-level executable unit
- :doc:`/reference/language/structured-text/function-call` — call syntax
