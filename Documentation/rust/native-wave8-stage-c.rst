.. SPDX-License-Identifier: GPL-2.0

Wave 8 stage C gate
===================

Scope
-----

Stage C closes direct native Rust state in dynamic POSIX clocks, timer tick
devices, non-PPS NTP frequency and phase handling, time namespaces,
non-stop clocksource suspend timing, and timecounters.

The stage contains six mandatory production packages. Each package directly
defines its selected production entries in Rust and retains complete C
fallback. The C-only builds retain the complete C production paths without
package helpers, Rust entries, or Rust test controls.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - C1
     - ``posix-clock-state``
     - ``c7b4dd0bb8b1679af033d8df8faf896c9f39171e``
   * - C3
     - ``tick-device-state``
     - ``282458be332885ea2b07a88a9c818c3431d3a23e``
   * - C4
     - ``ntp-frequency-state``
     - ``86f2e5aace137cf4f2021d0379437070011b52b4``
   * - C5
     - ``time-namespace-state``
     - ``152697a67b15575918e72f3297595882e6e4c3e1``
   * - C6
     - ``clocksource-suspend-state``
     - ``ff16b3fb5dd9278071d7d284bf031fe1bbf1e717``
   * - C7
     - ``timecounter-state``
     - ``72771ead72e8cabeb5f8a881e68f8c05749159dc``

The roadmap retains rejected historical positions C2 and C8, so the six
accepted packages occupy the recorded order C1, C3, C4, C5, C6, and C7.

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production Rust
objects directly define all 67 selected production entries in
``rust/kernel.o``. The six packages retain exactly 188 named C helpers and
add 24 Native Rust KUnit controls outside that helper boundary.

* C1 defines 11 dynamic POSIX clock entries and retains 27 helpers. It owns
  registration and device publication, the read-write gate for open, file
  dispatch, descriptor lookup, and zombie publication, context and device
  reference lifetime, callback and validation order, every rollback path,
  and final release. Shared layouts, read-write-semaphore operations,
  cdev/device operations, allocation, references, inode/file lookup, strict
  timespec validation, callback invocation, diagnostics, callback tables,
  and GPL metadata remain in C.
* C3 defines 22 timer tick-device entries and retains 58 helpers. It owns
  selection and replacement, module-reference rollback, periodic and
  one-shot transitions, handler and expiry preservation, programming retry,
  suspend and resume ordering, freeze decisions, timekeeping handoff,
  shutdown publication, and final detachment. Per-CPU topology and masks,
  IRQ affinity, clock-event field projections, raw locks and seqcounts,
  timekeeping and scheduler bridges, module references, diagnostics, the
  hrtimer callback ABI, and GPL metadata remain in C.
* C4 defines 12 non-PPS NTP entries and retains 21 helpers. It owns clearing
  and reset publication, frequency and phase calculation, skew draining,
  leap and error transitions, timex application and response publication,
  RTC synchronization window, retry, timer and work order, boot
  initialization, and permanent tick-adjustment rollback. Shared NTP
  storage and layouts, hrtimer and workqueue primitives, time and hardware
  reads, persistent-clock and RTC operations, audit setters, the command-line
  parser, reviewed unowned status observation, diagnostics, and export
  metadata remain in C.
* C5 defines 12 time-namespace entries and retains 45 helpers. It owns ktime
  translation, sharing, clone rollback and ucount closure, final release,
  fork and install publication, proc callbacks, offset validation and
  updating, freeze policy, and owner lookup. Randomized layouts, allocation,
  namespace-tree operations, references and ucounts, VDSO allocation, RCU
  reclamation, task and offset locks, clocks and capability predicates,
  display and error-pointer ABI, and GPL metadata remain in C.
* C6 defines seven non-stop clocksource suspend entries and retains 23
  helpers. It owns selection, rating and fallback policy, timing snapshot
  publication, enable and disable decisions, elapsed-cycle acceptance,
  reverse suspend and forward resume order, warning decisions, rollback, and
  watchdog resume handoff. Clocksource layouts and registered-list storage,
  global pointers, callback and cycle-conversion ABI, registration-mutex and
  suspend-phase rules, diagnostics, and watchdog handoff remain in C.
* C7 defines three timecounter entries and retains 14 helpers. It owns
  initialization, callback order, the internal wrapped cycle-read state
  transaction, fractional carry, cycle-anchor and nanosecond-base
  publication, unsigned wrap, and complete snapshot rollback. The public
  layouts, hardware callback ABI, field projections, inline conversion and
  adjustment APIs, diagnostics, and GPL export metadata remain in C.

C retains every complete fallback body and an independently buildable
C-only path for all 67 selected entries. The first five packages retain all
11, 22, 12, 12, and seven complete public and internal C bodies respectively.
C7 retains all
three bodies, including the internal ``timecounter_read_delta()`` entry as
``static noinline`` so the complete named set remains observable. NTP's
separate ``CONFIG_NTP_PPS`` fallback retains the original ordinary
``hardpps()`` export and unexported ``__hardpps()`` implementation. The time
namespace package also retains its ``TIME_NS=n`` inverse, and the
clocksource and timecounter packages retain their complete Rust-disabled
paths.

No selected public C entry is a tail-call adapter to a private Rust body.
Callback tables and unchanged call sites point directly to the Rust
definitions in direct roles. No retained helper chooses selection, ownership,
publication, callback, retry, rollback, diagnostic, or final-release policy.
The 24 Rust controls reset observations, arm or count failures, and read
entry-stage state. They and the package-specific C KUnit seams exist only in
applicable KUnit configurations, are absent from Production, and are
unexported.

Export boundary
---------------

Six selected entries retain their GPL-only export class:

* ``posix_clock_register()`` and ``posix_clock_unregister()``;
* ``tick_broadcast_oneshot_control()``;
* ``do_timens_ktime_to_host()``; and
* ``timecounter_init()`` and ``timecounter_read()``.

The other 61 selected entries are unexported. All package helpers, internal
entries, and Rust and C test controls remain unexported. C owns each retained
GPL export site so Rust automatic ordinary export generation cannot change
the class. Surrounding frozen APIs, including the NTP PPS fallback and the
existing clocksource exports, retain their established classes and are not
selected Stage C entries.

Integrated runtime gate
-----------------------

The final Stage C integration built Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at ``LLVM=1 W=1``. It enabled all six production and
all six KUnit configurations, kept ``CONFIG_KUNIT_ALL_TESTS`` disabled, and
preserved the prerequisites for POSIX timers, tick one-shot and hotplug,
non-PPS NTP, time namespaces, clocksource watchdog, suspend, and clocksource
timing. Each configuration retained ``CONFIG_KCSAN=n`` except KCSAN and
``CONFIG_KASAN=n`` except KASAN Native. PREEMPT_RT recorded ``LOCKDEP=y``,
``PROVE_LOCKING=y``, and ``DEBUG_SPINLOCK=y``. All six packages remain
applicable under PREEMPT_RT; none is disabled there. KCSAN booted with
``nohz=off``.

Each exact package suite ran at SMP1 and SMP4 in every configuration class.

.. list-table::
   :header-rows: 1

   * - Suite
     - Cases per start
     - SMP1 across four classes
     - SMP4 across four classes
   * - ``posix_clock_state``
     - 8
     - 28 pass, 4 expected skip
     - 32 pass
   * - ``tick_device_state``
     - 9
     - 32 pass, 4 expected skip
     - 36 pass
   * - ``ntp_frequency_state``
     - 6
     - 20 pass, 4 expected skip
     - 24 pass
   * - ``time_namespace_state``
     - 7
     - 24 pass, 4 expected skip
     - 28 pass
   * - ``clocksource_suspend_state``
     - 6
     - 20 pass, 4 expected skip
     - 24 pass
   * - ``timecounter_state``
     - 6
     - 20 pass, 4 expected skip
     - 24 pass
   * - Total
     - 42
     - 144 pass, 24 expected skip
     - 168 pass

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 36 pass, 6 expected skip
     - 42 pass
   * - KASAN Native
     - 36 pass, 6 expected skip
     - 42 pass
   * - KCSAN
     - 36 pass, 6 expected skip
     - 42 pass
   * - PREEMPT_RT with lockdep
     - 36 pass, 6 expected skip
     - 42 pass
   * - Total
     - 144 pass, 24 expected skip
     - 168 pass

The 48 integrated starts selected 336 cases. All 312 eligible cases passed.
The 24 SMP1 four-worker concurrency cases skipped as expected. No case
failed, no start was retried, and every accepted log is free of an
attributable warning, bug, oops, KASAN report, KCSAN report, lock
dependency complaint, RCU stall, or call trace.

Diagnostics and failure recovery
--------------------------------

Each package passed its focused suite in the applicable direct KUnit classes
at SMP1 and SMP4, plus the recorded auxiliary Fallback, C-only, KASAN,
configuration-specific, and package-specific tests. The integration adds a
common four-class SMP1/SMP4 result for all six suites.

Every package exercised failure injection and verified a one-shot failure
followed by rollback and a clean retry:

* C1 injects registration add, context allocation, the post-open device
  reference step, context publication, descriptor lookup, and descriptor
  callback failure. It verifies that no device is published before its
  owner, a successful driver open pairs with driver release, the unpublished
  context and acquired device reference unwind exactly once, and descriptor
  guards and file references retain their release order. Repeated open,
  registration, descriptor, and unregistration paths recover cleanly.
* C3 injects module-reference acquisition and exchange failure, device
  programming failure, nested freeze and resume, suspend and shutdown
  publication, and one-shot transition failure. It verifies that the
  current device and handler remain coherent, only the acquired module
  reference is released, programming can retry, freeze depth and its raw
  lock stay balanced, and shutdown clears the per-CPU event pointer only
  after the completed exchange.
* C4 injects boot tick-adjustment parse failure and persistent-clock and RTC
  synchronization failure. It verifies that the previous core adjustment is
  preserved, a persistent-clock boundary receives one fallback attempt, a
  failed attempt re-arms the short retry after its result is known, missing
  hardware completes the handoff, and the timer and work pair cannot publish
  again early. Valid synchronization work then completes normally.
* C5 exercises clone and allocation rollback with exact ucount closure,
  install and proc access through the retained capabilities and locks, and
  injected fork-commit recovery. It verifies that failed clone and commit
  paths restore references and child state, offset validation publishes
  neither a partial monotonic nor a partial boottime value, and a later
  serialized update completes.
* C6 injects selection restoration, failure after source enable, stop before
  source disable, suspend and resume abort points, and the remaining
  package failure stages. Rollback restores the prior selection or timing
  snapshot, disables an enabled non-timekeeping source, preserves required
  pure disable cleanup, and leaves no callback or watchdog handoff from an
  aborted transaction. Retry completes timing and registration traversal.
* C7 injects initialization after the cycle callback, delta publication
  before fractional or cycle-anchor publication, and public read publication
  after the nested transaction. The injected read restores the full captured
  state and returns the restored nanosecond base. A later initialization or
  read observes no partial anchor, fraction, or base and proceeds normally.

The package records retain the accepted environment evidence for the frozen
adjacent timing suites, including serial KVM repeated matrices for the
millisecond-scale alarmtimer and timerfd observations in C1 and the
100-microsecond clock-event expiry in C6 and C7. Those unchanged frozen
suites were not rewritten, and no package failure was waived.

Adjacent and startup coverage
-----------------------------

Each package retained its recorded adjacent regression matrix:

* C1 selected ``posix_timer_clock_state``, ``posix_cpu_timer_state``,
  ``timerfd_state``, and ``alarmtimer_state``. Native and PREEMPT_RT with
  lockdep each passed all 92 selected cases across eight serial starts.
* C3 selected ``clockevent-state``, ``tick_broadcast_state``,
  ``hrtimer_core``, ``timerfd_state``, ``timerqueue``, and
  ``alarmtimer_state``. The final matrix passed 290 cases and took two
  expected skips across 24 starts.
* C4 selected ``timekeeping_read_state``, ``posix-timer-clock-state``,
  ``posix_cpu_timer_state``, ``tick_device_state``, ``timerfd_state``, and
  ``clockevent-state``. The final matrix passed 234 cases and took two
  expected skips across 24 starts.
* C5 selected ``time_namespace_state``, ``pid_namespace_state``,
  ``user_namespace_state``, ``nsproxy_lifecycle``, ``unshare_setns_state``,
  ``timerfd_state``, and ``posix-timer-clock-state``. The final matrix passed
  246 cases and took two expected skips across 28 starts.
* C6 selected ``clocksource_suspend_state``,
  ``clocksource_watchdog_state``, ``timekeeping-write-state``,
  ``clockevent-state``, ``tick_device_state``, and
  ``ntp_frequency_state``. The final matrix passed 186 cases and took six
  expected skips across 24 starts.
* C7 selected ``clocksource_suspend_state``,
  ``clocksource_watchdog_state``, ``timekeeping-write-state``,
  ``clockevent-state``, ``tick_device_state``, and
  ``ntp_frequency_state``. The final matrix passed 186 cases and took six
  expected skips across 24 starts.

All 96 package startup runs across the eight formal configurations at SMP1
and SMP4 reached only the expected missing-root-filesystem panic. KUnit was
disabled at that path, and no startup run produced a package KUnit trace or
another fatal diagnostic.

Static and ABI gate
-------------------

Each package passed Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production ``LLVM=1 W=1`` builds. The final
source-aligned package evidence contains 13 roles for C1, C3, C6, and C7 and
14 roles for C4 and C5, including focused, adjacent, PPS, ``TIME_NS=n``, and
alternate package configurations. The final unchanged-source logs contain
zero compiler diagnostics for those package roles. The four Stage C
integration trees also produced zero warning or error diagnostics and valid
``bzImage`` outputs.

Strict ordinary and KASAN frame checks restored every checked configuration
and package object byte-for-byte. Package object, symbol, and linked
disassembly audits verified direct Rust ownership in each direct class,
exact 27, 58, 21, 45, 23, and 14 helper isolation, package KUnit object
placement, absence of selected C bodies and public tail-call adapters in
direct roles, and complete selected C definitions in Fallback and C-only.
Helper audits verified that every retained declaration was defined,
referenced from Rust, and unexported within its recorded prefix. The
selected entries preserve six GPL-only and 61 unexported classes across
Native, Fallback, C-only, and Production.

The six external-module ABI matrices passed 330 probes in total: 48 for C1,
48 for C3, 62 for C4, 60 for C5, 56 for C6, and 56 for C7. They checked GPL
and proprietary resolution, GPL rejection, links to every private entry,
helper, and control, shared layouts, callback signatures, inline APIs, and
the configuration-specific disabled or fallback paths. No selected
proprietary-module link class changed, and every selected ordinary class
remained absent.

Every package passed seven negative package gates for wrong export class,
wrong helper count, wrong helper prefix, missing C fallback bodies, missing
Native Rust direct definitions, injected definitions in Fallback Rust, and
malformed records. Scoped Rustfmt, Native and Production Clippy with
byte-identical object restoration, Native and Production Rustdoc, focused
Sphinx, changed-hunk and new-file clang-format, strict checkpatch after any
recorded baseline-format suppressions, ``git diff --check``, and
commit-email checkpatch passed. The package records retain every unchanged
baseline diagnostic and its exact attribution.

Gate decision
-------------

Stage C passes. All six packages are complete and their commits are ancestors
of ``master`` and ``rs``. The four integration classes produced 48 starts
and 336 selected case instances, passing 312 with 24 expected SMP1
concurrency skips and no failure or retry. All retained C boundaries,
complete fallback and C-only paths, export classes, external-module ABI,
failure recovery, concurrency, adjacent, startup, static, and negative-gate
requirements are satisfied.

Wave 8 now has 18 completed mandatory packages and three completed stage
gates. Stage D is next and may begin with ``softirq-action-state`` only after
its required production direct-entry and retained-boundary audit.
