.. SPDX-License-Identifier: GPL-2.0-only

Native fair-class task picking
==============================

Introduction
------------

``CONFIG_RUST_SCHED_FAIR_PICK`` selects native Rust for the fair scheduling
class task-pick state machine. Rust directly defines ``pick_task_fair()`` and
owns the result and retry decisions. The option depends on Rust.

Rust owns these decisions:

* Reading whether the fair runqueue has queued tasks.
* Updating the current EEVDF entity only when it remains on the runqueue.
* Retrying the entity pick when no eligible entity is returned.
* Returning null without idle balancing when core scheduling is enabled.
* Classifying positive, zero, and negative new-idle balance results.
* Propagating ``RETRY_TASK`` or returning no task when balancing is empty.
* Returning the task that owns the selected scheduling entity.

C retains these primitives:

* Fair runqueue, queue count, current entity, and on-runqueue layout.
* EEVDF entity selection.
* Current fair-clock update.
* New-idle load balancing.
* Task-from-entity conversion.
* Core-scheduling state query.
* Scheduler retry sentinel.
* Runqueue lock ownership and all fair runqueue mutations.

The helper ABI is in ``include/linux/sched-rust.h``. The complete C
implementation remains available when the Rust option is disabled.

State machine
-------------

Rust reads whether ``rq->cfs`` has queued tasks. If it is empty, Rust first
checks whether core scheduling is enabled.

With core scheduling enabled, the entry returns null without attempting
new-idle balancing. Otherwise, Rust calls the retained new-idle balancer.

A negative result returns the scheduler retry sentinel. A positive result
restarts the pick loop because balancing found new fair work. A zero result
returns null.

When the fair queue is not empty, Rust updates the current EEVDF entity only
when the entity remains on the runqueue. It then calls the retained entity
picker with slice protection enabled. A null entity restarts the loop. A
selected entity is converted to its owning task and returned.

The caller holds the runqueue lock across the complete entry. The Rust entry
preserves the C live-task, retry-sentinel, and lock-held contracts.

Focused KUnit
-------------

The scheduler KUnit suite gains two native Rust cases:

* ``sched_wake_test_fair_pick_plan`` covers core-scheduling precedence,
  retry, progress, empty balancing, selected entity, and missing entity.
* ``sched_wake_test_fair_pick_concurrent`` binds four runnable threads to one
  CPU and repeatedly schedules through the production fair picker.

The state-machine cases drive the negative new-idle failure path and the
missing-entity retry path without depending on load-balancer timing.

Validation
----------

==================  ==========================  =================  =============
Configuration       Features                    SMP4               SMP1
==================  ==========================  =================  =============
Native              lockdep                     44 of 44           42, 2 skipped
C fallback          lockdep                     42 of 42           40, 2 skipped
C-only              lockdep                     5 of 5             4, 1 skipped
PREEMPT_RT          Native fair pick            7 of 7             6, 1 skipped
DEBUG_VFS           Native fair pick, RT        7 of 7             6, 1 skipped
DEBUG_VM            Native fair pick, RT        7 of 7             6, 1 skipped
==================  ==========================  =================  =============

The Native ``hrtimer_core`` suite passes 25 of 25 cases at SMP1 and SMP4. The
CPU-priority suite passes 6 of 6 cases at SMP4 and 3 of 3 runnable cases at
SMP1 with 3 topology-dependent skips.

Native ``rust/kernel.o`` defines ``pick_task_fair()``.
Native ``kernel/sched/fair.o`` defines the narrow helper ABI and retains an
undefined call to the Rust entry. The final ``vmlinux`` has one definition.
``pick_task_fair`` has no module export or automatic Rust export metadata.
The C fallback and C-only objects retain the complete C definition.

Reverse disassembly of the Rust object shows the fair-queue test,
core-scheduling short circuit, new-idle negative/positive/zero result
branches, current-entity update condition, entity retry, and task conversion
call.

The final source passes Rustfmt, production Clippy, Rustdoc, a ``W=1`` build,
focused Rust Sphinx generation, strict checkpatch, changed-hunk clang-format,
and ``git diff --check``. The focused Sphinx run reports only the two existing
cross-document warnings in the Rust index and quick-start pages.

Risk and reopening conditions
-----------------------------

A wrong empty-queue decision can skip runnable fair work or call idle
balancing with active tasks. A wrong current-entity update can corrupt EEVDF
accounting. A wrong retry decision can return no task from an idle runqueue or
discard a valid selected task.

Reopen this boundary if the fair runqueue layout, EEVDF selection, fair clock,
new-idle balancing, task layout, core-scheduling state, retry sentinel, or
runqueue locking changes.
