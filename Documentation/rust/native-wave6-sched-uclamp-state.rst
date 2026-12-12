.. SPDX-License-Identifier: GPL-2.0

Scheduler utilization clamp state
=================================

Scope
-----

This package moves the scheduler utilization clamp request and effective-value
state machine to native Rust. It is the sixth package in Stage M of Wave 6.

``CONFIG_RUST_SCHED_UCLAMP_STATE`` directly defines the production entries.
The complete C implementation remains available when the option is disabled or
Rust is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``uclamp_validate()``.
* ``uclamp_reset()``.
* ``__setscheduler_uclamp()``.
* ``uclamp_idle_value()``.
* ``uclamp_rq_max_value()``.
* ``__uclamp_update_util_min_rt_default()``.
* ``uclamp_update_util_min_rt_default()``.
* ``uclamp_eff_value()``.
* ``uclamp_rq_inc_id()``.
* ``uclamp_rq_dec_id()``.
* ``uclamp_rq_inc()``.
* ``uclamp_rq_dec()``.
* ``uclamp_rq_reinc_id()``.
* ``uclamp_update_active()``.
* ``uclamp_update_active_tasks()``.
* ``uclamp_fork()``.
* ``uclamp_post_fork()``.
* ``init_uclamp_rq()``.
* ``init_uclamp()``.
* ``cpu_util_update_eff()``.
* ``alloc_uclamp_sched_group()``.

Rust owns:

* Task request range and ordering validation.
* Request replacement after scheduler policy changes, scheduler attribute
  reset requests, and reset-on-fork state.
* Default RT minimum synchronization for non-user-defined requests.
* Task group restriction, system default restriction, and effective value
  selection.
* Per-runqueue bucket membership, task count, local maximum, aggregate
  maximum, idle retention, and defensive refresh.
* Delayed-task enqueue and dequeue admission.
* Active task reaccounting after effective values change.
* Fork, post-fork, runqueue, initial task, root group, and default
  initialization.
* Task group effective clamp propagation and new task group initialization.

Retained boundary
-----------------

C retains the task, runqueue, task group, clamp, bucket, and scheduler
attribute layouts. C also retains the utilization clamp static branch, raw
runqueue and task locks, RCU and CSS traversal, the task group hierarchy,
attribute and field reads, bucket bitfields, warning mechanics, sysctl storage,
cgroup request parsing, and the complete fallback.

Fifty-two narrow helpers expose one attribute read, layout pointer, field read
or update, lock operation, CPU iterator, hierarchy iterator, task walk, static
branch operation, or warning operation each. No helper selects request reset,
effective value, bucket aggregation, reaccounting, initialization, or group
propagation policy. No helper forwards a production entry to C.

Request state
-------------

Rust rejects scheduler attribute minimum or maximum values greater than the
scheduler capacity scale. It also rejects a defined minimum greater than a
defined maximum. A valid request enables the utilization clamp static branch
before scheduler locks are acquired.

When a policy change supplies no explicit clamp request, Rust resets
non-user-defined requests to their policy default. An explicit ``-1`` also
requests a reset. Otherwise an explicit value becomes user-defined.

The fair default minimum is zero. The real-time default minimum is read from the
utilization clamp sysctl. The fair and real-time default maximum are the
scheduler capacity scale.

Effective values
----------------

A task in the root or an autogroup is capped only by the system default. A task
in another task group is first clamped between the task group's effective
minimum and maximum. The system default then caps the result.

The effective result carries a clamp value, bucket index, and user-defined
state. Group restriction clears the user-defined state. System default
restriction also clears it.

Runqueue accounting
-------------------

Enqueue computes the effective value before it increments the selected bucket.
The first task in an idle runqueue replaces the retained idle maximum. A later
task updates the bucket maximum only when its value is greater.

Dequeue ignores inactive tasks. It decrements the bucket count and clears the
task active state. When the bucket becomes empty and it may own the aggregate
maximum, Rust scans buckets from highest to lowest. A maximum clamp with no
runnable tasks retains the last maximum and restores the idle flag.

Reaccounting removes and reinserts one active clamp under the task and runqueue
locks. Group propagation reaccounts every active task under a changed
descendant and skips an unchanged subtree.

Focused tests
-------------

``CONFIG_SCHED_UCLAMP_KUNIT_TEST`` registers the ``sched_uclamp`` suite.

Native configurations run nine cases:

* One fair task and one RT task.
* Four concurrent fair and RT tasks.
* Four repeated task start and stop cycles.
* Request validation, reset, and explicit replacement.
* Root, task group, user-defined, and system default effective values.
* Idle retention, bucket aggregation, removal, and refresh.
* Native stage coverage.
* Native failure-injection consumption.

Fallback and C-only configurations run four real-task cases. Each case creates
fair and RT kernel threads, starts them, verifies progress, and stops them.

Validation
----------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust entries, UCLAMP group
     - 9 of 9
     - 9 of 9
   * - C fallback
     - Rust enabled, C entries
     - 4 of 4
     - 4 of 4
   * - C-only
     - ``CONFIG_RUST=n``
     - 4 of 4
     - 4 of 4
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

Every focused run completed the configured KUnit shutdown. KCSAN and
PREEMPT_RT with lockdep reported no diagnostic. KASAN reported the same x86
interrupt-controller boot report as the unmodified baseline before scheduler
initialization. It reported no diagnostic after scheduler startup.

The adjacent scheduler image enabled the RT/DL runtime, fair enqueue, fair
dequeue, fair runtime, CFS bandwidth, RT group, utilization clamp, and fair
wake suites. The unified run passed 68 of 68 cases at both SMP4 and SMP1.

Symbol ownership
----------------

Native ``rust/kernel.o`` defines all twenty-one production entries. Native
``kernel/sched/built-in.a`` defines none of them and defines all fifty-two
helpers. Fallback and C-only retain the complete C implementation and define no
Rust production entry.

The production entries, helpers, and test controls remain unexported.
Automatic Rust export metadata excludes every production and test entry.
Production contains no utilization clamp KUnit suite or test-control symbol.
Modpost rejected an external reference to ``uclamp_rq_max_value()``.

Risks
-----

The request risk is accepting an out-of-range value, accepting a reversed
request, or enabling the static branch before request validation. The effective
risk is applying a task group cap after the system default, retaining a stale
user-defined flag, or using the wrong bucket index.

The accounting risk is a double decrement, an empty-bucket overflow, a stale
aggregate maximum, or an idle maximum replaced after the idle transition. The
initialization risk is an invalid system default, root request, initial task
request, or possible-CPU traversal. The group risk is a descendant processed
against the wrong parent or an active task left in an old effective bucket.

The exit condition is one production definition for each entry in every
configuration class and a clean focused, adjacent, diagnostic, ABI, and symbol
matrix.
