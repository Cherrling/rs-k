.. SPDX-License-Identifier: GPL-2.0

Native fair-class task tick
===========================

Scope
-----

``fair-task-tick`` is the first optional Wave 4 follow-up package. Rust
directly defines ``task_tick_fair()`` and owns the complete fair-class tick
order.

Rust controls fair-entity hierarchy traversal, per-level tick and weight
propagation, root-entity reweighting, queued early return, and the NUMA,
cache, misfit, overutilization, and core policy calls.

The complete C implementation remains under
``#ifndef CONFIG_RUST_SCHED_FAIR_TASK_TICK``. Disabling the option selects
the historical task-tick code.

Tick order
----------

``task_tick_fair()`` first checks whether the current fair entity is queued.
For a queued entity, Rust walks from the task entity to the root. Each level
runs the EEVDF tick and propagates the hierarchical weight.

After the walk, Rust restores the task entity and reweights it against the
root entity. The operation uses the final propagated weight and the entity's
current queue state.

Rust returns before tail policy when the scheduler reports a queued tick.
Otherwise Rust reads the NUMA balancing branch, then runs the NUMA, cache,
misfit, overutilization, and core callbacks in the historical order.

C retains scheduler and runqueue layouts, EEVDF entity operations,
hierarchical weight calculation, task and runqueue locking, NUMA balancing,
cache affinity, capacity and utilization reads, core scheduling, and the
complete fallback implementation.

Failure injection
-----------------

``CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST`` enables 13 stage counters and one
one-shot failure checkpoint for each stage. Test controls also expose the
pure tick-plan decision.

The real-task cases run with either the C implementation or the native Rust
implementation selected. Plan, counter, transition, and failure cases run
only with the native implementation.

Validation gate
---------------

The unit must pass:

* Native, KASAN, and PREEMPT_RT with lockdep KUnit runs with eight cases on
  SMP1 and SMP4.

* Fallback and C-only KUnit runs with three behavior cases on SMP1 and SMP4.

* Real scheduler ticks, four concurrent workers, repeated worker lifecycles,
  tick-plan decisions, and all 13 checkpoints.

* Native, fallback, C-only, KASAN, and PREEMPT_RT production boots on SMP1
  and SMP4.

* Symbol placement, export class, module ABI, and disassembly.

* Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
  ``git diff --check``.

The ten focused boots reported 60 cases. Native, KASAN, and PREEMPT_RT
reported eight cases per boot. Fallback and C-only reported three cases per
boot. All 60 passed.

Native ``rust/kernel.o`` defines ``task_tick_fair()``. Native
``kernel/sched/fair.o`` contains an undefined reference and the retained C
helpers, but no production definition. Fallback and C-only retain their C
definitions. ``task_tick_fair()`` and every Rust test control remain
unexported.

Risk
----

A wrong hierarchy walk can account the same entity twice or miss a throttled
parent. A wrong final weight changes EEVDF eligibility and can give a task
the wrong scheduling share.

A wrong queued return runs tail policy on a delayed tick and can disturb idle
or core-scheduling state. A wrong tail order can evaluate NUMA or capacity
policy before the tick state is valid.

Review conditions
-----------------

Reopen this boundary decision if any of these conditions changes:

* Fair-entity hierarchy, EEVDF tick, weight propagation, or reweight rules
  change.

* Queued tick, NUMA balancing, cache affinity, misfit, overutilization, or
  core-scheduling order changes.

* Runqueue locks, scheduler callbacks, or task lifetime rules change.

* Kernel Rust gains safe direct interfaces for a retained scheduler
  primitive.
