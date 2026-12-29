======
METHOD
======

``METHOD`` declares a named operation on a function block type. A method has
its own parameters and local variables, an optional return type, and a body,
and it runs against the variables of the instance it is called on. Methods
are what an :doc:`interface` describes and what a derived type inherits
through :doc:`EXTENDS <extends>`. A method declaration is terminated by
``END_METHOD``. Methods are part of the object-oriented programming
introduced in IEC 61131-3 Edition 3.

.. |keyword| replace:: ``METHOD``
.. |flag| replace:: ``--allow-fb-inheritance``
.. include:: /includes/oop-keyword-flag.rst

.. note::

   ``END_METHOD`` is the closing keyword of a method declaration and is
   gated by the same flag. Like ``METHOD``, it is an ordinary identifier
   when the flag is not enabled.

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Edition 3 (object-oriented programming)
   * - **Support**
     - Parsed, analyzed, compiled and executed: a declaration is checked,
       and a call is resolved against the declared type of the instance,
       walking the ``EXTENDS`` chain to find the method, and an inherited
       method runs on the variables the instance inherits.
       Enable with
       ``--allow-fb-inheritance``; see
       :doc:`/explanation/enabling-dialects-and-features`.

Syntax
------

A method is declared inside the function block it belongs to, after the
function block's variable blocks and before its body, in any order with its
:doc:`properties <property>`. A method after the body is a syntax error
(:doc:`P0002 </reference/compiler/problems/P0002>`). With
``--allow-program-methods``, a ``PROGRAM`` declares methods in the same
place; without it, a method in a program reports
:doc:`P4108 </reference/compiler/problems/P4108>`. The return type is
optional — a method without one is called for its effect rather than its
value:

.. code-block:: bnf

   METHOD [qualifiers] method_name [: return_type]
       variable_declarations
       [statement_list]
   END_METHOD

The optional :doc:`member qualifiers <member-qualifiers>` (such as
``PRIVATE`` or ``PUBLIC FINAL``) come before the name. The body may be
empty, and an ``ABSTRACT`` method has none.

The return type may be a ``REFERENCE TO`` or ``POINTER TO`` type spelled in
place (``METHOD GetResults : REFERENCE TO ST_Results``); see
:ref:`ref-returning-a-reference`.

Parameters are declared the same way as on a
:doc:`function </reference/language/pous/function>`, with ``VAR_INPUT``,
``VAR_OUTPUT``, and ``VAR_IN_OUT`` blocks; ``VAR`` declares locals of the
method itself.

A method is called on an instance using the same dot notation as a
structure member. The call can be a statement, which discards any return
value, or part of an expression, where it evaluates to the method's return
value:

.. code-block:: bnf

   instance_name.method_name(argument_list);
   variable := instance_name.method_name(argument_list);

A method without a return type has no value to use, so calling it in an
expression reports :doc:`P4057 </reference/compiler/problems/P4057>`.

The instance can be any variable that holds a function block instance: a
field, an element of an array, or what a pointer or reference refers to.
A ``REFERENCE TO`` variable is called on directly, and a ``POINTER TO``
variable through ``^``:

.. code-block::

   axis.drive.Start();
   motors[i].Start();
   pMotor^.Start();
   pMotors[i]^.Start();
   rMotor.Start();             (* rMotor : REFERENCE TO FB_Motor *)
   THIS^.axis.Start();
   speed := pMotor^.GetSpeed();

A variable that does not hold a function block instance, such as a
``POINTER TO INT`` dereferenced, reports
:doc:`P4012 </reference/compiler/problems/P4012>`.

The method to call is chosen from the *declared* type of the instance: the
type's own methods first, then those of its ``EXTENDS`` base, and so on up
the chain.

A pointer or a reference can refer to an instance of a type derived from
the one it is declared with. A call through one, of a method that a type
derived from the declared type overrides, reports
:doc:`P9999 </reference/compiler/problems/P9999>`: it would have to run the
override, which needs dispatch at run time. A call of a method that no
derived type overrides runs the same method whatever the instance is, and is
accepted.

Arguments bind as they do in a function block call (see
:ref:`function block arguments <function-block-arguments>`), and are
evaluated in the order the method declares its parameters, with one
difference: a method keeps nothing between calls, so a call supplies every
``VAR_INPUT`` and ``VAR_IN_OUT``. An omitted one is
:doc:`P4018 </reference/compiler/problems/P4018>`, even when it declares an
initial value. A positional argument goes to a ``VAR_INPUT``, never to a
``VAR_IN_OUT``, which is supplied by name. Calling a method that declares a
``VAR_IN_OUT`` is not supported yet.

Inside a function block, its body and its methods call a method of the
block, or one it inherits, on the instance they run on. The call names the
method alone, or through :doc:`THIS^ <this-and-super>`; the two are the same
call:

.. code-block::

   Stop();
   THIS^.Stop();

A name in such a call is a variable first, then a method of the block, then a
function: a method hides a function of the same name. A call through the
instance the body runs on of a method that a type derived from the block
overrides reports :doc:`P9999 </reference/compiler/problems/P9999>`: it would
have to run the override, which needs dispatch at run time.

A method's ``VAR_OUTPUT`` is stored with ``=>`` after the method returns, as
a function's is (see :doc:`/reference/language/pous/function`), and starts
from its initial value on every call:

.. code-block::

   motor.Measure(rpm => current_rpm);

Example
-------

.. code-block::

   FUNCTION_BLOCK FB_Motor
       VAR
           speed : INT;
       END_VAR

       METHOD SetSpeed
           VAR_INPUT
               newSpeed : INT;
           END_VAR
           speed := newSpeed;
       END_METHOD

       METHOD Stop
           speed := 0;
       END_METHOD

       METHOD IsRunning : BOOL
           IsRunning := speed > 0;
       END_METHOD
   END_FUNCTION_BLOCK

``SetSpeed`` takes one parameter; ``Stop`` takes none. Both act on the
``speed`` variable of the instance they are called on. ``IsRunning`` returns
a value, so it can be used in a condition:

.. code-block::

   PROGRAM Main
       VAR
           motor : FB_Motor;
       END_VAR
       motor.SetSpeed(newSpeed := 1200);
       IF motor.IsRunning() THEN
           motor.Stop();
       END_IF;
   END_PROGRAM

.. _method-limitations:

Current limitations
-------------------

A method with a ``STRING`` or ``WSTRING`` return type reports
:doc:`P9999 </reference/compiler/problems/P9999>` when compiled.

A call on an instance that a field holds, such as ``axis.drive.Start()``,
compiles, to any depth. A call through a pointer or a reference, such as
``pMotor^.Start()`` or ``rMotor.Start()``, is checked, but reports
:doc:`P9999 </reference/compiler/problems/P9999>` when compiled: the
instance it refers to may be the one whose body is running. A call through
``THIS^`` and a field, such as ``THIS^.axis.Start()``, reports
:doc:`P9999 </reference/compiler/problems/P9999>` when compiled; the same
call written ``axis.Start()`` compiles.

A program's methods are checked, but cannot be called yet: a call of one by
its bare name from inside the program reports
:doc:`P9999 </reference/compiler/problems/P9999>`.

A call of an inherited method on the instance the body runs on reports
:doc:`P9999 </reference/compiler/problems/P9999>` when compiled if the method
has a variable that is not an elementary value or a string, such as an array.

See Also
--------

- :doc:`extends` — derive from a base type and inherit its methods
- :doc:`member-qualifiers` — ``PUBLIC``, ``PRIVATE``, ``FINAL`` and the
  other qualifiers
- :doc:`this-and-super` — the instance a method runs on, and its base type
- :doc:`interface` — declare a set of method signatures
- :doc:`implements` — provide the methods declared by an interface
- :doc:`/explanation/object-orientation` — inheritance, interfaces, and
  abstract types explained
- :doc:`/reference/language/pous/function-block` — the ``FUNCTION_BLOCK`` unit
