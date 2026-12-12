.. SPDX-License-Identifier: GPL-2.0

Real-time group bandwidth state
===============================

Scope
-----

This package moves the real-time group bandwidth state machine to native
Rust. It is the fifth package in Stage M of Wave 6.

``CONFIG_RUST_SCHED_RT_GROUP_STATE`` directly defines the production
entries. The complete C implementation remains available when the option is
disabled or Rust is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``do_start_rt_bandwidth()``.
* ``start_rt_bandwidth()``.
* ``sched_rt_bandwidth_account()``.
* ``balance_runtime()``.
* ``do_sched_rt_period_timer()``.
* ``sched_rt_runtime_exceeded()``.
* ``tg_rt_schedulable()``.
* ``__rt_schedulable()``.
* ``tg_set_rt_bandwidth()``.
* ``sched_group_set_rt_runtime()``.
* ``sched_group_rt_runtime()``.
* ``sched_group_set_rt_period()``.
* ``sched_group_rt_period()``.
* ``sched_rt_can_attach()``.

Rust owns:

* Period-active admission and timer startup.
* Runtime accounting and infinite-runtime bypass.
* Runtime borrowing selection.
* Period span traversal, runtime refresh, overrun consumption, unthrottle,
  idle selection, and enqueue admission.
* Throttle, zero-runtime, boosted-task, and dequeue policy.
* Per-group and hierarchy schedulability admission.
* Runtime conversion, overflow rejection, root protection, and configuration
  publication.
* Task attach admission for real-time tasks.

Retained C boundary
-------------------

C retains the shared ``task_group``, ``rt_bandwidth``, ``rt_rq``, and
``rq_flags`` layouts. C also retains raw locks, runqueue clock and lock
operations, sibling runtime distribution, timer mechanics, hierarchy walks,
runqueue enqueue and dequeue operations, task and group reads, ratio
arithmetic, and the complete fallback implementation.

Forty-eight narrow helpers expose one layout read, field update, lock
operation, iterator operation, hierarchy operation, timer operation, or
runqueue operation each. No helper selects a bandwidth admission, timer
startup, runtime-excess, replenishment, unthrottle, configuration, or attach
transition. No helper forwards a production entry to C.

Period timer order
------------------

The period timer skips a runqueue only when both consumed runtime and local
queued real-time entities are zero. An active runqueue takes the runqueue lock
and refreshes its clock before Rust changes its state.

Rust refreshes finite runtime when runtime sharing is disabled. A throttled
runqueue first considers sibling runtime borrowing. Rust then subtracts the
overrun runtime, unthrottles only when replenished runtime exceeds consumed
runtime, cancels skipped clock accounting for an idle CPU, and updates the
idle result.

The timer keeps the runqueue throttled status from the completed transition.
It returns idle only after the span traversal completes. A disabled or
infinite pool prevents a stale throttle result from keeping the timer active.

The cpumask iterator converts the end sentinel to ``-1``. This keeps Rust
iteration bounded by ``nr_cpu_ids`` and prevents an access past the task-group
runqueue array.

Runtime excess
--------------

An already-throttled runqueue remains throttled unless priority boosting makes
it runnable. A runtime at least as large as the period, or runtime that remains
within the assigned budget, needs no throttle transition.

Rust considers sibling borrowing before a new excess decision. Infinite
runtime ends the decision. A zero pool runtime clears accumulated runtime and
does not throttle boosted tasks. A finite exhausted pool publishes throttled
state, emits one deferred warning, and dequeues the throttled hierarchy.

Group admission
---------------

Rust rejects runtime greater than period unless runtime is infinite. It rejects
a zero runtime tuple when existing real-time tasks would become unable to run.
The ratio of each group cannot exceed the global real-time ratio. The sum of
child ratios cannot exceed the parent ratio.

Rust serializes hierarchy admission with the existing constraints mutex.
Successful admission publishes the bandwidth tuple and all possible-CPU
runtime assignments while holding the original locks.

The runtime and period setters reject microsecond conversion overflow. A
negative runtime means infinite runtime. The root group cannot receive zero
runtime. Attach admission rejects a real-time task when group scheduling is
enabled and the target group has zero runtime.

Focused tests
-------------

``CONFIG_SCHED_RT_GROUP_KUNIT_TEST`` registers the ``sched_rt_group`` suite.

Native configurations run nine cases:

* One real RT task and four concurrent RT tasks.
* Four repeated task start and stop cycles.
* Negative, finite, invalid, and infinite runtime conversion.
* Root, period, maximum-runtime, and infinite-tuple admission.
* Already-throttled, boosted, zero-pool, and exhausted-pool excess policy.
* Sibling borrowing decisions.
* Attach admission.
* Native stage coverage.
* Native failure-injection consumption.

Fallback and C-only configurations run the three real-task cases. Each case
creates a kernel thread, assigns real-time priority, schedules it, stops it,
and verifies progress.

Validation
----------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust entries
     - 9 of 9
     - 9 of 9
   * - C fallback
     - Rust enabled, C entries
     - 3 of 3
     - 3 of 3
   * - C-only
     - ``CONFIG_RUST=n``
     - 3 of 3
     - 3 of 3
   * - KASAN
     - Rust entries, generic KASAN
     - 9 of 9
     - 9 of 9
   * - KCSAN
     - Rust entries, generic KCSAN
     - 9 of 9
     - 9 of 9
   * - Lockdep
     - PREEMPT_RT, PROVE_LOCKING
     - 9 of 9
     - 9 of 9

Every focused run completes the configured KUnit shutdown. The Clang KASAN
image reports one pre-existing early x86 interrupt-controller wild-memory
access before scheduler initialization. An untouched image built before this
package reproduces the same report. No KASAN report follows scheduler startup
or occurs in the RT group path. KCSAN produces no race report. PREEMPT_RT
lockdep produces no lock dependency warning.

The adjacent scheduler matrix passes 59 cases at SMP4 and 59 cases at SMP1.
It covers RT/DL runtime, fair enqueue, fair dequeue, fair runtime, CFS
bandwidth, RT group, and fair wake.

Symbol ownership
----------------

Native ``rust/kernel.o`` defines all fourteen production entries. Native
``kernel/sched/built-in.a`` defines none of them and retains the helper
boundary. Fallback and C-only retain the C definitions and define no Rust
production entry.

The production entries, helpers, and test controls remain unexported.
Automatic Rust export metadata excludes every production and test entry.
Modpost rejects an external reference to a production or test entry.

Risks
-----

The runtime risk is a zero-runtime throttle, a stale boosted result, or a
dequeue without a published throttle. The period risk is an unbounded CPU
iterator, skipped overrun accounting, or an incorrect idle result. The
admission risk is a root-runtime rejection, an overflowing conversion, or a
child ratio greater than its parent. The exit condition is one production
definition for each entry in every configuration class and a clean focused,
adjacent, diagnostic, ABI, and symbol matrix.
