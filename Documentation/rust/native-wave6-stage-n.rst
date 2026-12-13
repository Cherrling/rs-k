.. SPDX-License-Identifier: GPL-2.0

Wave 6 stage N checkpoint
=========================

Scope
-----

Stage N moves timer delivery and timekeeping read state to native Rust.
It includes timerfd, alarm timer, POSIX CPU timer, clocksource watchdog,
tick broadcast, and central timekeeping read state.

The stage contains six mandatory production packages. Each package defines its
selected production entries directly in Rust. Each package retains a complete C
fallback and a C-only configuration.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - N1
     - ``timerfd-state``
     - ``0610d3dd8b86``
   * - N2
     - ``alarmtimer-state``
     - ``a1a2131120ec``
   * - N3
     - ``posix-cpu-timer-state``
     - ``8d1743eb3206``
   * - N4
     - ``clocksource-watchdog-state``
     - ``5344ba0123ce``
   * - N5
     - ``tick-broadcast-state``
     - ``ff8d65b476dd``
   * - N6
     - ``timekeeping-read-state``
     - ``cd6db6c2eea1``

Rust ownership
--------------

Rust owns these production decisions:

* Timerfd creation, file lifetime, clock selection, arm and disarm transitions,
  expiration publication, cancellation, and read delivery.
* Alarm timer start, replacement, cancellation, expiry, remaining-time queries,
  clock conversion, and wake publication.
* POSIX CPU timer accounting, expiry, signal delivery, group initialization,
  task and process clock queries, rearm, and teardown.
* Clocksource watchdog selection, validation windows, timeout handling,
  unstable-source publication, reset, and register actions.
* Tick broadcast device selection, control actions, entry and exit transitions,
  one-shot programming, CPU handoff, and hotplug state.
* Fast and protected timekeeping reads, clock-domain selection, coarse and
  multigrain ordering, seconds access, and hrtimer offset refresh.

C retains timer, hrtimer, clockevent, clocksource, timekeeper, task, signal,
file, lock, and seqcount layouts. C also retains clocksource conversion,
hardware timer programming, locks and seqcount operations, raw atomic access,
callbacks, warnings, scalar conversion, and every fallback body.

The timekeeping fast readers use a separate Rust object. That object has no
patchable function entries. C retains the narrow ``notrace`` helper primitives.
The native ``__ktime_get_real_seconds()`` entry remains in the no-instrument
section and uses a scalar helper.

Integrated runtime gate
-----------------------

The integrated image enabled the six Stage N suites. Diagnostic configurations
retained the complete Native case set.

.. list-table::
   :header-rows: 1

   * - Package
     - Native
     - Fallback
     - C-only
     - Each diagnostic
   * - ``timerfd-state``
     - 13
     - 13
     - 9
     - 13
   * - ``alarmtimer-state``
     - 12
     - 12
     - 7
     - 12
   * - ``posix-cpu-timer-state``
     - 10
     - 10
     - 7
     - 10
   * - ``clocksource-watchdog-state``
     - 8
     - 8
     - 6
     - 8
   * - ``tick-broadcast-state``
     - 9
     - 9
     - 7
     - 9
   * - ``timekeeping-read-state``
     - 7
     - 5
     - 5
     - 7
   * - Total per boot
     - 59
     - 57
     - 41
     - 59

The configurations were Native, fallback, C-only, KASAN, KCSAN, and
PREEMPT_RT with lockdep. Each configuration ran at SMP1 and SMP4. The 12
configuration and CPU cells selected 668 Stage N cases and passed all 668.

KASAN, KCSAN, and PREEMPT_RT with lockdep reported no sanitizer, data race,
lock, RCU, atomic-sleep, or interrupt-context diagnostic in the Stage N suites.
The focused timekeeping suite also passed adjacent timer, clocksource, and tick
tests.

Production and ABI gate
-----------------------

Each package retained its direct Rust production definitions, complete C
fallback, and C-only selection. Native, fallback, C-only, KASAN, KCSAN,
PREEMPT_RT, and production configurations passed W=1 builds.

The production image keeps ``CONFIG_KUNIT=n``. It started at SMP1 and SMP4 and
reached the expected missing-root-filesystem panic. The image contains no Stage
N KUnit suite or test selector.

The timekeeping package retains four unexported entries, four ordinary entries,
and fifteen GPL-only entries. A proprietary module that references the ordinary
entries builds. A GPL module that references every selected exported entry
builds. A proprietary module that references all fourteen GPL-only entries is
rejected at modpost. Helpers and test controls remain absent from
``Module.symvers``.

Quality gate
------------

The changed Rust sources pass Rustfmt.
The tree passes Clippy, Rustdoc, Sphinx, clang-format, strict
checkpatch, and ``git diff --check``.

Gate decision
-------------

Stage N passes. All six packages are complete.

Wave 6 progress is now 48 completed mandatory packages and eight completed
stage gates. Stage O may start with ``udp-send-state``.
