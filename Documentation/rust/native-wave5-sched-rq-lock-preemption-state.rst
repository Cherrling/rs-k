.. SPDX-License-Identifier: GPL-2.0

Wave 5 scheduler runqueue and CPU state ownership
=================================================

Scope
-----

This package moves task CPU, runnable, queued, current-task, migration, and
idle-CPU decisions into the native Rust scheduler state machine.

The package adds ``CONFIG_RUST_SCHED_RQ_LOCK_PREEMPTION_STATE`` as a Rust
suboption. The suboption depends on ``CONFIG_RUST`` and defaults to enabled.
The original C implementations remain complete when the suboption is
disabled.

Direct entries
--------------

The package moves these production entries:

* ``task_cpu()``.
* ``set_task_cpu()``.
* ``task_is_runnable()``.
* ``task_curr()``.
* ``sched_task_on_rq()``.
* ``idle_cpu()``.

C callers enter the Rust bodies directly when the suboption is enabled.
Fallback and C-only configurations retain the original inline and
out-of-line implementations.

Rust ownership
--------------

Rust owns these production decisions:

* Task CPU and runnable-state classification.
* Queued and migrating decode.
* Every migration warning condition and warning order.
* Migration trace order.
* Scheduling-class migration callback order.
* Same-CPU and different-CPU migration branches.
* Migration accounting order.
* The final task CPU commit step.
* Current-task visibility.
* The final idle runqueue classification.
* The final queued-on-runqueue result.

``set_task_cpu()`` takes one snapshot that C produces under the caller
serialization rules. Rust selects the warning and migration plan from that
snapshot. Rust then invokes the named primitives in the historical order.

``task_is_runnable()`` accepts queued and migrating tasks. A delayed fair
task remains on the runqueue but is not runnable.

``task_curr()`` compares the task CPU current pointer with the task pointer.
Rust owns the comparison and the integer result.

``idle_cpu()`` requires the current task to equal the idle task, a zero
running count, and no pending wakeup. Rust owns the final result.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Task, thread-info, scheduler-entity, and runqueue layouts.
* Task state, ``on_rq``, delayed state, blocked state, and migration-disable
  storage.
* Task-thread CPU and wake CPU storage.
* Per-CPU runqueue lookup and current-task storage.
* Runqueue running count and pending-wakeup state.
* Raw task and runqueue locks.
* Lockdep ownership checks.
* CPU-online maps.
* Scheduler-class callbacks.
* Tracepoints.
* Migration counters and performance-event accounting.
* The final task CPU store.
* Architecture state and the complete C fallback.

The helper ABI is in ``include/linux/sched-rust.h``. The helpers read shared
state or perform one named primitive. They do not select warnings, choose a
migration branch, classify a task, or classify an idle CPU.

Ordering
--------

The migration warning order remains blocked state, fair state, lock state,
CPU-online state, and migration-disable state.

Rust emits the migration trace after the warning checks. A different-CPU
migration then runs the scheduling-class callback, increments the migration
counter, records the performance event, and commits the CPU. A same-CPU plan
skips the class and accounting steps.

``set_task_cpu()`` always commits the new CPU after the selected branch. This
matches the historical behavior for same-CPU and different-CPU calls.

Failure behavior
----------------

The classification entries have no allocation and no recoverable error
return. Invalid task states select warning primitives. Invalid CPU and lock
states select their original warning primitives.

Proxy execution permits one migration-disabled case. A blocked proxy task
can move when its task CPU differs from its wake CPU. Rust owns this
exception and the migration plan.

The focused Rust tests use atomic failure injection at each state-machine
stage. The test consumes the requested failure at the matching stage and
checks that later stage queries no longer observe it.

Focused KUnit
-------------

``CONFIG_SCHED_RQ_LOCK_KUNIT_TEST`` registers the ``sched_rq_lock`` suite.
This package adds eight native cases and three fallback behavior cases.

The native cases cover:

* The real current task CPU, runnable, queued, current, and idle state.
* Queued, migrating, delayed, and empty task-state decode.
* Every idle classification input.
* Every migration warning and the proxy exception.
* Both same-CPU and different-CPU plans.
* All ten production stage counters.
* Failure injection and failure consumption.
* Four concurrent workers and repeated worker lifecycles.

The fallback and C-only cases cover the real current task, four concurrent
workers, and repeated worker lifecycles.

ABI behavior
------------

``task_cpu()`` and ``task_is_runnable()`` were formerly inline functions.
Native builds retain ordinary ``EXPORT_SYMBOL`` metadata for both entries.
C emits the export records. The Rust automatic GPL exporter skips the same
two entries.

``set_task_cpu()``, ``task_curr()``, ``sched_task_on_rq()``, and
``idle_cpu()`` retain their unexported class. Test controls are also
unexported.

Native, KASAN, and lockdep define all six production entries in
``rust/kernel.o``. Fallback and C-only define none of them in Rust and add no
new export record.

GPL and proprietary external modules import both ordinary exports from
Native, KASAN, and lockdep. The four unexported entries remain absent from
``Module.symvers``.

Validation record
-----------------

The package was validated on 2026-12-05 with x86_64 ``LLVM=1`` builds,
Clang and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3. The focused results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP1
     - SMP4
   * - Native
     - Rust state
     - 8 of 8
     - 8 of 8
   * - Fallback
     - Matching option off
     - 3 of 3
     - 3 of 3
   * - C-only
     - ``CONFIG_RUST=n``
     - 3 of 3
     - 3 of 3
   * - KASAN
     - Rust state and generic KASAN
     - 8 of 8
     - 8 of 8
   * - Lockdep
     - Rust state, PREEMPT_RT, and lockdep
     - 8 of 8
     - 8 of 8

The ten boots completed 60 cases. No case failed and no case skipped. The
KASAN logs contain no KASAN report. The lockdep logs contain no lock
dependency complaint. No boot contains a ``BUG``, warning, Oops, RCU stall,
or unexpected panic.

Diagnostics
-----------

Targeted ``W=1`` builds for the scheduler, Rust, and KUnit objects pass in
all five configurations. Forced Clippy, Rustdoc, targeted rustfmt,
changed-line clang-format, and ``git diff --check`` pass.

Focused Sphinx completes. It retains one existing ``rust/index.rst``
cross-document warning outside this package.

Strict checkpatch reports no errors, warnings, or checks. The run excludes
the new-file MAINTAINERS probe, the C export metadata for Rust definitions,
and the line break selected by clang-format for one long declaration.

Disassembly shows direct Rust bodies for all six entries. C scheduler
objects contain undefined references to the six production names. The C
helpers expose only task state, runqueue state, warning, trace, callback,
accounting, and commit primitives.
