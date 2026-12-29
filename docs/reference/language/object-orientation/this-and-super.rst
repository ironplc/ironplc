==============
THIS and SUPER
==============

``THIS`` and ``SUPER`` name the function block instance a method is running
on. ``THIS^`` is that instance itself, which is how a method reaches a
variable of the function block that one of its own parameters or locals
hides. ``SUPER^`` is the same instance seen as its
:doc:`base type <extends>`, which is how a derived type calls the method it
overrode, or runs the body of its base type. Both are pointers, so both are
written with the dereference operator ``^``. ``THIS`` without it is the
pointer itself, which is how an instance hands its own address to other code.

Neither is a way to reach a second variable of an inherited name: a derived
type cannot redeclare a variable it inherits
(:doc:`P4044 </reference/compiler/problems/P4044>`).

.. |keyword| replace:: ``THIS`` and ``SUPER``
.. |flag| replace:: ``--allow-fb-inheritance``
.. include:: /includes/oop-keyword-flag.rst

``THIS`` also needs the ``--allow-this-pointer`` flag, which every dialect
that enables |flag| enables too. Without it, ``THIS^`` and ``THIS`` are
:doc:`P4143 </reference/compiler/problems/P4143>`. ``SUPER^`` does not need
it.

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Edition 3 (object-oriented programming)
   * - **Support**
     - A method call (``THIS^.Start()``, ``SUPER^.Stop()``) is compiled
       and runs on the instance the calling body runs on. A member
       (``THIS^.speed``) and a call of the base type's body (``SUPER^()``)
       are analyzed but not yet compiled, as is ``THIS`` used as a pointer.
       ``THIS^`` and ``SUPER^`` are not supported as a value on their own
       (:doc:`P9999 </reference/compiler/problems/P9999>`).
       A ``THIS^`` call of a method that a type derived from the calling
       one overrides also reports P9999: it needs dispatch at run time.
       Enable with ``--allow-fb-inheritance``, and ``--allow-this-pointer``
       for ``THIS``; see
       :doc:`/explanation/enabling-dialects-and-features`.

Syntax
------

The dereference operator is required to reach the instance — ``THIS`` and
``SUPER`` are pointers, so ``THIS.count`` is not valid where ``THIS^.count``
is. Whitespace between the keyword and the ``^`` is accepted:

.. code-block:: bnf

   THIS ^ . member
   SUPER ^ . member
   SUPER ^ ( ) ;
   THIS

A dereferenced reference is used wherever a variable is: read from, assigned
to, subscripted, or called.

``SUPER^();`` is a statement that runs the body of the base type on the same
instance. Its argument list is always empty. ``THIS^()`` is not valid.

``THIS`` alone is a value whose type is ``POINTER TO`` the enclosing function
block. It is assigned to, compared with or passed as such a pointer, and
cannot itself be assigned to. Used where another type is expected, it is
:doc:`P2032 </reference/compiler/problems/P2032>`. ``SUPER`` has no such form.

Example
-------

.. code-block::

   FUNCTION_BLOCK FB_Motor
       VAR
           speed : INT;
       END_VAR

       METHOD Stop
           THIS^.speed := 0;
       END_METHOD
   END_FUNCTION_BLOCK

   FUNCTION_BLOCK FB_LoggingMotor EXTENDS FB_Motor
       METHOD Stop
           SUPER^.Stop();
       END_METHOD
   END_FUNCTION_BLOCK

``FB_LoggingMotor`` declares its own ``Stop``, which overrides the one it
inherits. ``SUPER^.Stop()`` calls the overridden base implementation;
writing ``Stop()`` there would call itself.

``SUPER^()`` runs the body of the base type from the body of a derived type,
here before the derived type's own statements:

.. code-block::

   FUNCTION_BLOCK FB_CountingMotor EXTENDS FB_Motor
       VAR
           runs : INT;
       END_VAR
       SUPER^();
       runs := runs + 1;
   END_FUNCTION_BLOCK

``THIS^`` is most useful when a local name hides a member of the instance —
for example a method parameter named after a variable of the function block.
``THIS^.speed`` then names the function block's variable, and ``speed`` alone
names the parameter.

``THIS`` without the ``^`` lets an instance register itself, here in a global
list of pointers:

.. code-block::

   VAR_GLOBAL
       motors : ARRAY[1..10] OF POINTER TO FB_ListedMotor;
       count : INT;
   END_VAR

   FUNCTION_BLOCK FB_ListedMotor
       METHOD Register
           count := count + 1;
           motors[count] := THIS;
       END_METHOD
   END_FUNCTION_BLOCK

``THIS^`` and ``THIS`` are only valid inside a function block: its body, its
methods and its property accessors. ``SUPER^`` also needs a function block that
:doc:`extends <extends>` another. Anywhere else, either is
:doc:`P4074 </reference/compiler/problems/P4074>`.

See Also
--------

- :doc:`extends` — derive from a base type
- :doc:`method` — declare a method on a function block type
- :doc:`abstract` — mark a type as not directly instantiable
- :doc:`interface` — declare an interface
- :doc:`/reference/language/data-types/derived/reference-types` — ``POINTER TO``, the type of ``THIS``
- :doc:`/explanation/object-orientation` — inheritance, interfaces, and
  abstract types explained
- :doc:`/reference/language/pous/function-block` — the ``FUNCTION_BLOCK`` unit
