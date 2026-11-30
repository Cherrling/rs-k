.. SPDX-License-Identifier: GPL-2.0-only

Native scheduler task migration and affinity fallback
=====================================================

Introduction
------------

``CONFIG_RUST_SCHED_TASK_MIGRATION_AFFINITY`` selects native Rust for
scheduler affinity fallback and CPU-stopper migration control. Rust directly
defines ``select_fallback_rq()`` and ``migration_cpu_stop()``.

Rust owns these decisions:

* Same-node affinity fallback and the ordered cpuset, possible-CPU, and
  architecture fallback progression.
* The final fatal scheduler invariant when no architecture fallback CPU can
  run the task.
* Affinity warning admission and reporting order after a successful fallback.
* Migration request state sampled under the task pi lock and runqueue lock.
* Pending-request match warnings and migrate-disabled completion behavior.
* Pending completion after the task remains or becomes allowed.
* Queue movement, wake-CPU assignment, retry rearm, and final completion
  selection.
* The order of pending clearing, runqueue movement, lock release, and pending
  completion.

C retains these primitives:

* Task, runqueue, pending-request, CPU-stopper, and affinity-mask layouts.
* Task pi locks, runqueue locks, lock transfer during movement, interrupt
  state, and lock pinning.
* Stop-machine work delivery, runqueue clock updates, task dequeue and
  enqueue, and wakeup preemption.
* CPU topology, online and active state, cpuset fallback, possible-CPU and
  architecture fallback masks, and scheduling-class affinity callbacks.
* Rate limiting, task name and PID access, deferred printing, and ``BUG()``.
* Complete affinity fallback and migration-stopper implementations.

The helper ABI is in ``include/linux/sched-task-migration-rust.h``. The
original C entries compile only when the Rust option is disabled.

Affinity fallback
-----------------

Rust first converts the input CPU to a node. For an online node, it searches
the node mask and returns the first CPU that can run the task.

If no same-node CPU is usable, Rust searches the task affinity mask. A miss
starts the fallback progression:

1. Ask the cpuset subsystem to restore an allowed mask. Continue with the
   possible-CPU state when it changes the mask.
2. Force the possible-CPU mask and continue with the failure state.
3. Force the architecture fallback mask.
4. Report the fatal invariant if no CPU in that final mask can run the task.

Each changed mask is searched again before the next fallback stage. After a
fallback succeeds, Rust checks for a user mm and applies printk rate limiting
before it reports that the process is no longer affine to the original CPU.
Exiting tasks and kernel threads do not produce this report.

Migration stopper
-----------------

The CPU stopper enters Rust with a migration request. A C helper saves
interrupt state, drains the SMP call-function queue, acquires the task pi
lock, acquires the current runqueue lock, and samples the locked state.

Rust validates the pending pointer, then selects one action plan:

* When the task is on a different runqueue, an allowed current CPU clears and
  completes the pending request.
* When the task is on a different runqueue and remains disallowed, Rust checks
  the stop-work reservation and rearms the stopper on the new task CPU.
* A task on this runqueue with migration disabled finishes without completing
  a pending request.
* A still-allowed CPU after pending installation clears and completes the
  request without movement.
* A queued task on a disallowed CPU updates the runqueue clock and calls the
  retained task-movement primitive.
* A blocked task on a disallowed CPU records the destination in
  ``wake_cpu``.

The pending request is uninstalled before movement. Completion occurs after
both scheduler locks are released. A retry keeps ``stop_pending`` set until
the new stopper invocation reaches its finish path.

The retained movement helper deactivates the task, publishes the new CPU,
transfers the old runqueue lock to the destination runqueue, and activates the
task. Rust owns when that helper runs and how its result combines with pending
completion and final lock release.

Focused KUnit
-------------

The scheduler KUnit suite gains three native cases:

* ``sched_wake_test_task_migration_plan`` covers every fallback stage,
  fallback reporting admission, migration-disabled behavior, pending
  completion, same-runqueue and wrong-runqueue paths, queued and blocked task
  actions, and retry warning selection.
* ``sched_wake_test_task_migration_concurrent`` starts four runnable workers
  on one CPU. Two concurrent affinity setters request the second CPU for each
  worker, which exercises shared pending requests and real CPU-stopper
  migration. The case requires both workers to run on the destination CPU.
* ``sched_wake_test_task_migration_disabled`` starts a worker in a
  migrate-disable region on a second CPU. Two affinity setters request the
  controller CPU and wait for pending completion. The case releases the
  region, drains both waiters, and verifies the final task CPU.

The complete scheduler suite exercises blocking, wakeup, load balancing, and
affinity traffic in every build.

Validation
----------

====================  ==========================  =============  =============
Configuration         Features                    SMP4           SMP1
====================  ==========================  =============  =============
Native                Native Rust, lockdep        50 of 51       45, 6 skipped
C fallback            Rust fair pick and balance  28 of 28       26, 2 skipped
C-only                C task migration            5 of 5         4, 1 skipped
KASAN                 Native Rust, lockdep        50 of 51       45, 6 skipped
PREEMPT_RT            Native Rust                 50 of 51       45, 6 skipped
RT + DEBUG_VM         Native Rust                 12 of 12       8, 4 skipped
RT + DEBUG_VFS        Native Rust                 12 of 12       8, 4 skipped
====================  ==========================  =============  =============

The Native ``hrtimer_core`` suite passes 25 of 25 cases at SMP1 and SMP4. The
CPU-priority suite passes 6 of 6 cases at SMP4 and 3 of 3 runnable cases at
SMP1 with 3 topology-dependent skips.

The DEBUG_VM and DEBUG_VFS configurations expose twelve applicable scheduler
cases. All twelve pass at SMP4. Eight pass and four topology-dependent cases
skip at SMP1.

Native ``rust/kernel.o`` defines both production entries. Native
``kernel/sched/core.o`` has undefined references to both entries. The final
``vmlinux`` has one definition of each. Neither entry has module export or
automatic Rust export metadata. The C fallback and C-only objects retain the
original definitions. GPL and proprietary external-module probes compile the
references, and modpost rejects both symbols as unexported.

Reverse disassembly of the Rust object shows same-node mask traversal and CPU
eligibility, cpuset fallback, forced possible-CPU and architecture masks,
report admission, pending mismatch warning, migrate-disabled completion,
pending clear and completion, queued movement, blocked wake-CPU assignment,
retry warning and rearm, and final lock release.

The final source passes Rustfmt, production Clippy, Rustdoc, a focused ``W=1``
build, focused Rust Sphinx generation, changed-hunk clang-format, strict
checkpatch, and ``git diff --check``.

Risk and reopening conditions
-----------------------------

A wrong fallback stage can place a task on a CPU that cannot run it. A wrong
pending decision can release an affinity waiter before movement completes. A
wrong retry can lose the task after it changes runqueues. A wrong lock
transfer can corrupt runqueue ownership. A wrong completion order can expose
a stack-allocated pending request or strand an affinity caller.

Reopen this boundary if affinity fallback order, cpuset masking, CPU
eligibility, migration-disabled semantics, pending-request ownership,
stop-machine delivery, runqueue movement, wake-CPU selection, or completion
ordering changes.
