========
Overview
========

The IronPLC runtime is a virtual machine that executes compiled IEC 61131-3
programs. It reads bytecode container (``.iplc``) files produced by the
:program:`ironplcc` compiler and runs them according to the task configuration
defined in the source program.

Execution Model
===============

The runtime follows the IEC 61131-3 execution model. A compiled program
contains one or more tasks, each with an associated interval and priority.
The runtime runs a continuous loop called the **scan cycle**. Each pass
through the loop is one scheduling round.

On each round, the runtime reads a monotonic clock, collects all tasks
that are due, sorts them by priority (0 is highest), and executes them in
order. Within a task, program instances run in the order
they are declared in the source code. All tasks execute cooperatively in
a single thread — the runtime does not preempt a running task.

If a task takes longer than its interval, its next cycle starts late. When
a task falls a full interval behind, the runtime counts an **overrun**,
skips the missed cycles, and keeps running.

The runtime also has a **watchdog timeout**, which stops the VM when one
cycle of a task takes too long. It is off for every program that IronPLC
compiles.

By default, :program:`ironplcvm` runs continuously, executing scheduling
rounds until interrupted with :kbd:`Ctrl+C`. You can also limit execution
to a fixed number of rounds using the ``--scans`` option.

For a detailed explanation of the scan cycle, overruns, watchdog behavior,
and the VM lifecycle, see :doc:`/explanation/execution-cycle`.

Variable Inspection
===================

The runtime can dump all variable values to a file after execution completes.
This is useful for verifying program behavior and debugging. Use the
``--dump-vars`` option to specify an output file.

See the :doc:`ironplcvm command reference </reference/runtime/ironplcvm>` for
complete usage details.
