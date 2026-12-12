.. SPDX-License-Identifier: GPL-2.0

Native CFS bandwidth state
==========================

Scope
-----

This package moves the fair-class CFS bandwidth runtime state machine to
native Rust. It is the fourth package in Stage M of Wave 6.

``CONFIG_RUST_SCHED_CFS_BANDWIDTH_STATE`` directly defines the production
entries. The complete C implementation remains available when the option is
disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``__refill_cfs_bandwidth_runtime()``.
* ``start_cfs_bandwidth()``.
* ``account_cfs_rq_runtime()``.
* ``throttle_cfs_rq()``.
* ``unthrottle_cfs_rq()``.
* ``do_sched_cfs_period_timer()``.
* ``do_sched_cfs_slack_timer()``.
* ``return_cfs_rq_runtime()``.

Rust owns:

* Quota refill, burst accounting, burst clamping, and the runtime snapshot.
* Period-timer startup and period-active publication.
* Runtime assignment and pool consumption.
* Execution-runtime accounting and the throttle decision.
* Throttle-list admission, hierarchical freeze, throttle-clock setup, and
  donor task-work setup.
* Current-runtime catch-up, unthrottle admission, throttle-list removal,
  throttled-time accounting, hierarchy release, leaf-list repair, and idle CPU
  rescheduling.
* Period overrun accounting, idle selection, quota deactivation, and the
  lock-releasing distribution loop.
* Slack refresh-boundary checks, deferred distribution selection, and
  slack-started publication.
* Minimum runtime reservation, runtime return to the pool, and slack-timer
  admission.

Retained C boundary
-------------------

C retains the shared ``cfs_bandwidth`` and ``cfs_rq`` layouts. C also retains
the static bandwidth-use key, bandwidth slice read, raw-spinlock helpers,
interrupt-save helpers, RCU throttle-list operations, hierarchy and donor
task-work callbacks, runtime distribution and IPI mechanics, hrtimer
operations, rescheduling, and the complete fallback implementation.

Fifty-six narrow helpers expose one layout read, field update, lock operation,
list operation, hierarchy walk, task-work operation, hrtimer operation,
distribution primitive, or reschedule operation each. No helper selects a
refill, throttle, unthrottle, period, slack, or runtime-return state
transition. No helper forwards a production entry to C.

Throttle and unthrottle order
-----------------------------

Rust determines whether the current hierarchy entity is runnable. A runnable
entity asks the bandwidth pool for one scheduler slice. A non-runnable entity
asks for one nanosecond. If assignment fails, Rust adds the fair runqueue to
the RCU throttle list before it freezes the hierarchy.

The throttle flag and throttle clock publish only after the hierarchy walk
completes. A runnable donor receives throttle work. This keeps proxy execution
from exiting to user mode while its hierarchy is throttled.

Unthrottle first catches up the current runtime. Rust rejects unthrottle when
runtime is enabled but no runtime remains. It clears the throttle flag, removes
the RCU list entry, accounts throttled time, releases the hierarchy, and
repairs the leaf fair-runqueue list.

The leaf-list check follows the original condition exactly. An empty fair
runqueue continues only when it remains on the leaf list for decay. A
non-empty fair runqueue is added when it is absent. Rust then asserts leaf
completion and reschedules an idle CPU when queued fair entities remain.

Period and slack timers
-----------------------

The period entry deactivates an unlimited quota. A limited quota advances the
period count, refills burst quota, honors the idle transition, advances the
throttled count, and distributes runtime.

Distribution releases the bandwidth lock. It returns whether any throttled
runqueue remains. Rust repeats only when that result is true and the pool still
has runtime. This preserves the original condition and avoids an extra
distribution cycle after the throttle list becomes empty.

Slack handling clears the started flag and refreshes near the period boundary.
It starts deferred distribution only when a limited quota has more than one
scheduler slice of runtime.

Runtime return
--------------

Rust returns runtime only for an enabled fair runqueue with no queued local
entities and more than one millisecond of surplus runtime.

A packed quota returns all surplus except the one-millisecond reservation. A
slack timer starts only when:

* The throttle list is not empty.
* Pool runtime exceeds one scheduler slice.
* A period refresh is not already running or due within seven milliseconds.
* Another slack distribution has not already started.

Rust publishes the slack-started state before it starts the hrtimer. This
prevents repeated return paths from advancing an existing deferred unthrottle.

Focused tests
-------------

``CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST`` registers the
``sched_cfs_bandwidth`` suite.

Native configurations run twelve cases:

* One real fair task and four concurrent fair tasks.
* Four repeated task start and stop cycles.
* Quota refill and burst clamping.
* Runtime assignment for finite and unlimited pools.
* Runtime accounting and throttle selection.
* Period deactivation, idle, distribution, and distribution-stop decisions.
* Slack refresh and distribution decisions.
* Runtime return, refresh, and slack-started decisions.
* Period-start and unthrottle leaf-list decisions.
* Native stage coverage.
* Native failure-injection consumption.

Fallback and C-only configurations run the three real-task cases. Each case
creates a kernel thread, schedules it, stops it, and verifies progress.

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
     - 12 of 12
     - 12 of 12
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
     - 12 of 12
     - 12 of 12
   * - KCSAN
     - Rust entries, generic KCSAN
     - 12 of 12
     - 12 of 12
   * - Lockdep
     - PREEMPT_RT, PROVE_LOCKING
     - 12 of 12
     - 12 of 12

Every focused run completes the configured KUnit shutdown. KASAN produces no
report, KCSAN produces no race report, and PREEMPT_RT lockdep produces no lock
dependency warning.

The C-only build also validates the declaration guard in
``bio-split-state-rust.h``. That guard keeps BIO split production
declarations out of builds without the BIO split Rust option.

The adjacent fair-runtime, fair-enqueue, fair-dequeue, RT/DL runtime, and wake
suites run at SMP4 and SMP1. The production image disables focused tests and
completes the unexported-module and startup probes.

The adjacent suites pass 38 cases at each CPU count. The counts are six
fair-runtime cases, eight fair-enqueue cases, eight fair-dequeue cases, eight
fair-wake cases, and eight RT/DL runtime cases.

Targeted Rustfmt, Clippy, Rustdoc, Sphinx, strict checkpatch, changed-hunk
clang-format, and diff checks pass. Targeted Sphinx reports one existing
documentation-index reference warning that is outside this package.

Symbol and ABI ownership
------------------------

The eight production entries remain unexported. Symbol inspection shows all
eight in native ``rust/kernel.o``. Native ``kernel/sched/built-in.a`` defines
none of them and retains the helper boundary. Fallback and C-only retain the
eight C definitions and no Rust production definitions. Automatic Rust export
metadata excludes the production entries and test helpers. Modpost rejects an
external module that refers to any production or test entry.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A ``cfs_bandwidth`` or ``cfs_rq`` layout field used by the state machine.
* A bandwidth, runqueue, RCU-list, hrtimer, or task-work lock order.
* Hierarchy throttle or unthrottle order.
* Runtime assignment, accounting, return, or reservation policy.
* Period refill, idle, deactivation, or distribution policy.
* Slack refresh or slack-started policy.
* A production export class.
* A helper starts selecting state or forwards a production entry to C.
