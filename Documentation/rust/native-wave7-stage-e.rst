.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage E gate
===================

Scope
-----

Stage E closes interrupt-domain lifecycle, IRQ affinity, threaded-interrupt
lifecycle, clock-event programming, time writes, and POSIX timer clock
selection.

The stage contains six mandatory production packages.
Each package directly defines its selected production entries in Rust and
retains complete C fallback and C-only implementations.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - E1
     - ``irq-domain-state``
     - ``157dfff273ee``
   * - E2
     - ``irq-affinity-state``
     - ``9e9d9b9cdce0``
   * - E3
     - ``irq-thread-state``
     - ``de30ccd67c7f``
   * - E4
     - ``clockevent-state``
     - ``926da92e07b7``
   * - E5
     - ``timekeeping-write-state``
     - ``88a5ffe62df9``
   * - E6
     - ``posix-timer-clock-state``
     - ``dc655ef74224``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected entries in ``rust/kernel.o``:

* E1 defines eight GPL IRQ-domain entries and adds 72
  ``rust_helper_irq_domain_*`` helpers.
* E2 defines twelve IRQ-affinity entries and adds 57
  ``rust_helper_irq_affinity_*`` helpers.
* E3 defines fifteen threaded-IRQ entries and adds 77
  ``rust_helper_irq_thread_*`` helpers.
* E4 defines nineteen clock-event entries and adds 78
  ``rust_helper_clockevent_*`` helpers.
* E5 defines fourteen timekeeping-write entries and adds 32
  ``rust_helper_timekeeping_write_*`` helpers. It requires ``PM_SLEEP`` and
  ``RTC_HCTOSYS`` to preserve the conditional RTC sleep wrapper.
* E6 defines seventeen POSIX timer clock entries and adds 34
  ``rust_helper_posix_timer_*`` helpers.

The six packages directly define 85 selected entry symbols and add 350 named
helpers. Rust owns state-machine admission, progression, ordering, rollback,
publication, wakeup, attachment, release, retry, concurrency lifetimes,
recovery, and final result conversion. C retains layouts, clock-table
descriptors, locks, hrtimer primitives, IRQ-chip and signal callbacks,
allocation, diagnostics, and complete fallback and C-only bodies.

The original export classes remain unchanged. The 85 entries contain nineteen
GPL-only exports, one ordinary export, and 65 unexported symbols. No selected
entry has a module namespace.

* E1 keeps all eight entries as GPL-only exports.
* E2 keeps six entries as GPL-only exports and six as internal symbols.
* E3 keeps one entry as a GPL-only export and fourteen as internal symbols.
* E4 keeps four entries as GPL-only exports and fifteen as internal symbols.
* E5 keeps ``do_settimeofday64()`` as an ordinary export and thirteen entries
  internal.
* E6 keeps all seventeen entries internal.

Temporary Fallback and C-only KUnit runs passed common cases for every
package before the temporary objects were moved out.

Integrated runtime gate
-----------------------

The final Native image ``#232`` enabled all six Stage E KUnit suites and kept
``CONFIG_KUNIT_ALL_TESTS`` disabled. Each exact selector ran at SMP1 and
SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1
     - SMP4
   * - ``irq-domain-state``
     - 7 pass
     - 7 pass
   * - ``irq-affinity-state``
     - 9 pass
     - 9 pass
   * - ``irq-thread-state``
     - 6 pass
     - 6 pass
   * - ``clockevent-state``
     - 9 pass
     - 9 pass
   * - ``timekeeping-write-state``
     - 11 pass
     - 11 pass
   * - ``posix-timer-clock-state``
     - 11 pass
     - 11 pass
   * - Total
     - 53 pass
     - 53 pass

The 12 final integrated starts selected 106 cases. All 106 passed with no
failure, skip, or diagnostic report.

The same six suites ran in Native, KASAN Native, KCSAN, and PREEMPT_RT with
lockdep at SMP1 and SMP4:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 53 pass
     - 53 pass
   * - KASAN Native
     - 52 pass
     - 52 pass
   * - KCSAN
     - 52 pass
     - 52 pass
   * - PREEMPT_RT with lockdep
     - 52 pass
     - 52 pass
   * - Total
     - 209 pass
     - 209 pass

The 48 focused starts selected 418 cases. All 418 passed with no failure,
skip, or diagnostic report.
KCSAN ran with ``nohz=off``.

Adjacent and startup coverage
-----------------------------

Each package ran an expanding Native SMP4 adjacent matrix:

.. list-table::
   :header-rows: 1

   * - Package
     - Suites
     - Cases
   * - E1
     - 16
     - 117 pass
   * - E2
     - 17
     - 126 pass
   * - E3
     - 18
     - 132 pass
   * - E4
     - 20
     - 150 pass
   * - E5
     - 22
     - 168 pass
   * - E6
     - 27
     - 240 pass
   * - Total
     - 120
     - 933 pass

All 120 starts passed without failure, skip, or diagnostic report. The E6
matrix used temporary Native image ``#228`` and added timerfd, alarmtimer,
POSIX CPU timer, and hrtimer-core suites to the existing Stage D, Stage E,
tick-broadcast, and timekeeping coverage. Native restored its final
configuration before rebuilding image ``#232``.

Production, Fallback, C-only, and KASAN SMP1 and SMP4 starts reached only the
expected missing-root-filesystem panic for every package. KUnit stayed
disabled in all eight starts per package, 48 starts in total. No image
reported an unexpected diagnostic.

Diagnostics and failure recovery
--------------------------------

Every package exercised independent injected failures and restored paths:

* E1 injects entry and progress failures through each of the eight
  production entries, preserves allocation, hierarchy, association, and
  release state, and recovers failed registration and removal paths.
* E2 injects failures through each of the twelve entries, preserves affinity
  masks, pending migrations, notifier references, and vCPU callback state,
  and retries programming and update paths.
* E3 injects failures through each of the fifteen entries, releases waiter,
  thread, action, and reference state, and recovers dispatch, setup, and stop
  ordering.
* E4 injects failures through each of the nineteen entries, restores
  conversion, state, registration, replacement, unbind, exchange, and
  suspend state, and retries programming paths.
* E5 injects failures through each of the fourteen entries, restores shadow
  time, offsets, sequence state, suspend flags, and timer notification
  ordering, and retries invalid and failed writes.
* E6 injects entry failures through all seventeen entries and a progress
  failure through set replacement, restores interval, overrun, status, and
  signal sequence state, and rejects invalid, non-requeueable, and
  running-cancel paths.

All packages run four-worker concurrency cases. The final Native, KASAN
Native, KCSAN, PREEMPT_RT, and adjacent logs contain no unexpected ``BUG``,
warning, Oops, KASAN report, KCSAN report, lock dependency complaint, RCU
stall, or call trace. PREEMPT_RT enabled lockdep.

The E6 integration exposed three defects inside the package before commit.
The first Native runtime test called ``hrtimer_setup()`` again while the same
hrtimer was queued; the test now cancels before replacing it. The
KUnit-disabled Production compile exposed an unconditional ``null_mut``
import; the import now follows the KUnit configuration. Clippy identified two
missing safety comments and one misplaced comment; the retained unsafe blocks
now state their callback and timer-storage contracts. The temporary Native
slice, E5 timer-broadcast case, and final integrated Stage E matrices then
passed all recorded cases.

Full KASAN images use ``KCFLAGS=-Wframe-larger-than=4096`` for the existing
unrelated frame-limit failures in ``fs/coredump.c`` and
``lib/tests/workqueue_rescuer_state_kunit.c``. Package C, Rust, and KUnit
objects pass separate final strict ``W=1`` builds with the normal 2048-byte
limit.

Static and ABI gate
-------------------

All 48 final Stage E package build classes pass ``LLVM=1 W=1``:
Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production. No build reported a source warning or error.

The object audit covers all 85 entries and 350 helpers across all eight
configurations. Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust
objects own all 85 entries. Their C objects own none of the entries and retain
exactly 350 package helpers. Fallback, KASAN, and C-only C objects own all 85
complete C entries with zero package helpers, and their Rust objects define
none of the entries.

The six KUnit test objects are present only in Native, KASAN Native, KCSAN,
and PREEMPT_RT. Each Rust observation prefix is present in those four builds
and absent from Fallback, KASAN, C-only, and Production objects. No selected
entry, production helper, Rust observer, or global C KUnit control enters any
``vmlinux.symvers``.

All eight ``vmlinux.symvers`` files preserve nineteen GPL-only exports, one
ordinary export, and 65 unexported entries. External proprietary and GPL
module probes enforce the original classes in Native, Fallback, and
Production. E5 resolves ``do_settimeofday64()`` for the intended proprietary
probe and rejects thirteen internal entries. E6 rejects all seventeen entries
for both module licenses. No namespace violation or unexpected module ABI
appears.

Disassembly contains all 85 selected function bodies in every configuration
class:

* Native Rust: 8763 instructions.
* Production Rust: 2652 instructions.
* KASAN Native Rust: 11826 instructions.
* KCSAN Rust: 8763 instructions.
* PREEMPT_RT Rust: 8760 instructions.
* Fallback C: 3289 instructions.
* C-only C: 3405 instructions.
* KASAN C: 8016 instructions.

Native and Production C objects define none of the selected entries, so Rust
does not call a same-named C implementation in those configurations.
Seven negative gate variants reject every package's wrong export class,
wrong helper count, wrong helper prefix, a Fallback Rust definition, a
missing Fallback C object, a missing Native Rust object, and malformed JSON.

Package Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk
``clang-format``, strict checkpatch, commit-email checkpatch, and
``git diff --check`` pass. Focused Sphinx reports only the pre-existing
unresolved ``kernel-docs`` reference. Strict checkpatch applies the existing
suppressions for kernel macro line layout and the test-only direct spinlock
observation.

Gate decision
-------------

Stage E passes. All six packages are complete. The 48 focused starts passed
418 of 418 cases. The final integrated Native matrix passed 106 of 106 cases.
The adjacent matrices passed 933 of 933 cases across 120 starts. All 48
KUnit-disabled starts reached only the expected missing-root panic. Final
object, helper, export, external-module, and disassembly audits report no
mismatch.

No Stage E package or gate dependency remains pending. Wave 7 progress is now
30 completed mandatory packages and five completed stage gates. Stage F may
start with ``sched-pelt-state``.
