.. SPDX-License-Identifier: GPL-2.0

Native work-item queue and execution lifecycle
==============================================

Status and scope
----------------

``CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE`` selects native Rust for
``__queue_work()`` and ``process_one_work()``. The native build excludes both
C definitions. The complete C implementations remain available when this
option is disabled.

Rust owns these production decisions:

* Pending-state rejection and cleanup.
* Affected-CPU and pool-workqueue selection.
* Previous-pool protection against concurrent execution.
* Active and inactive list selection.
* Pool kick and wake-task publication.
* Worker execution claim and work dequeue.
* Callback publication and trace sequencing.
* Completion, worker cleanup, in-flight accounting, and flush sequencing.
* Test-only failure rollback and process-entry retry.

C retains the ``work_struct``, ``pool_workqueue``, ``worker_pool``, and
``worker`` layouts. C also retains raw locks, RCU, lists, hash tables,
tracepoints, lockdep, scheduler interaction, the callback ABI, and the
complete fallback implementation.

Queue state machine
-------------------

Rust starts by checking that local interrupts are disabled. It reports a
deprecated target and rejects workqueues that are draining or being destroyed.
The caller retains ownership of the PENDING bit during these checks.

Rust then selects the target CPU, looks up the RCU-protected pool-workqueue,
and reads the work item's previous pool. If the previous pool differs, Rust
takes its lock and checks whether the work is still executing there. A running
work item remains on its current pool-workqueue. An idle previous association
releases its lock before Rust locks the newly selected pool.

Rust retries a released unbound pool-workqueue and reports a zero-reference
per-CPU pool-workqueue. Once the pool-workqueue is stable, Rust records the
queue trace, reserves in-flight color state, and selects one of two paths:

* An available active slot inserts the work on the pool worklist.
* A blocked inactive slot inserts the work on the inactive worklist.

The active path advances the pool progress timestamp when needed, records the
activation trace, inserts the work item, and selects a worker to kick. Rust
releases the pool lock, wakes the selected task, and then releases the RCU read
section.

Test-only failures at entry, CPU selection, pool locking, and queue
preparation clear PENDING and restore the in-flight count when necessary. A
later queue operation then exercises the same work item successfully.

Execution state machine
-----------------------

``process_one_work()`` enters with the worker's pool lock held. Rust obtains
the queued pool-workqueue and optionally injects a failure before it changes
state. The failure returns with the lock held, so the worker loop retries the
same work without losing it.

Rust copies lockdep state before callback execution because a callback can
free its own work item. C helpers claim the work, install worker execution
state, record the queue color and start time, copy the workqueue description,
and remove the work from its execution list.

Rust then publishes the off-queue pool state, clears PENDING, records the
started statistic, selects a worker to kick, and enters callback execution.
The pool lock is released, the selected worker is woken, and the execution
trace begins.

The Rust entry invokes the unchanged C callback ABI. After the callback
returns, C helpers finish the execution trace and lockdep maps, report leaked
atomic, lock, or RCU state, reschedule if allowed, and reacquire the pool lock.
Rust records completion, clears CPU-intensive state, retires the busy hash
entry, clears current-worker identity, and decrements in-flight and active
state in the established order.

Focused KUnit
-------------

``CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST`` registers these cases:

* Queue and execute one work item.
* Block one max-active work item and execute a second through the inactive
  path after release.
* Queue and complete 32 concurrent work items.
* Reject a duplicate PENDING queue and requeue the same work after completion.
* Inject failure at queue entry, CPU selection, pool locking, and queue
  preparation.
* Inject a process-entry failure and verify that the worker retries without
  losing the work.

Native KASAN and lockdep builds run all six cases. Fallback and C-only builds
run the four real workqueue cases.

Validation record
-----------------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust queue and execution
     - 6 of 6
     - 6 of 6
   * - C fallback
     - Rust enabled, C lifecycle
     - 4 of 4
     - 4 of 4
   * - C-only
     - ``CONFIG_RUST=n``
     - 4 of 4
     - 4 of 4
   * - KASAN
     - Rust queue and execution
     - 6 of 6
     - 6 of 6
   * - Lockdep
     - PROVE_LOCKING
     - 6 of 6
     - 6 of 6
   * - PREEMPT_RT
     - Rust lifecycle and lockdep
     - 6 of 6
     - 6 of 6

Every focused run reached the expected missing-root-filesystem panic. The
KASAN runs produced no KASAN report. The lockdep and PREEMPT_RT runs produced
no lock dependency warning.

The production non-RT image disables
``WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST``. SMP4 and SMP1 startup reached the
expected missing-root-filesystem panic with KUnit disabled and no warning.
Production non-RT and PREEMPT_RT Rust and workqueue targets build with ``W=1``
and no warning.

Symbol inspection shows both Rust entries in native ``rust/kernel.o``.
Native ``kernel/workqueue.o`` has undefined references and helper definitions
but no duplicate lifecycle definitions. Fallback and C-only builds retain
their C definitions. The production linked image contains one definition of
each entry and no work-lifecycle test symbol. Automatic Rust export metadata
and ``Module.symvers`` exclude production and test entries.

Disassembly shows direct calls to both Rust entries from queueing, timer,
RCU-work, BH-worker, and regular-worker call sites. No C wrapper or tail-call
adapter is present.

Risk and reopening conditions
-----------------------------

A stale pool-workqueue can enqueue work on a dead pool. A wrong previous-pool
decision can allow concurrent execution of one work item. Lost active or
in-flight accounting can stall flushing. A missing PENDING transition can lose
or duplicate work. A callback publication gap can expose incomplete worker
state.

Reopen this boundary if work flags, PENDING encoding, pool-workqueue identity,
active accounting, worker layout, callback ABI, lock or RCU order, worker kick
selection, tracepoint order, or flush completion changes.
