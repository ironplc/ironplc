============================================
Run a Program in the Open Industry Project
============================================

The `Open Industry Project <https://github.com/Open-Industry-Project/Open-Industry-Project>`_
(OIP) simulates a plant, such as conveyors, sensors and machines, and runs a
controller against it. This guide shows how to compile an IronPLC program into
a controller module that OIP loads, and how to wire the program's inputs and
outputs to the simulation.

--------------------------------------
Write the Program
--------------------------------------

OIP wires a program's variables to the simulation by name or by direct address.
Declare the variables the simulation writes as inputs, and the variables it
reads as outputs, with ``VAR_INPUT`` and ``VAR_OUTPUT`` or with ``AT %I`` and
``AT %Q`` addresses:

.. code-block::

   PROGRAM Conveyor
     VAR_INPUT
       Eye : BOOL;
     END_VAR
     VAR_OUTPUT
       Run : BOOL;
     END_VAR
     VAR
       Start AT %IX0.3 : BOOL;
     END_VAR
     Run := Eye OR Start;
   END_PROGRAM

   CONFIGURATION Cell
     RESOURCE Plc ON PLC
       TASK Fast(INTERVAL := T#10ms, PRIORITY := 1);
       PROGRAM Line WITH Fast : Conveyor;
     END_RESOURCE
   END_CONFIGURATION

OIP runs each task at its interval. A program without a ``CONFIGURATION``
runs once every simulation step.

--------------------------------------
Compile to a Controller Module
--------------------------------------

Run the following command to compile the program for OIP:

.. code-block:: shell

   ironplcc compile --output-format oip -o line.wasm main.st

The command writes two files with the same name:

- :file:`line.wasm` is the controller module.
- :file:`line.json` is its manifest, which lists the program's tasks and
  variables.

``--output-format oip`` works with every profile, so add the ``--profile`` of
the platform your program is written for, such as ``--profile twincat``. The
``--profile oip`` option is something else: it is for a program written in
OIP's own editor. See :doc:`/reference/compiler/oip-profile`.

OIP finds the manifest by the module's name, so keep the two files together
and keep their names alike.

In the manifest, a program's variable is named after the program instance and
the variable, such as ``Line.Eye``, and a global is named by itself.
An enumeration appears as the integer that stands for its value.

--------------------------------------
Load the Module in OIP
--------------------------------------

In OIP, select :menuselection:`PLC --> Load Compiled Program` and choose
:file:`line.wasm`. OIP reads :file:`line.json` with it. When you compile
again, OIP loads the new files and restarts the program.

To check the files before you load them, run OIP's ``check-module`` script
from a clone of the Open Industry Project repository:

.. code-block:: shell

   npm run check-module -- line.wasm line.json

--------------------------------------
What the Module Supports
--------------------------------------

The module lists variables of the elementary types, ``STRING``, ``WSTRING``
and enumerations. It does not list arrays, structures or function block
instances, or the variables inside them.

A scan that runs too long, such as a loop that never ends, stops the program
with error :doc:`V4010 </reference/runtime/problems/V4010>` instead of running
until OIP cuts it off. OIP shows the error in its PLC panel.

The module limits each scan by counting the jumps and calls it makes, 250,000
of them by default (see :doc:`/explanation/cycle-time-and-fuel`). If a program needs more in one scan, and each scan still
finishes well within OIP's two seconds, raise the limit when you compile:

.. code-block:: shell

   ironplcc compile --output-format oip --oip-fuel-per-scan 1000000 -o line.wasm main.st

Time and date variables appear in the manifest in the units IronPLC holds
them in: milliseconds for ``TIME`` and ``TOD``, days for ``DATE`` and seconds
for ``DT``.

If :program:`ironplcc` cannot write a program as a module, it reports
:doc:`P9005 </reference/compiler/problems/P9005>`.
