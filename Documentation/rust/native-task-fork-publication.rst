.. SPDX-License-Identifier: GPL-2.0

Native Rust new-task scheduler publication
==========================================

Status and scope
----------------

``CONFIG_RUST_TASK_FORK_PUBLICATION`` selects native Rust for the production
``wake_up_new_task()`` control flow. The native build excludes the original C
entry. The complete C implementation remains available when this option is
disabled.

This package starts with a fully constructed task that is still invisible to
the scheduler. It ends after the task is runnable, placed on its selected
runqueue, and the task pi and runqueue locks have been released. It connects
the task construction ownership in ``task-fork-control`` to the scheduler wake,
activation, and preemption entries.

The package excludes task construction, PID publication, raw lock primitives,
scheduler data layouts, CPU eligibility and fallback policy, scheduling-class
queue and preemption implementations, utilization accounting, tracepoints, and
architecture migration operations. Rust decides when to call each primitive,
how its result changes the publication state, and in which order the required
side effects occur.

Rust-owned state machine
------------------------

The implementation in ``rust/kernel/task_fork_publication.rs`` owns these
decisions:

1. Enter the task pi-lock region with interrupts disabled.
2. Publish ``TASK_RUNNING`` before the task can be selected.
3. Preserve the current task CPU in ``recent_used_cpu``.
4. Select a CPU with ``WF_FORK`` before the task joins a runqueue.
5. Publish the selected CPU with the non-migrating placement primitive.
6. Acquire the selected task runqueue while the pi lock remains held.
7. Update the runqueue clock and initialize fair-task utilization.
8. Activate the task with ``ENQUEUE_NOCLOCK | ENQUEUE_INITIAL``.
9. Emit the new-task trace after activation and before preemption.
10. Request wakeup preemption with the possibly updated wake flags.
11. Query the selected scheduling class for the optional ``task_woken``
    callback.
12. Unpin the runqueue lock, invoke the callback, and repin the lock when the
    callback exists.
13. Release the runqueue lock, release the pi lock, and restore the saved
    interrupt state.

There are no fallible operations in this boundary. A failure injection point
would require abandoning a task after running-state or runqueue publication,
which has no safe partial-publication recovery contract. Lock ordering,
callback behavior, and release completeness are instead exercised with real
kernel threads and lockdep.

Entry point and retained boundary
---------------------------------

Rust directly defines the production ``wake_up_new_task()`` entry. Native
``rust/kernel.o`` contains the definition. Native ``kernel/fork.o`` and the
enabled io_uring worker and poll objects contain only undefined references to
that symbol.

C retains the shared layouts and these primitive or subsystem boundaries:

* The task pi and runqueue locks, runqueue pin and repin operations, and saved
  interrupt state.
* ``task_cpu()`` and ``__set_task_cpu()``, including architecture placement
  and CPU affinity metadata.
* ``select_fallback_rq()`` and CPU eligibility policy reached through
  ``select_task_rq()``.
* Scheduling-class enqueue, wakeup-preemption, and task-woken callbacks.
* ``post_init_entity_util_avg()`` and tracepoint emission.
* The complete C fallback entry.

The helper ABI is in ``include/linux/task-fork-publication-rust.h``. Each
helper performs one layout-sensitive operation or one callback ABI boundary.
Helpers do not choose the publication stage, wake flags, enqueue flags, or
callback condition.

Publication order
-----------------

The task state becomes running while the pi lock prevents concurrent wake or
migration decisions. Rust records the old CPU before fork balancing because
the affinity mask can change during construction and a previous CPU can become
offline.

Rust calls ``select_task_rq()`` with ``WF_FORK`` and passes the returned CPU to
``__set_task_cpu()``. This avoids the scheduling-class migration callback for
a task that has not yet joined a runqueue.

The task remains unpublished until initial activation. The runqueue clock and
the fair entity's initial utilization are ready before the enqueue callback.
Rust emits the wakeup-new trace after the task is queued and requests
preemption afterward.

An RT or deadline class can provide ``task_woken``. Rust still physically
holds the runqueue lock during that callback. It removes the lockdep pin
around the callback and restores the pin before the final unlock, matching the
original lock-dependency contract.

Focused KUnit
-------------

``CONFIG_TASK_FORK_PUBLICATION_KUNIT_TEST`` adds four cases:

* Publish a real kernel thread and verify every mandatory Rust stage.
* Publish four kernel threads concurrently.
* Create an inactive task, change its affinity before publication, then wake
  it and verify execution on the selected CPU.
* Create an inactive FIFO task, wake it, and verify the real
  scheduling-class ``task_woken`` callback path.

The affinity case skips on a one-CPU system. Native runs also verify the
entry, completion, and per-stage counters. Fallback and C-only runs exercise
the same task publication behavior without reading Rust-only counters.

Validation record
-----------------

The following focused results are complete:

===============  ==============================  =======  =======
Configuration    Features                        SMP4     SMP1
===============  ==============================  =======  =======
Native           PREEMPT_RT, Rust entry          4 of 4   3 of 4
C fallback       Rust enabled, C entry           4 of 4   3 of 4
C-only           ``CONFIG_RUST=n``               4 of 4   3 of 4
KASAN            Rust entry, generic KASAN       4 of 4   3 of 4
Lockdep          PREEMPT_RT, PROVE_LOCKING       4 of 4   3 of 4
===============  ==============================  =======  =======

Each SMP1 run skipped only the affinity case because it needs two online CPUs.
No run reported a failed case, BUG, KASAN report, lockdep complaint, Oops,
refcount report, or unexpected panic.

The adjacent native fork suites passed 10 of 10 cases at SMP4. The scheduler
wake suite passed 50 cases with one expected SMP skip. One native SMP4
all-suite run passed 233 cases with one skip and no failures. Later all-suite
reruns reproduced the existing order-sensitive TCP failures in the connection
core and IPv4 receive suites. Both suites passed all their cases when run
alone.

A native production build with the publication KUnit counters disabled passed
Clippy and booted to the expected missing-root-filesystem panic. It reported
no scheduler warning, BUG, Oops, or unexpected panic.

Risk and reopening conditions
-----------------------------

A wrong task state or CPU publication decision can place a task on a forbidden
CPU, expose the task before activation, or race a later wake and migration.

A wrong lock order can deadlock fork against scheduler migration, timer, or
RT balancing operations. A missing unpin and repin pair can hide real lock
cycles or produce a false lockdep report.

A wrong callback decision can skip RT or deadline placement work after fork.
A wrong release order can retain the pi lock or re-enable interrupts before the
runqueue lock has been released.

Reopen this boundary if task state, recent-CPU, fork wake flags, CPU placement,
runqueue clock, initial utilization, enqueue flags, trace order, preemption,
task-woken callback, lock pinning, or final unlock behavior changes.
