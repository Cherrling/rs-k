.. SPDX-License-Identifier: GPL-2.0

Wave 6 stage M checkpoint
=========================

Scope
-----

Stage M moves futex wait, wake, requeue, and priority-inheritance state
together with central CFS, RT group, and utilization-clamp scheduler state to
native Rust.

The stage contains six mandatory production packages. Each package defines its
selected production entries directly in Rust and retains a complete C fallback
and a C-only configuration.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - M1
     - ``futex-wait-wake-state``
     - ``2a69a9db3c7a``
   * - M2
     - ``futex-requeue-state``
     - ``a7bc2441bcf4``
   * - M3
     - ``futex-pi-state``
     - ``09966c8b3fcb``
   * - M4
     - ``sched-cfs-bandwidth-state``
     - ``3f2c05f2df81``
   * - M5
     - ``sched-rt-group-state``
     - ``08c1bb64281e``
   * - M6
     - ``sched-uclamp-state``
     - ``664db9c7aab9``

Rust ownership
--------------

Rust owns these production decisions:

* Futex wait admission, queue attachment, wake limits, atomic wake operations,
  timeout, signal, restart, and wake return transitions.
* Plain and priority-inheritance requeue limits, move ordering, rollback,
  compare-value handling, and wait-requeue transitions.
* Priority-inheritance lock, unlock, owner publication, waiter handoff,
  deadlock rejection, and stale-owner recovery.
* CFS quota refill, runtime assignment and accounting, throttling,
  unthrottling, period publication, slack distribution, and timer decisions.
* RT group runtime accounting, period refresh, sibling borrowing,
  schedulability admission, configuration, and task attach admission.
* Utilization-clamp request validation, replacement, effective-value
  aggregation, bucket accounting, active reaccounting, initialization, fork
  propagation, and task-group propagation.

C retains task, runqueue, task-group, futex-key, bucket, queue, plist,
PI-state, rtmutex, and bandwidth layouts. C also retains scheduler and futex
locks, RCU, CSS and hierarchy traversal, user copy, follow-page operations,
timers, callbacks, sysctl and cgroup parsing, warnings, and every fallback
body.

Integrated runtime gate
-----------------------

The integrated image enabled the six Stage M suites. Diagnostic
configurations retained the complete Native case set.

.. list-table::
   :header-rows: 1

   * - Package
     - Native
     - Fallback
     - C-only
     - Each diagnostic
   * - ``futex-wait-wake-state``
     - 10
     - 6
     - 6
     - 10
   * - ``futex-requeue-state``
     - 14
     - 11
     - 11
     - 14
   * - ``futex-pi-state``
     - 12
     - 8
     - 8
     - 12
   * - ``sched-cfs-bandwidth-state``
     - 12
     - 3
     - 3
     - 12
   * - ``sched-rt-group-state``
     - 9
     - 3
     - 3
     - 9
   * - ``sched-uclamp-state``
     - 9
     - 4
     - 4
     - 9
   * - Total per boot
     - 66
     - 35
     - 35
     - 66

The configurations were Native, fallback, C-only, KASAN, KCSAN, and
PREEMPT_RT with lockdep. Each configuration ran at SMP1 and SMP4. The 12
configuration and CPU cells selected 668 Stage M cases and passed all 668.

KASAN reported the same early x86 interrupt-controller access as the unmodified
baseline. The report occurs before scheduler initialization. No diagnostic
occurred after scheduler startup. KCSAN and PREEMPT_RT with lockdep reported no
data race, lock, RCU, atomic-sleep, or interrupt-context diagnostic in the
Stage M suites.

The RT SMP1 gate exposed a test-lifetime defect in the priority-inheritance
requeue waiter. The waiter detached its address space while PI cleanup could
still access it. The test now performs futex exit and exec cleanup while the
address space is attached, then detaches it. The corrected RT gate passed three
consecutive SMP1 runs and the SMP4 run. Native, fallback, C-only, KASAN, and
KCSAN also passed the corrected requeue suite.

Production and ABI gate
-----------------------

Each package retained its direct Rust production definitions, complete C
fallback, and C-only selection. Package ABI probes rejected external references
to selected unexported entries. No package introduced a new production export.

The integrated production image keeps ``CONFIG_KUNIT=n``. Production SMP1 and
SMP4 completed startup to the expected missing-root-filesystem panic. The image
contains no Stage M KUnit suite or test-control symbol.

Quality gate
------------

The corrected C test passes clang-format. The changed tree passes
``git diff --check``. The Stage M documentation passes the Rust Sphinx build.
Strict checkpatch reports zero errors, warnings, and checks for the gate
changes.

Gate decision
-------------

Stage M passes. All six packages are complete.

Wave 6 progress is now 42 completed mandatory packages and seven completed
stage gates. Stage N may start with ``timerfd-state``.
