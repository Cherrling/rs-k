.. SPDX-License-Identifier: GPL-2.0

Wave 6 performance-event execution state
========================================

Scope
-----

This optional package moves performance-event execution state transitions,
group scheduling, control operations, value aggregation, and address-filter
publication to native Rust.

Rust directly defines six exported production entries:

* ``perf_event_disable()``.
* ``perf_event_enable()``.
* ``perf_event_refresh()``.
* ``perf_event_pause()``.
* ``perf_event_read_value()``.
* ``perf_event_addr_filters_sync()``.

Rust also defines the shared internal state transitions used by those entries
and by retained C callers. The transitions cover state publication, event and
group scheduling, local and cross-CPU selection, refresh admission, and locked
value aggregation.

Rust owns enable and disable eligibility, active CPU publication, grouped add
and rollback, and PMU transaction failure recovery. It also owns pending
disable handling, refresh admission and limit updates, pause and reset, child
count and time aggregation, and address-filter generation publication.

C retains event, context, and PMU layouts, the context mutex and spinlocks,
the child mutex, and cross-CPU function calls. C also retains timekeeping
updates, cgroup hooks, active-list and group or child traversal, PMU
callbacks, and the complete fallback.

Entry audit
-----------

All six production entries are real out-of-line interfaces. They are called
by architecture code, KVM, watchdog, breakpoint, tracing, and driver code.
They remain GPL exports.

``perf_event_enable()`` and ``perf_event_disable()`` are the public control
interfaces. Rust selects whether a CPU transition is necessary before it calls
the retained cross-CPU primitive.

``perf_event_refresh()`` accepts only non-inherited sampling events. Rust adds
the requested limit before it requests enable. Invalid input leaves the event
limit and state unchanged.

``perf_event_pause()`` disables the event, reads its own count, and optionally
clears that count. The caller contract excludes inherited events.

``perf_event_read_value()`` reads the event and attached children while C holds
the context mutex and Rust holds the child mutex.

``perf_event_addr_filters_sync()`` invokes the PMU filter callback only when
the published filter generation differs from the hardware generation.

Retained local and atomic disable entries stay in C. They have special caller
or interrupt context contracts. They select the same Rust state transitions
for locking, group removal, pending disable, and final state publication.

State ownership
---------------

Every transition runs with the matching context lock held. Rust decides the
order of retained lock, callback, traversal, and state operations.

.. list-table::
   :widths: 24 24 52
   :header-rows: 1

   * - Operation
     - Owned decision
     - Required order
   * - State publication
     - ACTIVE, INACTIVE, OFF, and timing closure
     - Close the old interval and update affected siblings. Then publish state.
   * - Event schedule in
     - Active CPU and PMU admission
     - Publish ``oncpu``, issue the barrier, publish ACTIVE, then add to
       the PMU.
   * - Event schedule out
     - CPU removal and pending-disable result
     - Remove from the active list and delete from the PMU. Clear ``oncpu``,
       choose OFF or INACTIVE, then update counters and group state.
   * - Group schedule in
     - Transaction and rollback policy
     - Start the transaction and add the leader and siblings in list order.
       Commit, or roll back the scheduled prefix and cancel.
   * - Group schedule out
     - Sibling stop order
     - Stop the active leader, then stop each sibling in list order.
   * - Enable transition
     - ERROR recovery and scheduling eligibility
     - Reject detached SIBLING leaders in ERROR. Clear ERROR to OFF. Freeze
       time, move OFF to INACTIVE, enable cgroup state, and request reschedule
       only for active matching contexts.
   * - Disable transition
     - Group effect and final OFF state
     - Schedule out an active leader group. Keep siblings INACTIVE. Lower the
       requested event to OFF.
   * - Refresh
     - Inherit and sampling admission
     - Reject inherited or non-sampling input. Update ``event_limit``. Enable
       the selected event.
   * - Pause and reset
     - Count capture and clear
     - Warn for inheritance, disable, read the own count, then clear it on
       request.
   * - Value aggregation
     - Parent and child inclusion
     - Read the parent, add child totals, then read each attached child under
       the child mutex.
   * - Address filters
     - Generation comparison
     - Lock the selected filter head. Compare generations. Invoke the PMU
       callback and publish the generation only when they differ.

Rejected PMU add operations return to INACTIVE and clear ``oncpu``. A failed
PMU transaction commit rolls back every sibling scheduled before the failure
and then rolls back the leader. Counter, frequency, active CPU, and exclusive
state changes balance the successful add and delete operations.

The ``oncpu`` store before ACTIVE publication matches the ordering expected by
event stop and read paths. Pending disable changes the schedule-out result from
INACTIVE to OFF and invokes the cgroup disable hook at the retained position.

Retained boundary
-----------------

``rust/kernel/perf_event_state.rs`` defines the production state machine.
``include/linux/perf-event-state-rust.h`` publishes its helper and test ABI.

Seventy-five helpers expose one retained primitive each:

* Context, CPU, child, and address-filter lock operations.
* Cross-CPU function-call dispatch and context rescheduling.
* State, context, PMU, and event-capability access.
* Time update, interval-freeze, and child-mutex operations.
* Active-list, sibling-list, and child-list traversal.
* Active counter, frequency counter, and exclusive-state updates.
* cgroup enable and disable hooks.
* PMU add, delete, transaction, throttle, and filter callbacks.
* Event limit, count, reset, and read operations.
* Counter and time aggregation access.
* Invariant warnings and filter generation publication.

The helpers do not select an enable or disable transition, schedule order,
transaction rollback, refresh admission, pause result, read aggregate, or
address-filter decision.

All six selected entries retain GPL exports. Helpers, test controls, and the
KUnit suite remain unexported. The complete C implementation is selected by
``CONFIG_RUST_PERF_EVENT_STATE=n``.

Validation gate
---------------

``CONFIG_PERF_EVENT_STATE_KUNIT_TEST`` registers the ``perf-event-state``
suite.

The suite has nine cases:

1. Enable, disable, repeated calls, and pending disable.
2. Group scheduling, PMU add failure rollback, and transaction commit failure
   rollback.
3. Refresh validation, event-limit growth, and rejection paths.
4. Pause count capture and reset.
5. Child count and time aggregation.
6. Address-filter generation synchronization, including inherited parent
   filters.
7. PMU add failure recovery.
8. ERROR recovery and retention of ERROR for a detached SIBLING leader.
9. Four independent concurrent worker loops over enable, refresh, read, pause,
   and disable operations.

The tests register a real fake PMU and create real performance events. Failure
injection reaches the PMU add and transaction commit callbacks.

SMP1 runs eight cases and skips the four-worker case. SMP4 runs all nine.
Native, KASAN Native, KCSAN, and PREEMPT_RT passed the focused suite at SMP1
and SMP4. Three KCSAN rounds are included. The 12 final boots passed 102 cases
with six expected SMP1 concurrency skips and no failures.

All seven test configurations passed the ``hw_breakpoint`` adjacent suite at
SMP1 and SMP4. The 14 boots passed 63 cases and skipped 63 cases under the SMP1
hardware constraint. There were no failures.

The package matrix uses Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production configurations with ``LLVM=1 W=1``.
All eight builds passed without compiler warnings.

Native Rust defines all six production entries and twelve internal state
entries in ``rust/kernel.o``. Native ``kernel/events/core.o`` defines none of
the selected entries and retains exactly 75 named helpers. Fallback and C-only
retain all six C definitions. Fallback retains no native Rust definition.
C-only builds without the Rust implementation.

All six entries remain ``EXPORT_SYMBOL_GPL``. A GPL external-module probe
resolved and linked all six exports in Native and Fallback configurations.
Production SMP1 and SMP4 reached only the expected missing-root panic.

Native and Production Clippy passed. Targeted Rustfmt, Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, and diff checks passed.

Risks
-----

The eligibility risk is an enabled event that stays inactive without a
reschedule or an inactive event that enters a PMU. The publication risk is an
ACTIVE observation that sees the wrong CPU. The grouping risk is an unbalanced
PMU add and delete or an unrecovered transaction prefix.

The control risk is an accepted refresh on an inherited event, a missing count
reset, or a read aggregate that omits children. The filter risk is a skipped or
duplicated PMU callback after a generation change. The locking risk is an
incorrect context, CPU, child, or filter lock order.

The exit condition requires one Native definition for every selected entry and
a complete C fallback. It also requires exact state and rollback order and
balanced active and filter publication. The full focused, adjacent,
diagnostic, symbol, ABI, documentation, and Production matrix must pass.
