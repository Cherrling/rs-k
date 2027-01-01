.. SPDX-License-Identifier: GPL-2.0

Wave 8 stage D gate
===================

Scope
-----

Stage D closes direct native Rust state in non-RT generic softirq actions,
sparse IRQ descriptor references, IRQ-chip transitions, nested IRQ
enable/disable depth, IRQ move completion, and RCU work handoff.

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
   * - D1
     - ``softirq-action-state``
     - ``f3ac261d07eb7235660a3fb8ded1838b149b3bbc``
   * - D2
     - ``irq-descriptor-ref-state``
     - ``2e81e9b3b48855f1dac5645efbe41ab8987c92fa``
   * - D3
     - ``irq-chip-transition-state``
     - ``bd5dc486e914644a0bb2fc343d415844c890f67b``
   * - D4
     - ``irq-enable-disable-state``
     - ``80eb9810a7646c95a1b36ddc0571f54cae253a6e``
   * - D5
     - ``irq-move-completion-state``
     - ``b5dfbae6e05df34918f365d1d5bfdd6d6eaee09b``
   * - D6
     - ``rcu-work-state``
     - ``a5eea386e342a5cb7e67b24beec0136ff969fbdc``

The roadmap retains the rejected historical candidates
``irq-descriptor-state``, ``irq-chip-driver-state``, ``irq-manage-state``,
``irq-pending-state``, and ``delayed-work-state``. D2 through D6 are the
audited replacements that close the six Stage D package positions.

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, and Production Rust objects directly define all
50 selected production entries in ``rust/kernel.o``. PREEMPT_RT with lockdep
directly defines the 35 entries from D2 through D6. D1 is intentionally
disabled under PREEMPT_RT and retains its complete real-time C implementation.

The six packages retain exactly 129 named C helpers and add 49 Native Rust
KUnit controls outside that helper boundary.

* D1 defines 15 softirq registration, pending raise, bounded dispatch,
  architecture entry, forced-timer, and daemon entries and retains 47 helpers.
  It owns action publication, callback selection and order, bounded restart,
  context and preemption-count restoration, wake selection, rollback, and
  final cleanup. Retained C owns action and per-CPU storage layouts,
  interrupt and context primitives, callback ABIs, accounting and tracepoints,
  architecture stack switching, hotplug and daemon registration, both complete
  fallback paths, and its separate PREEMPT_RT implementation.
* D2 defines six sparse-descriptor reference initialization, acquisition,
  release, RCU handoff, delayed callback, and terminal-cleanup entries and
  retains ten helpers. It owns final-release selection, one-shot RCU handoff,
  callback order, rollback, and terminal cleanup order. Retained C owns sparse
  descriptor storage, ``rcuref``, RCU, kobject and allocation primitives,
  callback ABIs, diagnostics, dense descriptors, and complete fallback paths.
* D3 defines 13 activation, startup, managed-startup, mask, mask-ack, unmask,
  threaded-unmask, disable, shutdown, deactivation, and per-CPU transition
  entries and retains 21 helpers. Non-test direct Rust objects reference 20 of
  those helpers; the test-only parameter supplies the twenty-first. Rust owns
  callback selection and order, state-bit and disable-depth publication,
  managed activation, resend order, per-CPU masks, warning decisions, and
  rollback. Retained C owns descriptor, IRQ-data, chip, mask, lock and
  state-bit layouts, callback and diagnostic ABIs, per-CPU storage, and frozen
  domain, affinity, resend, and shutdown boundaries.
* D4 defines eight public, internal, synchronization-path, and NMI enable and
  disable entries and retains 15 helpers. Non-test direct Rust objects
  reference 14 helpers; the test-only NMI-probe accessor supplies the
  fifteenth. Rust owns nested-depth publication, balanced-enable selection,
  warning decisions, NMI aliases, synchronization order, rollback, and final
  publication. Retained C owns descriptor and IRQ-data layouts, locks, state
  projections, synchronization primitives, diagnostics, frozen chip
  transitions, and export metadata.
* D5 defines five dying-CPU cleanup, hierarchy completion, masked completion,
  active mask-move-unmask completion, and deferred-move policy entries and
  retains 21 helpers. It owns pending comparison, target-mask selection,
  callback order, ``-EBUSY`` retry, hierarchy traversal, rollback, and final
  publication. Retained C owns descriptor, IRQ-data, chip, pending-mask,
  hierarchy, callback, lock, cpumask and diagnostic boundaries plus frozen
  affinity programming.
* D6 defines the RCU transfer callback and ordinary ``queue_rcu_work()`` and
  ``flush_rcu_work()`` entries and retains 15 helpers. Non-test direct Rust
  objects reference 14 helpers; a Native test control supplies the fifteenth.
  Rust owns PENDING admission, duplicate and disabled-inner-work rejection,
  target and callback publication order, post-grace workqueue ordering,
  pending/idle flush selection, rollback, and final publication. Retained C
  owns work, RCU and workqueue layouts, atomic and IRQ primitives, callback
  and barrier ABIs, frozen workqueue queue and flush implementations,
  diagnostics, lifetime boundaries, and export metadata.

C retains every complete fallback body and an independently buildable C-only
path for all 50 selected entries. D1 additionally retains its complete
PREEMPT_RT production implementation. D2 retains an independent dense-descriptor
path alongside its complete sparse fallback, and D4 retains the original C
public and internal enable/disable bodies through the C-only and fallback
configurations. The other packages likewise retain all original selected C
bodies when their direct Rust configuration is disabled.

No selected public C entry is a tail-call adapter to a private Rust body.
Unchanged call sites and callback tables point directly to the Rust
definitions in direct roles. No retained helper chooses ownership,
publication, callback, retry, rollback, diagnostic, or final-release policy.
The 49 Rust controls reset observations, arm or inspect failures, and read
entry-stage state. They and the package-specific C KUnit seams exist only in
applicable KUnit configurations, are absent from Production, and are
unexported.

Export boundary
---------------

Five selected entries retain their ordinary export class:

* D4: ``disable_irq_nosync()``, ``disable_irq()``, and ``enable_irq()``;
  and
* D6: ``queue_rcu_work()`` and ``flush_rcu_work()``.

One selected entry retains its GPL-only class: D4 ``disable_hardirq()``. The
other 44 selected entries are unexported. All 129 helpers, internal entries,
Rust controls, and C test controls remain unexported. C owns every retained
export site so Rust automatic ordinary export generation cannot change the
class. Surrounding frozen APIs, including D1's separate PREEMPT_RT
implementation and D2's dense-descriptor path, retain their established
classes and are not selected Stage D entries.

Integrated runtime gate
-----------------------

The final Stage D integration built Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at ``LLVM=1 W=1``. It enabled all applicable production
and KUnit configurations, kept ``CONFIG_KUNIT_ALL_TESTS`` disabled, and
preserved the prerequisites for softirq, IRQ domains, descriptor references,
chip transitions, nested IRQ disable depth, move completion, RCU, and
workqueues. Native, KASAN Native, and KCSAN enabled all six packages and
suites. PREEMPT_RT enabled D2 through D6 and their five suites while correctly
recording:

.. code-block:: text

   CONFIG_RUST_SOFTIRQ_ACTION_STATE=n
   CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST=n

This exclusion follows D1's frozen Kconfig dependency on ``!PREEMPT_RT`` and
``IRQ_FORCED_THREADING``; D1's complete real-time C implementation remains
active. Each configuration retained ``CONFIG_KCSAN=n`` except KCSAN and
``CONFIG_KASAN=n`` except KASAN Native. PREEMPT_RT recorded ``LOCKDEP=y``,
``PROVE_LOCKING=y``, and ``DEBUG_SPINLOCK=y``. KCSAN booted with ``nohz=off``.

Each compatible exact package suite ran at SMP1 and SMP4 in every
configuration class.

.. list-table::
   :header-rows: 1

   * - Suite
     - Cases per start
     - Classes
     - Starts
     - Selected
     - Pass
     - Expected skip
   * - ``softirq_action_state``
     - 10
     - Native, KASAN Native, KCSAN
     - 6
     - 60
     - 57
     - 3
   * - ``irq_descriptor_ref_state``
     - 10
     - Four classes
     - 8
     - 80
     - 76
     - 4
   * - ``irq-chip-transition-state``
     - 6
     - Four classes
     - 8
     - 48
     - 44
     - 4
   * - ``irq-enable-disable-state``
     - 6
     - Four classes
     - 8
     - 48
     - 44
     - 4
   * - ``irq-move-completion-state``
     - 6
     - Four classes
     - 8
     - 48
     - 44
     - 4
   * - ``rcu-work-state``
     - 6
     - Four classes
     - 8
     - 48
     - 44
     - 4
   * - Total
     - 44
     - Four classes
     - 46
     - 332
     - 309
     - 23

.. list-table::
   :header-rows: 1

   * - Configuration
     - Starts
     - Selected
     - Pass
     - Expected skip
   * - Native
     - 12
     - 88
     - 82
     - 6
   * - KASAN Native
     - 12
     - 88
     - 82
     - 6
   * - KCSAN
     - 12
     - 88
     - 82
     - 6
   * - PREEMPT_RT with lockdep
     - 10
     - 68
     - 63
     - 5
   * - Total
     - 46
     - 332
     - 309
     - 23

The 46 integrated starts selected 332 cases. All 309 eligible cases passed.
The 23 SMP1 four-worker concurrency cases skipped as expected. No case failed,
no start was retried, and every accepted log is free of an attributable
warning, bug, oops, KASAN report, KCSAN report, lock dependency complaint, RCU
stall, or call trace.

Diagnostics and failure recovery
--------------------------------

Each package passed its focused suite in the applicable direct KUnit classes
at SMP1 and SMP4, plus the recorded auxiliary Fallback, C-only, KASAN,
configuration-specific, and package-specific tests. The integration adds a
common SMP1/SMP4 result for every applicable suite.

Every package exercised failure injection and verified a one-shot failure
followed by rollback and a clean retry:

* D1 injects action publication, pending-bit publication, and pending-bit
  clearing after deferred work. It verifies that registration and pending
  state restore exactly, an artificial failure cannot wake the wrong daemon,
  pending work survives a failed clear, preemption and context state return to
  their snapshots, and a later dispatch completes normally.
* D2 injects initialization, acquisition, and non-final-release publication.
  It verifies that a previously live count is restored, a failed acquisition
  releases only the acquired reference, a failed non-final release does not
  schedule an extra RCU callback, and a later transition completes with one
  exact terminal cleanup.
* D3 injects transitions after mask, mask-ack, unmask, startup, disable,
  per-CPU enable publication, and per-CPU disable publication. It verifies
  callback counts, state words, disable depth, resend integration, mask bits,
  domain activation, and per-CPU masks at each rollback point, then runs a
  clean retry.
* D4 injects the slow-path disable-depth publication, zero-to-one transition,
  and nested enable-depth publication. It restores the previous depth and
  state, invokes no chip transition after an injected failure, performs the
  retained synchronization only after a valid transition, and allows a later
  retry to publish exactly once.
* D5 injects pending comparison, masked transition, and active hierarchy
  completion before affinity hardware programming. Chip-callback counts,
  pending and target masks, hierarchy state, and descriptor masks roll back
  exactly, and a clean retry reaches the required terminal completion.
* D6 injects PENDING claim, target publication, and callback publication.
  It rejects duplicate pending work and disabled inner work without mutating
  either state, rolls a failed claim back to idle without publishing a target
  or callback, leaves an injected failure before the grace period with the
  complete work state intact, and completes on a later retry.

Focused and adjacent coverage
-----------------------------

All six packages passed their focused KUnit matrices with failure injection,
stage observation, rollback recovery, and isolated four-worker concurrency.

* D1 started 12 kernels, selected 66 cases, passed 63, took three expected
  SMP1 skips, and failed none. Its adjacent matrix started 36 kernels, selected
  356 cases, passed 346, took ten expected SMP1 skips, and failed none. The one
  recorded PREEMPT_RT SMP4 ``hrtimer_core`` warning is the same frozen warning
  reproduced by its B6 C control and Stage C2 evidence.
* D2 started 12 focused kernels, selected 36 cases, passed 33, and took three
  expected SMP1 skips. Seventeen exact-selector starts selected 26 cases
  without failure. Its adjacent matrix started 36 kernels, selected 218 cases,
  passed 211, took seven expected skips, and failed none.
* D3 started 14 focused kernels, selected 54 cases, passed 50, and took four
  expected SMP1 skips. Thirteen exact-selector starts passed all 18 selected
  suite and case results. Its adjacent matrix started 42 kernels, selected 278
  cases, passed 268, took ten expected skips, and failed none.
* D4 started 14 focused kernels, selected 54 cases, passed 50, and took four
  expected SMP1 skips. Thirteen exact-selector starts passed all 18 selected
  suite and case results. Its 52 adjacent starts selected 312 cases, passed
  299, and took 13 expected SMP1 skips. The smaller KASAN-test role ran the
  four configured C fallback public cases and failed none.
* D5 started 14 focused kernels, selected 54 cases, passed 50, and took four
  expected SMP1 skips. Thirteen exact-selector starts passed all 18 selected
  suite and case results. Its adjacent matrix started 80 kernels over five
  roles, selected 378 cases, passed 366, took 12 expected skips, and failed
  none.
* D6 started 14 focused kernels, selected 54 cases, passed 50, and took four
  expected SMP1 skips. Thirteen exact-selector starts passed all 18 selected
  suite and case results. Its adjacent matrix started 50 kernels, selected and
  passed all 298 cases, and filed no failure or skip.

The packages retained their exact adjacent selectors for frozen tasklet,
IRQ-work, hrtimer, timerqueue and RCU callback state; dense and sparse IRQ
descriptor paths; IRQ domain, affinity, threaded actions and resend;
cross-package Stage D transitions; x86 CPU-hotplug moves; workqueue lifecycle,
pool and rescuer state; and RCU tasks. All 78 package startup runs across the
required formal configurations at SMP1 and SMP4 reached only the expected
missing-root-filesystem panic. KUnit was disabled at that path, and no startup
run produced a package KUnit trace or another fatal diagnostic.

Static and ABI gate
-------------------

Each package passed Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production ``LLVM=1 W=1`` builds. The final
source-aligned package build evidence contains the package-specific focused,
adjacent, fallback, C-only, KASAN, PREEMPT_RT, and alternate direct roles.
The unchanged final package logs contain zero compiler diagnostics. Each of
the four fresh Stage D integration trees completed a full build and an
unchanged final build with a valid ``bzImage``; the final package-scoped and
integration logs contain zero diagnostics. The 48 diagnostics recorded across
the four fresh integration trees were unrelated existing kernel-doc warnings
and were retained as exact baseline evidence.

Strict frame checks restored every checked configuration and package object
byte-for-byte. The package audits covered all formal and adjacent roles and
verified direct Rust ownership and exact helper isolation in Native, KASAN
Native, KCSAN, PREEMPT_RT with lockdep, and Production where applicable. They
verified absence of selected C bodies and public tail-call adapters in direct
roles, and complete selected C definitions in Fallback, C-only, D1's real-time
implementation, and D2's independent dense path. Helper audits verified that
every retained declaration was defined, referenced from Rust, and unexported
within its recorded prefix. Disassembly verified direct object and linked
``vmlinux`` placement, nonempty entry bodies, callback reachability, state
branches, and publication, mask, RCU, retry, and rollback ordering. The
selected entries preserve five ordinary, one GPL-only, and 44 unexported
classes across the formal configurations.

The six external-module ABI matrices passed 48 probes each, for 288 probes in
total. They checked GPL and proprietary resolution, GPL rejection, links to
every private entry, helper, and control, shared layouts, callback signatures,
inline APIs, and the configuration-specific disabled or fallback paths. No
selected proprietary-module link class changed, and every selected ordinary
class remained absent.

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

Stage D passes. All six packages are complete and their commits are ancestors
of ``master`` and ``rs``. The four integration classes produced 46 starts and
332 selected case instances, passing 309 with 23 expected SMP1 concurrency
skips and no failure or retry. All retained C boundaries, complete fallback
and C-only paths, export classes, external-module ABI, failure recovery,
concurrency, adjacent, startup, static, and negative-gate requirements are
satisfied.

Wave 8 now has 24 completed mandatory packages and four completed stage gates.
Stage E is next and may begin with ``sched-autogroup-state`` only after its
required production direct-entry and retained-boundary audit.
