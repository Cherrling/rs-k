.. SPDX-License-Identifier: GPL-2.0

Native tasklet lifecycle
========================

Status and scope
----------------

``CONFIG_RUST_TASKLET_LIFECYCLE`` selects native Rust for tasklet
initialization, queueing, execution, and teardown. The native build excludes
the corresponding C definitions. The complete C implementations remain
available when this option is disabled.

Rust directly defines these production entries:

* ``tasklet_setup()`` and ``tasklet_init()``.
* ``__tasklet_schedule()`` and ``__tasklet_hi_schedule()``.
* ``tasklet_action()`` and ``tasklet_hi_action()``.
* ``tasklet_kill()``.
* ``tasklet_unlock()``, ``tasklet_unlock_wait()``, and
  ``tasklet_unlock_spin_wait()``.

The historical module export classes remain unchanged. The two action
entries and all test controls remain unexported.

Ownership
---------

Rust owns these production decisions:

* Callback-style and legacy tasklet field initialization order.
* Per-CPU queue insertion and detachment.
* Normal and high-priority softirq selection.
* Execution serialization through the RUN bit.
* Disabled-item and running-item requeue selection.
* Callback publication and completion synchronization.
* Scheduled and running tasklet removal.
* RUN-state release and waiting policy.

C retains the tasklet layout, per-CPU queue storage, IRQ masking, bit and
atomic primitives, callback ABI, tracepoints, wait-bit primitives, and
PREEMPT_RT callback synchronization. C also retains the complete fallback
implementations.

The helper ABI is in ``include/linux/tasklet-rust.h``. C helpers expose
architecture and synchronization primitives. They do not retain a second
queue or execution state machine.

Queue state
-----------

The existing inline ``tasklet_schedule()`` and ``tasklet_hi_schedule()``
functions claim the SCHED bit. The Rust queue entry preserves local IRQ state,
appends the tasklet to the selected per-CPU queue, raises the selected
softirq, and restores the saved IRQ state.

A concurrent schedule attempt observes the SCHED bit and does not enqueue a
second copy. A tasklet callback can schedule itself again after Rust clears
SCHED. This creates a later execution while the current callback still owns
the RUN bit.

Execution state
---------------

Each Rust action entry runs the historical workqueue softirq hook first. Rust
then detaches the current CPU queue behind an IRQ-safe section.

Rust enters the PREEMPT_RT callback synchronization section and traverses the
detached list. For each tasklet:

1. Rust reads the next link before callback code can alter the tasklet.
2. Rust tries to acquire the RUN bit.
3. A tasklet with a nonzero count is released and requeued.
4. A tasklet that is running on another CPU is requeued.
5. An executable tasklet clears SCHED and invokes the unchanged C callback
   or legacy function ABI.
6. Rust releases RUN and performs the historical callback synchronization.

The callback selector, tracepoints, and callback ABI remain in C. Rust owns
the order and conditions for each call.

Kill and synchronization
------------------------

Rust reports an interrupt-context kill attempt, waits for and claims SCHED,
waits for RUN, and clears SCHED. The waiting and wake primitives remain in C.

``tasklet_unlock()`` releases RUN with the historical wake operation.
``tasklet_unlock_wait()`` uses the historical wait-bit operation.
``tasklet_unlock_spin_wait()`` prevents the PREEMPT_RT live-lock case by
cancelling the current wait path before each retry.

Focused KUnit
-------------

``CONFIG_TASKLET_LIFECYCLE_KUNIT_TEST`` registers seven real tasklet cases:

* Callback-style initialization and execution.
* Legacy function and data initialization and execution.
* Duplicate scheduling before softirq processing.
* Callback self-requeueing across three executions.
* Concurrent scheduling from every online CPU.
* High-priority tasklet execution.
* Kill before scheduling, execution, kill, and restart.

Native Rust adds stage-counter checks for queue insertion, softirq raising,
callback invocation, and kill sequencing. All seven behavior cases run in
native, fallback, and C-only builds.

Validation record
-----------------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust lifecycle
     - 7 of 7
     - 7 of 7
   * - C fallback
     - Rust enabled, C lifecycle
     - 7 of 7
     - 7 of 7
   * - C-only
     - ``CONFIG_RUST=n``
     - 7 of 7
     - 7 of 7
   * - KASAN
     - Rust lifecycle
     - 7 of 7
     - 7 of 7
   * - PREEMPT_RT
     - Rust lifecycle and lockdep
     - 7 of 7
     - 7 of 7

Every focused run completed without a failing case, BUG, warning, KASAN
report, lock dependency report, or unexpected panic. The KASAN builds
initialized generic KASAN. The PREEMPT_RT builds initialized lockdep and
exercised the threaded callback synchronization path.

All five production configurations disabled the tasklet KUnit test and both
KUnit autorun. SMP1 and SMP4 startup reached the expected
missing-root-filesystem panic with no warning. Native non-RT, native
PREEMPT_RT, fallback, and C-only tasklet targets pass ``W=1``.

Symbol inspection shows all ten Rust production entries in native
``rust/kernel.o``. Native ``kernel/softirq.o`` contains the two action entry
references and helper definitions but no duplicate production entry. The
fallback and C-only objects retain the complete C entries. The production
linked image contains no tasklet-lifecycle test symbol.

``Module.symvers`` preserves the seven historical exports and their ordinary
or GPL class. The two action entries and test controls remain unexported.
Relocations install the Rust action entries directly in the softirq table.

Rustfmt, Clippy, Rustdoc, focused Sphinx generation, strict checkpatch, and
``git diff --check`` passed. The focused Sphinx build reported only the two
pre-existing warnings for ``../process/kernel-docs`` and ``getting_llvm``.

Risk and reopening conditions
-----------------------------

A stale queue tail can link a tasklet into unmapped storage. A wrong SCHED
claim can lose or duplicate a request. A queue-detachment gap can let a
concurrent scheduler append to a detached list. A wrong RUN decision can
allow concurrent execution of one tasklet.

An incorrect disabled-item decision can cause a softirq spin or a lost
execution. A kill ordering error can return before a callback completes.
The PREEMPT_RT synchronization helpers prevent priority inversion and live
lock cases specific to threaded softirq processing.

Reopen this boundary if the tasklet layout, SCHED or RUN encoding, count
semantics, per-CPU queue layout, callback ABI, tracepoint order, IRQ masking
rules, wait-bit behavior, or PREEMPT_RT callback synchronization changes.
