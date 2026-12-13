.. SPDX-License-Identifier: GPL-2.0

Native clocksource watchdog state
=================================

Scope
-----

This package moves the clocksource watchdog state machine to Rust. It is the
fourth package in Stage N of Wave 6.

``CONFIG_RUST_CLOCKSOURCE_WATCHDOG_STATE`` selects the Rust production
entries. The complete C implementation remains available when the option is
disabled or Rust is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``watchdog_check_skew_remote()``.
* ``watchdog_check_skew()``.
* ``clocksource_watchdog()``.
* ``clocksource_watchdog_work()``.
* ``clocksource_reset_watchdog()``.
* ``clocksource_resume_watchdog()``.
* ``clocksource_enqueue_watchdog()``.
* ``clocksource_select_watchdog()``.
* ``clocksource_dequeue_watchdog()``.
* ``__clocksource_watchdog_kthread()``.
* ``clocksource_watchdog_kthread()``.
* ``clocksource_is_watchdog()``.
* ``clocksource_mark_unstable()``.
* ``clocksource_touch_watchdog()``.

All fourteen entries remain internal to the kernel. Rust owns watchdog
selection, frequency validation, remote CPU skew validation, result handling,
unstable demotion, reselection requests, timer start and stop, reset
sequencing, and asynchronous work dispatch.

Retained
--------

C retains the clocksource, watchdog CPU, and watchdog control layouts. C also
retains IRQ-safe and raw spinlocks, timer and workqueue primitives, per-CPU
dispatch, CPU and NUMA topology, clocksource reads and conversion, list and
rating operations, logging, callbacks, and the complete fallback.

Sixty-three narrow helpers expose one field operation, lock operation,
result publication, sequence operation, callback dispatch, list operation,
clocksource read, timer operation, topology lookup, or logging operation each.
No helper selects frequency validity, CPU skew validity, unstable policy,
watchdog selection, reset order, or stop policy.

Watchdog lifecycle
------------------

Selection chooses the highest-rated continuous clocksource that does not require
verification. A replacement clears the reference marker on every watched
source and starts the pinned timer on the boot CPU.

Frequency validation reads the watched source between two watchdog reads. It
checks the readout window, source idle limits, and the calibrated or
uncalibrated frequency tolerance. One mismatch marks the source unstable.
Reference resets only discard stale timestamps.

Remote skew validation hands a sequence between two CPUs. The local and remote
side each read the watched source. Rust rejects a stalled handoff, an oversized
raw delta, or a remote callback dispatch failure.

Unstable demotion clears high-resolution and watchdog markers. It adds a
registered source that is absent from the watchdog list, invokes the source
callback, and schedules reselection when boot has completed.

Focused
-------

``CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST`` registers the
``clocksource_watchdog_state`` suite.

Native configurations run eight cases. Fallback and C-only configurations run
six cases. Coverage includes both signed frequency-delta directions, source
node ownership, stale-result replacement, result actions, NUMA timeout
selection, idempotent unstable demotion, four concurrent policy workers,
failure injection, and stage counters.

Validation
----------

The focused suite must pass at SMP1 and SMP4. Adjacent timer, timerfd, alarm
timer, POSIX CPU timer, and hrtimer suites must pass in the same window.

Native, fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, and production
configurations must pass W=1 builds. Symbol inspection must show one production
definition for each entry and no external module import.

The VM watchdog self-test injects real reference-clock skew. KVM readout stalls
and TCG clock-source drift can exceed the test limits before an injected state
is reached. These virtual timing faults are environmental. The focused state
suite and adjacent timer matrix provide repeatable coverage without weakening
the production tolerance.

Risks
-----

The lock risk is a timer interrupt arriving while a process-context caller holds
the watchdog spinlock. The result risk is a stale result retained for the next
watched source. The list risk is a missing watched source or a source added from
an already linked node.

The frequency risk is a source delta treated as unsigned. The remote risk is a
stale sequence result or a callback that still holds the call-single lock. The
reset risk is a retained timestamp after selection, suspend, or reference
replacement.

The exit condition is one production definition for each entry in every
configuration class and a clean focused, adjacent, diagnostic, ABI, and symbol
matrix.
