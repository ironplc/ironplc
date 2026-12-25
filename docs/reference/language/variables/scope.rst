==============
Variable Scope
==============

IEC 61131-3 provides keywords to control the scope and direction of
variables within program organization units.

.. list-table::
   :widths: 30 70

   * - **IEC 61131-3**
     - Section 2.4.3
   * - **Support**
     - Partial

Scope Keywords
--------------

.. list-table::
   :header-rows: 1
   :widths: 25 45 30

   * - Keyword
     - Description
     - Status
   * - ``VAR``
     - Local variable
     - Supported
   * - ``VAR_INPUT``
     - Input parameter (read-only in callee)
     - Partial
   * - ``VAR_OUTPUT``
     - Output parameter (written by callee)
     - Partial
   * - ``VAR_IN_OUT``
     - In/out parameter (passed by reference)
     - Partial
   * - ``VAR_GLOBAL``
     - Global variable (accessible across POUs)
     - Supported
   * - ``VAR_EXTERNAL``
     - Reference to a global variable
     - Supported
   * - ``VAR_TEMP``
     - Temporary variable, initialized again on every execution
     - Partial
   * - ``VAR_INST``
     - Method variable that keeps its value between calls (language extension)
     - Partial
   * - ``VAR_STAT``
     - Variable that exists once and keeps its value between calls (language extension)
     - Supported

Example
-------

.. code-block::

   FUNCTION_BLOCK MotorControl
       VAR_INPUT
           start : BOOL;
           stop : BOOL;
       END_VAR
       VAR_OUTPUT
           running : BOOL;
       END_VAR
       VAR
           internal_state : INT;
       END_VAR

       IF start AND NOT stop THEN
           running := TRUE;
       ELSIF stop THEN
           running := FALSE;
       END_IF;
   END_FUNCTION_BLOCK

Temporary Variables
-------------------

A :code:`PROGRAM`, :code:`FUNCTION_BLOCK` or :code:`FUNCTION` can declare
temporary variables with :code:`VAR_TEMP`. A temporary variable does not keep
its value between two executions of its POU: each execution starts it again
from its initial value, or from its type's default when it has none.

.. code-block::

   PROGRAM main
       VAR
           total : INT;
       END_VAR
       VAR_TEMP
           delta : INT := 1;
       END_VAR

       delta := delta + 1;   (* delta is 2 on every scan *)
       total := total + delta;
   END_PROGRAM

In a :code:`FUNCTION_BLOCK` or a :code:`FUNCTION`, code generation does not
yet support reading or writing an element or a field of an array or a
structure declared in :code:`VAR_TEMP`; that is reported as
:doc:`P9999 </reference/compiler/problems/P9999>`.

IEC 61131-3 declares no function block instance in :code:`VAR_TEMP`;
declaring one is reported as :doc:`P4106 </reference/compiler/problems/P4106>`.
Declare the instance in :code:`VAR` instead, where it keeps its state.

Method Instance Variables (Language Extension)
----------------------------------------------

.. include:: ../../../includes/requires-dialect-extension.rst

A :code:`METHOD` of a function block can declare variables with
:code:`VAR_INST`. They keep their values between calls, one copy for each
instance of the block, and only the method that declares them can name them.
The section takes no qualifier such as :code:`CONSTANT` or :code:`RETAIN`.

.. code-block::

   FUNCTION_BLOCK Sequence
       METHOD Advance : INT
           VAR_INST
               stage : INT := 0;
           END_VAR

           stage := stage + 1;
           Advance := stage;
       END_METHOD
   END_FUNCTION_BLOCK

Enable with ``--allow-var-inst`` on the command line.

A :code:`VAR_INST` variable of a function block, array or structure type
cannot run yet, as a method cannot use a variable of its block of such a type
either: the statement that uses it is reported as
:doc:`P9999 </reference/compiler/problems/P9999>`. A :code:`VAR_INST`
variable of a :code:`STRING` type compiles, but the program stops with a
runtime error when the method uses it, as with a :code:`STRING` variable of
the block.

Static Variables (Language Extension)
-------------------------------------

.. include:: ../../../includes/requires-dialect-extension.rst

A :code:`FUNCTION`, :code:`FUNCTION_BLOCK` or :code:`METHOD` can declare
variables with :code:`VAR_STAT`. Each exists once: every call of the
function or method and every instance of the function block shares it, and
it keeps its value between calls. It starts with its initial value once,
when the program starts. Only the POU that declares it can name it. The
section takes no qualifier such as :code:`CONSTANT` or :code:`RETAIN`.

.. code-block::

   FUNCTION Counter : INT
       VAR_STAT
           count : INT := 0;
       END_VAR

       count := count + 1;
       Counter := count;
   END_FUNCTION

Enable with ``--allow-var-stat`` on the command line.

Global Variables
----------------

Global variables are declared in a :code:`CONFIGURATION` block, or in one of
its :doc:`resources </reference/language/pous/resource>`, using
:code:`VAR_GLOBAL` and accessed from programs using :code:`VAR_EXTERNAL`.
The :code:`VAR_EXTERNAL` declaration must match the name and type of the
global variable it references; a declaration that does not is reported as
:doc:`P4082 </reference/compiler/problems/P4082>`.

A program cannot declare a variable of its own with the same name as a
global variable; that is reported as
:doc:`P4050 </reference/compiler/problems/P4050>`. A function, function
block or method may reuse a global's name, and within that unit the local
declaration hides the global. Within any one scope, a name is declared at
most once, whether the global scope across every ``VAR_GLOBAL`` block or a
single program organization unit across all of its variable blocks; a
second declaration is reported as
:doc:`P4014 </reference/compiler/problems/P4014>`.

.. playground::

   CONFIGURATION config
     VAR_GLOBAL
       MaxSpeed : INT := 100;
       Readings : ARRAY[1..3] OF INT := [10, 20, 30];
     END_VAR
     RESOURCE resource1 ON PLC
       TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);
       PROGRAM plc_task_instance WITH plc_task : main;
     END_RESOURCE
   END_CONFIGURATION

   PROGRAM main
     VAR_EXTERNAL
       MaxSpeed : INT;
       Readings : ARRAY[1..3] OF INT;
     END_VAR
     VAR
       currentSpeed : INT;
       firstReading : INT;
     END_VAR
     currentSpeed := MaxSpeed;
     firstReading := Readings[1];
   END_PROGRAM

Top-Level Global Variables (Language Extension)
-----------------------------------------------

.. include:: ../../../includes/requires-dialect-extension.rst

Many PLC vendors allow :code:`VAR_GLOBAL` blocks at the top level of a file,
outside of a :code:`CONFIGURATION` block. IronPLC supports this common
extension to improve compatibility with code written for other PLC
environments.

Enable with ``--allow-top-level-var-global`` on the
command line.

.. playground::

   VAR_GLOBAL
     MaxSpeed : INT := 100;
   END_VAR

   PROGRAM main
     VAR_EXTERNAL
       MaxSpeed : INT;
     END_VAR
     VAR
       currentSpeed : INT;
     END_VAR
     currentSpeed := MaxSpeed;
   END_PROGRAM

Programs access top-level globals the same way as configuration globals —
through :code:`VAR_EXTERNAL` declarations that match the name and type.

See Also
--------

- :doc:`declarations` — basic variable syntax
- :doc:`/reference/language/pous/function-block` — function blocks
- :doc:`/reference/language/pous/function` — functions
