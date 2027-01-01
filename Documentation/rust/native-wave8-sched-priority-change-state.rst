.. SPDX-License-Identifier: GPL-2.0

Wave 8 native scheduler priority-change state
=============================================

Scope
-----

This package owns the complete temporary scheduler-class change used by
``set_user_nice()`` and the independent load-weight and class-change entries
that share the same priority state. It covers nice admission, runqueue-lock
scope, DL/RT static-priority updates, ordinary and idle weight selection,
direct or callback load publication, normal and effective priority
publication, temporary dequeue and re-enqueue ordering, scheduling-class
transition callbacks, preemption and reschedule decisions, injected-failure
rollback, and final lock release.

Rust directly defines four production entries in
``rust/kernel/sched_priority_change.rs``. The complete original C bodies
remain guarded and independently buildable.

``CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE`` depends on ``RUST`` and defaults
to enabled. ``CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST`` depends on
``KUNIT`` and defaults to ``KUNIT_ALL_TESTS``. The public policy and class
transition cases run with either the native Rust implementation or the
complete C fallback.

Production entries
------------------

Rust directly defines these four production entries:

* ``set_user_nice()`` -- validates the update, acquires the task runqueue
  lock, selects the DL/RT static-priority-only path or the complete ordinary
  priority transaction, publishes the result, and releases the lock. It
  retains its ordinary export class.
* ``set_load_weight()`` -- selects idle or ordinary weights, scales them
  through the retained boundary, and either invokes the selected
  scheduling-class ``reweight_task`` callback or directly publishes the
  retained load layout. It is unexported.
* ``sched_change_begin()`` -- updates the runqueue clock when required,
  enters the outgoing class, publishes the per-CPU temporary context,
  captures queued and running state and the old priority, dequeues or
  removes the current donor, and leaves the outgoing class. It is
  unexported.
* ``sched_change_end()`` -- enters the replacement class, re-enqueues or
  sets the next task according to the saved state, leaves the replacement
  class, selects wakeup preemption or class-degradation rescheduling, or
  invokes the required ``prio_changed`` callback. It is unexported.

No selected C entry tail-calls Rust. The complete C implementations of the
three entries in ``kernel/sched/core.c`` and ``set_user_nice()`` in
``kernel/sched/syscalls.c`` remain in guarded fallback branches. The C
``EXPORT_SYMBOL(set_user_nice)`` record remains outside both implementation
selections, and Rust export suppression preserves the ordinary class without
creating a second definition.

State transitions
-----------------

``set_user_nice()`` performs the original no-op and ``MIN_NICE``/``MAX_NICE``
admission before taking the task runqueue lock. For DL, FIFO, and RR tasks,
it updates only ``static_prio`` and returns while still under the lock.
Ordinary and idle tasks enter ``sched_change_begin()`` with ``DEQUEUE_SAVE``.
The begin entry updates the clock unless the caller supplied
``DEQUEUE_NOCLOCK``, adds that flag to the matched transaction flags, records
the outgoing class and runqueue state, and dequeues or puts the previous task
only when the captured state requires it.

``set_load_weight()`` captures the stable policy and static priority under
the caller's lock. The idle policy selects the idle weight constants; all
other policies index the retained 40-entry table through the validated
static priority. The retained scaling operation is applied exactly once.
When ``update_load`` is false, Rust publishes the fields directly without
inspecting the task's scheduling class, preserving the early initial-task
contract. When ``update_load`` is true, Rust tests whether the stable class
declares ``reweight_task`` and selects the callback only through a retained
helper. Otherwise it publishes the same load fields directly.

For an ordinary nice update, Rust publishes ``static_prio`` and the selected
weight while the task remains in the temporary dequeue scope. It computes
``normal_prio`` from policy, real-time priority, and static priority, then
publishes the effective priority by preserving an active RT or DL priority
while replacing a normal priority with the new normal value. The matching
``sched_change_end()`` restores the captured queued and running state before
the runqueue lock is released.

``sched_change_begin()`` and ``sched_change_end()`` also own the real
``DEQUEUE_CLASS`` transaction used by scheduler policy changes. Begin calls
``switching_from`` when supplied by the outgoing class before capturing the
old class and priority, and calls ``switched_from`` after the queue removal.
End calls ``switching_to`` when supplied, restores the queue state, and calls
``switched_to``. A queued replacement requests wakeup preemption. A running
replacement requests rescheduling only when the outgoing class is above the
replacement class. A transaction without the class flag invokes the
required new-class ``prio_changed`` callback with the saved old priority.

Three Native-only failure points occur:

1. before publishing a changed static priority;
2. after publishing a static priority and, for ordinary tasks, a load weight,
   before the rest of the transaction is complete;
3. after publishing the new effective and normal priority.

An injected failure consumes one selection and returns to the saved visible
state before the matching transaction ends. The RT and DL branches restore
the saved static priority directly; ordinary tasks restore the saved static
priority, weight, effective priority, and normal priority, then finish the
same begin/end transaction. A clean retry succeeds after each failure.
Production paths compile out failure selection and counters.

Ownership and concurrency
-------------------------

C retains the ``task_struct``, ``sched_class``, ``rq``, ``load_weight``,
``rq_flags``, and ``sched_change_ctx`` layouts; the weight and
inverse-weight tables; policy and priority constants; and the callback ABIs
for the transition and reweight operations. It also retains the frozen
``dequeue_task()``, ``enqueue_task()``, ``put_prev_task()``,
``set_next_task()``, ``wakeup_preempt()``, and ``resched_curr()``
implementations, the per-CPU temporary storage, runqueue clock update, and
the actual task runqueue lock and unlock primitives.

The private scheduler ``rq_flags`` contains the saved interrupt flags,
lockdep pin cookie, and clock-update state and is not part of a public C
layout. Rust uses the complete C-defined
``rust_sched_priority_rq_flags`` bridge in the shared package header as opaque
storage for the retained lock. The scheduler core verifies total size and
the offsets of all three fields with compile-time assertions before the lock
helpers copy them to and from its private local ``rq_flags``. This prevents
Rust from treating the private forward declaration as a zero-sized binding
and ensures task-runqueue unlock restores the caller's exact interrupt and
lockdep state.

The task runqueue lock stabilizes policy, priority, load, class, and queue
membership for the whole update. The per-CPU ``sched_change_ctx`` is
exclusive for one active matched begin/end pair under that lock. Rust writes
the task, class, matched flags, queued and running state, and zero initial
priority into the context before reading the old priority, matching the
original initializer order. Distinct tasks can update separate runqueue-lock
domains concurrently while sharing read-only weight tables, constants, and
scheduling-class callbacks.

Rust introduces no hidden lock, atomic publication, or extended critical
section. It uses atomics only for Native KUnit stage counts, failure
selection, and the last queued/running observation. Failure injection occurs
inside the existing lock scope and completes its rollback before the
matching end entry releases the temporary queue state.

Retained helpers
----------------

C retains exactly 39 helpers with the prefix
``rust_helper_sched_priority_``. Declarations are in
``include/linux/sched-priority-change-state-rust.h`` and definitions are in
``kernel/sched/core.c``:

* task nice, policy, real-time priority, static priority, current priority,
  normal priority, and load-weight projections and stores (10 helpers);
* scheduling-class projection, required reweight callback selection,
  optional callback selection, callback precedence, get-priority projection,
  and queued and current-donor state (7 helpers);
* invocation of the outgoing and incoming class transition hooks and the
  required ``prio_changed`` callback (5 helpers);
* direct calls to the frozen dequeue, enqueue, put-prev, set-next,
  wakeup-preempt, and reschedule entries (6 helpers);
* the ordinary and inverse weight tables and the original ``scale_load()``
  conversion (3 helpers);
* task-rq projection, task-rq lock and unlock, and runqueue-clock update
  (4 helpers);
* per-CPU change-context acquisition and the original runqueue-held
  assertion (2 helpers);
* the two original invalid-flags and class-change diagnostics (2 helpers).

Each helper has one narrow retained owner, is unexported, performs no
selected control-flow decision, and contains no call back into a selected
production entry. The five Native controls use the distinct prefix
``rust_sched_priority_test_`` and are not helpers.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, Native
adjacent, RT adjacent, and RT-group direct roles compile the Rust state
machine. Native, KASAN Native, KCSAN, Native adjacent, RT adjacent, and
RT-group KUnit roles contain the five Rust controls.

With ``CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE`` disabled, all four original
C bodies remain complete. C-only disables ``CONFIG_RUST`` and builds the
same implementations independently. The disabled-package role retains the
complete C implementation with no Rust production definition, helper, or
control leakage. Fallback and C-only objects contain no selected Rust
entry.

Focused and adjacent tests
--------------------------

The focused suite is ``sched-priority-change-state`` in
``lib/tests/test_sched_priority_change.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=sched-priority-change-state
   kunit.filter_glob=sched-priority-change-state.sched_priority_test_public_lifecycle
   kunit.filter_glob=sched-priority-change-state.sched_priority_test_weight_selection
   kunit.filter_glob=sched-priority-change-state.sched_priority_test_nice_policy
   kunit.filter_glob=sched-priority-change-state.sched_priority_test_class_change
   kunit.filter_glob=sched-priority-change-state.sched_priority_test_class_transition
   kunit.filter_glob=sched-priority-change-state.sched_priority_test_rollback_recovery
   kunit.filter_glob=sched-priority-change-state.sched_priority_test_concurrent_four_workers

Direct roles run all seven cases. Fallback-test, C-only-test, and KASAN-test
run the five shared cases through the complete C implementation. The public
case exercises real ``set_user_nice()`` updates, bounds, no-ops, ordinary and
extreme priorities, and restoration of the current task. The weight case
checks the extreme and neutral ordinary weights, idle weights, inverse
weights, and preservation of queue state while directly exercising
``set_load_weight()``. The policy case checks DL, FIFO, and ordinary
priority results without publishing unwanted scheduling state.

The class-change case exercises matched ``DEQUEUE_SAVE`` begin/end cycles and
checks that queued and running state are restored. The class-transition case
uses the real scheduler policy interface to switch the test task from normal
to FIFO and back, requiring the ``DEQUEUE_CLASS`` callback path and verifying
that policy, nice state, and the restored class agree. Native records must
observe at least two completed class endings and begin completions.

The Native-only rollback case injects each of the three failure points in
the ordinary path and the static-priority and weight failure points in both
FIFO and DEADLINE temporary-policy paths. Every case verifies unchanged
visible state, exactly one consumed failure, the rollback stage, a clean
same-operation retry, and restoration to the original task state. The
Native-only concurrency case runs four isolated kernel threads, each
performing eight successful nice updates and restoration cycles at SMP4.
SMP1 skips only this four-worker case.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=sched_wake
   kunit.filter_glob=sched_uclamp
   kunit.filter_glob=sched_cfs_bandwidth
   kunit.filter_glob=task_exit_orchestration
   kunit.filter_glob=task_group_exit_sync
   kunit.filter_glob=poll_select_state

They cover saved and current wake state, utilization clamping, CFS bandwidth,
task exit orchestration, task-group exit synchronization, and the real poll
and select accuracy path that calls ``set_user_nice()``. The adjacent matrix
runs active suites through Native, Fallback, C-only, KASAN, and real
PREEMPT_RT with lockdep at SMP1 and SMP4.

Exports and external-module ABI
-------------------------------

``set_user_nice`` retains its ordinary export class in Native, Fallback,
C-only, and Production. ``set_load_weight``, ``sched_change_begin``,
``sched_change_end``, all 39 helpers, and all five Native controls remain
unexported. The retained ``flush_work`` symbol independently checks GPL-only
module rejection.

External GPL and proprietary module probes cover ordinary access to
``set_user_nice``, GPL-only behavior, unresolved references to all three
selected internal entries, every retained helper, every Native control, and
the shared scheduler and bridge layouts. The probes pass in Native,
Fallback, C-only, and Production.

Validation
----------

The final 15-role matrix, focused and exact-selector KUnit matrices, adjacent
matrix, startup frames, strict-frame restoration, ownership and
helper/adapter audit, linked disassembly, external-module ABI matrix,
negative package gates, Native and Production Clippy and rustdoc, rustfmt,
changed-hunk formatting, focused Sphinx, strict checkpatch, diff, and
commit-email checks are recorded in the E2 package checkpoint and gate
evidence.

Risk: A lock-bridge or runqueue-lock defect can corrupt saved interrupt
state, allow a policy change without the required lock, publish a partial
priority, or leave the task dequeued. A weight or callback-order defect can
select the wrong idle or ordinary weight, call ``reweight_task`` without
dequeue scope, skip the required ``prio_changed`` callback, or publish an
effective priority inconsistent with RT inheritance. A class-transition
defect can omit an outgoing or incoming hook, enqueue without a clock update,
fail to put the current donor, request the wrong preemption action, or fail
to reschedule a class degradation. A rollback defect can restore only part
of the task or load state and expose a retry that consumes the old failure.

Exit condition: Remove a retained boundary only when Rust can own its named
scheduler layout, lock state, clock-update rule, weight table or scaling,
callback ABI, frozen queue operation, or export metadata without changing
the shared layout, interrupt and lockdep restoration, publication order,
queue state, callback order, preemption decision, rollback result,
concurrency, or external-module ABI. The package exits only after all four
entries are direct Rust definitions, C retains exactly 39 narrow helpers,
complete Fallback and C-only paths remain, and every build, focused, failure,
concurrency, adjacent, startup, strict-frame, ownership, disassembly,
external-module ABI, negative-gate, lint, documentation, and package check
passes.
