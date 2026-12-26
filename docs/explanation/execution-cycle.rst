=======================
IronPLC Execution Cycle
=======================

IronPLC runs your programs on a repeating cycle. This page explains what
happens during each cycle, how the runtime decides which tasks to run, and
what happens when things take longer than expected.

For background on how programs, tasks, resources, and configurations fit
together, see :doc:`program-organization`.

--------------------------------------
What Is the Scan Cycle?
--------------------------------------

A PLC does not run code once and exit. The PLC runs in a continuous loop called
the **scan cycle**. Each pass through the loop is one **scheduling round**.
During each round, the runtime:

1. Reads a monotonic clock to determine the current time.
2. Checks which tasks are due to run.
3. Executes the due tasks in priority order.
4. Records timing information and advances each task's next-due time.

This loop repeats until the runtime is stopped. On an embedded device, the
loop repeats so long as the device has power. On a general purpose
computer (e.g. a Raspberry PI or laptop), the loop repeats until terminated
with :kbd:`Ctrl+C` or until a fault occurs.

.. tip::

   The development environment typically take control away from the scan cycle so that
   you can test and debug your code. See the :doc:`/reference/runtime/ironplcvm`
   command reference for details.

--------------------------------------
How Tasks Are Scheduled
--------------------------------------

Each scheduling round, the runtime collects all tasks that are **ready** to
run. A task's readiness depends on its type:

**Cyclic tasks**
   A cyclic task has a fixed interval (for example, ``T#100ms``). The
   runtime tracks a *next-due time* for each cyclic task. When the current
   time reaches or passes that time, the task is ready.

**Freewheeling tasks**
   A freewheeling task has no interval. It is ready on every scheduling
   round and runs as fast as the runtime allows.

Once the runtime has collected the ready tasks, it sorts them by
**priority**. Priority 0 is the highest. If two tasks have the same
priority, they run in declaration order (the order they appear in the
source code).

Within a single task, program instances execute in the order they are
declared in the :code:`RESOURCE` block.

.. include:: /includes/single-program-limitation.rst

.. tip::

   Use higher-priority (lower-numbered) tasks for time-critical logic like
   motion control, and lower-priority tasks for slower processes like
   temperature monitoring or logging.

--------------------------------------
Inside a Single Round
--------------------------------------

Here is what the runtime does in each scheduling round, step by step:

1. **Read the clock.** The runtime reads a monotonic clock to get the
   current time in microseconds since the VM started.

2. **Collect and sort ready tasks.** The runtime checks every enabled task
   and collects those that are due. It then sorts the ready list by
   priority (lowest number first).

3. **Update system variables.** If the program uses system uptime
   variables, the runtime writes the current time into
   ``__SYSTEM_UP_TIME`` and ``__SYSTEM_UP_LTIME`` before any task
   executes. It writes the time since midnight into
   ``__SYSTEM_TIME_OF_DAY`` in the same way.

4. **Execute tasks.** For each ready task, the runtime executes all of
   the task's program instances in declaration order. Each program
   instance runs its control logic to completion before the next instance
   starts.

5. **Record timing.** After each task finishes, the runtime records how
   long execution took, increments the task's scan counter, and advances
   the task's next-due time by one interval.

6. **Repeat.** The runtime returns to step 1 for the next round.

Because all tasks run cooperatively in a single thread, a long-running
task delays every task behind it in the priority queue. The runtime does
not preempt a running task.

--------------------------------------
Overruns
--------------------------------------

When a cycle takes longer than the task's interval, the next cycle starts
late. The runtime does not skip a late cycle. It runs the cycle as soon as it
can, and the task keeps its original schedule. After a single slow cycle, the
task usually catches up and is on time again.

If every cycle is slow, the task falls further behind each time. An
**overrun** occurs when a cycle starts a full interval or more after it was
due. For example, this is a task with a 10 ms interval that takes 12 ms to
execute:

.. list-table::
   :header-rows: 1
   :widths: 15 20 20 45

   * - Cycle
     - Due at
     - Starts at
     - Result
   * - 1
     - 0 ms
     - 0 ms
     - On time
   * - 2
     - 10 ms
     - 12 ms
     - 2 ms late
   * - 3
     - 20 ms
     - 24 ms
     - 4 ms late
   * - 4
     - 30 ms
     - 36 ms
     - 6 ms late
   * - 5
     - 40 ms
     - 48 ms
     - 8 ms late
   * - 6
     - 50 ms
     - 60 ms
     - 10 ms late, which is an overrun
   * - 7
     - 70 ms
     - 72 ms
     - 2 ms late

When the runtime detects an overrun, it:

- **Skips the missed cycles.** The next cycle becomes due one interval after
  the current cycle started. In the example, the cycle due at 60 ms never
  runs, and cycle 7 is due at 70 ms. This keeps missed cycles from piling up.

- **Increments an overrun counter.** The runtime tracks how many times
  each task has overrun.

In short: a late cycle still runs, and a missed cycle is dropped.

.. admonition:: Practical advice

   - **Choose intervals with headroom.** If your task typically takes
     8 ms, setting an interval of 10 ms leaves very little margin. A
     20 ms interval gives you room for occasional spikes.

   - **Split heavy work across tasks.** Move non-time-critical logic
     into a separate, slower task so it does not block the fast task.

   - **Treat frequent overruns as a warning.** They indicate that the
     task's workload exceeds its interval. Either simplify the logic or
     increase the interval.

--------------------------------------
Watchdog Timeout
--------------------------------------

A **watchdog timeout** is the longest that one cycle of a task may take. If a
cycle takes longer, the runtime triggers a **fault** and the VM stops with
:doc:`/reference/runtime/problems/V4003`.

The key difference:

- **Overrun**: a cycle started a full interval late. The runtime skips the
  missed cycles and keeps running.
- **Watchdog**: a cycle took longer than its limit. The runtime stops.

The watchdog is off for every program that IronPLC compiles. A watchdog
timeout of zero disables the watchdog, the compiler always uses zero, and
there is no setting to change it.

A watchdog also cannot stop a loop that never finishes. The runtime compares
the time with the limit when the task finishes, not while the task is running.
Some tools limit *fuel* to stop such a loop. See :doc:`cycle-time-and-fuel`.

--------------------------------------
VM Lifecycle
--------------------------------------

The runtime follows a simple lifecycle:

1. **Load.** The VM reads the bytecode container (``.iplc`` file) and
   allocates memory for variables and program instances.

2. **Initialize.** The VM runs each program instance's initialization
   logic, setting variables to their declared initial values.

3. **Run.** The VM enters the scan cycle loop described above. It
   continues until one of:

   - The user requests a stop (:kbd:`Ctrl+C`). The VM stops when the current
     round finishes.
   - The ``--scans`` limit is reached.
   - A fault occurs (for example, a division by zero).

4. **Stop or Fault.** The VM reaches a terminal state. In both cases, it can
   optionally dump all variable values to a file (``--dump-vars``). If it
   faulted, it also reports which task and program instance caused the fault.

--------------------------------------
See Also
--------------------------------------

- :doc:`program-organization` — how programs, tasks, resources, and
  configurations fit together
- :doc:`cycle-time-and-fuel` — what cycle time and fuel mean, and which tools
  use them
- :doc:`/reference/language/pous/task` — TASK syntax reference
- :doc:`/reference/runtime/overview` — runtime overview
- :doc:`/reference/runtime/ironplcvm` — command-line reference
