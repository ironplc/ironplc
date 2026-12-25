.. meta::
   :description: Cycle time sets how often an IronPLC program runs. Fuel limits how much work it may do. Learn what each one means and which tools use them.

===================
Cycle Time and Fuel
===================

Two numbers control how a program runs in IronPLC:

- **Cycle time** is how often the program runs. It is a length of time, such
  as 100 ms.
- **Fuel** is how much work the program may do before IronPLC stops it. It is
  a count, not a length of time.

Cycle time is part of IEC 61131-3, as the ``INTERVAL`` of a task. Fuel is not
in the standard. IronPLC adds it so that a tool can safely run a program that
might never finish.

.. list-table::
   :header-rows: 1
   :widths: 28 36 36

   * -
     - Cycle time
     - Fuel
   * - Question it answers
     - How often does the program run?
     - How much may the program do?
   * - Measured in
     - Time
     - Loop passes, skipped code and calls
   * - Who sets it
     - You, with a task's ``INTERVAL``
     - The tool that runs the program
   * - When a program exceeds it
     - The next cycle starts late
     - The program stops with :doc:`/reference/runtime/problems/V4010`

--------------------------------------
Cycle Time
--------------------------------------

A PLC runs your program over and over. Each run is one **cycle**, also called
a **scan**. The cycle time is the time from the start of one cycle to the
start of the next. You set it with the ``INTERVAL`` of the program's task:

.. code-block::

   TASK plc_task(INTERVAL := T#100ms, PRIORITY := 1);

A program in this task starts every 100 ms, which is ten times per second.

Cycle time is not how long the program takes to run. That is the **execution
time**, and it is usually much shorter. If the program above takes 8 ms to
run, it waits for the other 92 ms:

.. code-block:: text

   |<------- cycle time: 100 ms ------->|<------- cycle time: 100 ms ------->|
   | runs: 8 ms |         waits         | runs: 8 ms |         waits         |

.. note::

   Some PLC tools use "cycle time" to mean the execution time. In IronPLC it
   always means the time between starts.

You choose the cycle time, but the execution time depends on the computer. If
a cycle takes longer than the cycle time, the next one starts late and the
runtime keeps going. The playground is stricter: it stops the program with
:doc:`/reference/runtime/problems/V4003`. For more about how the runtime
schedules tasks, see :doc:`execution-cycle`.

A task with no ``INTERVAL`` is *freewheeling*. It has no cycle time of its
own, because each cycle starts as soon as the previous one finishes.

--------------------------------------
Time Moves Once per Cycle
--------------------------------------

Timers such as ``TON`` depend on the cycle time. IronPLC sets the program's
time once, at the start of each cycle, and it does not change until the next
cycle starts. A timer can therefore finish only when a new cycle begins. With
a cycle time of 100 ms, a 250 ms timer finishes at 300 ms.

Run this program and watch ``elapsed``. It moves in steps of one cycle time,
which the playground takes from its :guilabel:`Interval` setting:

.. playground::

   PROGRAM main
      VAR
         cycles : DINT;
         delay : TON;
         elapsed : TIME;
         done : BOOL;
      END_VAR

      cycles := cycles + 1;
      delay(IN := TRUE, PT := T#5s, ET => elapsed, Q => done);

   END_PROGRAM

Now stop the program, change the interval from 500 to 100, and run it again.
The timer still takes five seconds, but the program runs five times as many
cycles in that time.

--------------------------------------
Real Time and Simulated Time
--------------------------------------

:program:`ironplcvm` runs a program in real time, using the computer's clock.
The other tools simulate time. Each cycle moves the program's time forward by
exactly one cycle time, however long the cycle really took. That is why a
timer does not run out while you are stopped at a breakpoint, and why a
program's timers behave the same on every computer.

Not every tool uses the ``INTERVAL`` in your program:

.. list-table::
   :header-rows: 1
   :widths: 30 15 55

   * - Tool
     - Time
     - Cycle time
   * - :doc:`ironplcvm </reference/runtime/ironplcvm>`
     - Real
     - The task's ``INTERVAL``. A freewheeling task runs as fast as the
       computer allows.
   * - :doc:`Debugger </reference/editor/debugging>`
     - Simulated
     - The task's ``INTERVAL``. For a freewheeling task, the
       ``freewheelingIntervalMs`` launch setting, which defaults to 100 ms.
   * - :doc:`MCP server </reference/mcp/tools>`
     - Simulated
     - The task's ``INTERVAL``. For a freewheeling task, the
       ``freewheeling_interval_ms`` input, which has no default.
   * - Playground
     - Simulated
     - The :guilabel:`Interval` setting, even if the program declares an
       ``INTERVAL``.
   * - :guilabel:`Run Program` in the editor
     - Simulated
     - 100 ms, even if the program declares a different ``INTERVAL``.

--------------------------------------
Fuel
--------------------------------------

Fuel limits how much work a program may do. The tool that runs the program
gives it an amount of fuel, and the program spends one unit each time it:

- repeats a loop
- skips code, such as the body of an ``IF`` whose condition is ``FALSE``
- calls a function, function block or method

Other work is free. Assignments, arithmetic and simple built-in functions
such as ``SQRT`` spend nothing. A ``FOR`` loop that runs 100 times spends
about 100 units, or about 200 if its body calls one of your functions.

Counting only these is enough, because a program cannot run forever without
repeating a loop or making a call. When the program needs a unit and has none
left, it stops with :doc:`/reference/runtime/problems/V4010`.

--------------------------------------
Why Fuel Is Not a Time Limit
--------------------------------------

A time limit depends on the computer. The same test could pass on your laptop
and fail on a busy build server. Fuel does not depend on speed. The same
program with the same inputs spends the same fuel on every computer, so it
always stops at the same point.

For the same reason, fuel does not tell you how fast a program is. A program
can use very little fuel and still take longer than its cycle time on slow
hardware. Fuel tells you whether a cycle finishes at all. The execution time
tells you whether it finishes soon enough.

A new version of IronPLC can compile the same program differently, which can
change how much fuel it spends. If you choose a limit yourself, leave some
room.

--------------------------------------
Which Tools Limit Fuel
--------------------------------------

The program cannot read or change its fuel. The tool that runs it decides:

- **The playground** gives each cycle a new supply. A program can run for any
  number of cycles, but a cycle that never finishes stops.
- **The MCP server** gives the whole run one supply, which all its cycles
  share. An agent can lower the limit with ``max_fuel`` in the ``limits``
  input of the ``run`` tool.
- **ironplcvm, the debugger and Run Program** set no limit. A loop that never
  finishes keeps running.

.. tip::

   If you are not sure that a loop finishes, try it in the
   `playground <https://playground.ironplc.com>`_ first.

--------------------------------------
Example: Waiting in a Loop
--------------------------------------

Cycle time and fuel together explain a common mistake. This program tries to
wait one second for a timer:

.. playground::

   PROGRAM main
      VAR
         delay : TON;
         done : BOOL;
      END_VAR

      (* Error: the timer cannot finish inside the loop *)
      WHILE NOT delay.Q DO
         delay(IN := TRUE, PT := T#1s);
      END_WHILE;
      done := TRUE;

   END_PROGRAM

The loop never finishes. The timer needs a new cycle before its time can
move, and the loop keeps the current cycle from ending. In the playground, the
cycle spends all its fuel and the program stops with
:doc:`/reference/runtime/problems/V4010`.

To fix it, call the timer once per cycle and check its output:

.. playground::

   PROGRAM main
      VAR
         delay : TON;
         done : BOOL;
      END_VAR

      delay(IN := TRUE, PT := T#1s);
      IF delay.Q THEN
         done := TRUE;
      END_IF;

   END_PROGRAM

Each cycle now finishes right away, the program's time moves forward, and
``done`` becomes ``TRUE`` after one second. The PLC already repeats your
program, so you rarely need a loop to wait for something.

--------------------------------------
See Also
--------------------------------------

- :doc:`execution-cycle` — how the runtime schedules tasks
- :doc:`/reference/language/pous/task` — ``TASK`` syntax reference
- :doc:`/reference/runtime/problems/V4010` — the program ran out of fuel
- :doc:`/reference/runtime/problems/V4003` — a cycle took too long
