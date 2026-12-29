.. SPDX-License-Identifier: GPL-2.0

Wave 8 stage B gate
===================

Scope
-----

Stage B closes direct native Rust state in queued spinlocks, optimistic-spin
queues, RT-mutex priority inheritance, non-RT mutex contention, non-RT
reader-writer-semaphore wakeup, and no-tick CPU wakeup.

The stage contains six mandatory production packages. Each package directly
defines its selected production entries in Rust and retains complete C
fallback. The C-only builds retain the complete C production paths, including
the original public mutex and rwsem entries when the internal Rust glue layer
is absent.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - B1
     - ``qspinlock-slowpath-state``
     - ``c680d50404f2872c3dbdcf3a78ff13d4ad8085b8``
   * - B2
     - ``osq-wait-queue-state``
     - ``0ad891dd9d3994262935c6b422df02394d394d40``
   * - B3
     - ``rtmutex-pi-chain-state``
     - ``c0d10b14cfbcdbc1a2921926f2fc3d0600c5607f``
   * - B4
     - ``mutex-slowpath-state``
     - ``342dbc4517b43d6bae3df3f5791fc50cbe96008d``
   * - B5
     - ``rwsem-wake-state``
     - ``76d8fb998547e91a6b37609cac7186de66cf498c``
   * - B6
     - ``wake-nohz-cpu-state``
     - ``6b98ec3183828393f3997ba0df8b3cce9275a32f``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep where applicable, and
Production Rust objects directly define the selected production entries in
``rust/kernel.o``. The six packages directly define 11 production entries and
retain 199 named helpers.

* B1 defines the ordinary-exported ``queued_spin_lock_slowpath()`` entry,
  adds 33 helpers, and adds four Rust KUnit controls. It owns pending
  ownership, MCS-node selection and queue publication, successor handoff,
  nested-node exhaustion recovery, cleanup, and final release. Shared lock
  words, per-CPU nodes, architecture ordering, tracing, and paravirtual
  policy remain in C.
* B2 defines the internal ``osq_lock()`` and ``osq_unlock()`` entries, adds
  21 helpers, and adds four Rust KUnit controls. It owns private-node
  initialization, tail exchange and publication, predecessor linking,
  cancellation recovery, successor stabilization, handoff, and unlock
  release. Shared queue and node layouts, per-CPU addressing, scheduler
  predicates, atomic ordering, and mutex/rwsem consumers remain in C.
* B3 defines the internal ``rt_mutex_adjust_prio_chain()`` transition, adds
  31 helpers, and adds four Rust KUnit controls. It owns reverse-lock retry,
  chain stability, requeue and priority publication, deadlock detection,
  task-reference transfer, and terminal rollback. Shared intrusive trees,
  raw locks, scheduler delivery, diagnostics, and the surrounding rtmutex API
  remain in C.
* B4 defines the internal ``rust_mutex_lock_slow()`` and
  ``rust_mutex_unlock_slow()`` transitions, adds 50 helpers, and adds four
  Rust KUnit controls. It owns optimistic owner waiting, waiter-list
  publication and removal, scheduling, signal and wound/wait cancellation,
  retry, handoff, wake delivery, and final task-reference release. Frozen
  Wave 7 public mutex entries continue to define the public API. Both
  production and KUnit options disable under PREEMPT_RT.
* B5 defines the internal ``rust_rwsem_down_read_slowpath()``,
  ``rust_rwsem_down_write_slowpath()``, ``rust_rwsem_wake()``, and
  ``rust_rwsem_downgrade_wake()`` transitions, adds 55 helpers, and adds four
  Rust KUnit controls. It owns reader stealing, waiter publication and
  removal, writer spinning, reader batching, handoff, timeout and RT policy,
  signal cancellation, wake delivery, failure rollback, and final release.
  Frozen Wave 7 public rwsem entries continue to define the public API. Both
  production and KUnit options disable under PREEMPT_RT.
* B6 defines the internal ``wake_up_nohz_cpu()`` entry, adds nine helpers,
  and adds five Rust KUnit controls. It owns offline suppression, full-NOHZ
  local and remote selection, stopped-tick continuation, idle-task
  publication, the single reschedule-and-polling result, IPI selection, and
  terminal ordering. CPU masks, runqueue and task layouts, full-NOHZ IRQ
  work, architecture IPI delivery, and tracepoints remain in C.

The 25 Rust KUnit controls remain outside the 199-helper production boundary.
Package KUnit objects occur only in applicable Native-family KUnit
configurations. Production, Fallback, KASAN, C-only, and disabled
PREEMPT_RT configurations expose no package controls. The 50 helpers and four
controls documented for B4 exclude the reused frozen Wave 7
``rust_mutex_contention_end()`` helper.

C retains the lock-word, per-CPU, MCS, OSQ, rtmutex-tree, waiter, owner,
wake-queue, scheduler, atomic, architecture, tracing, diagnostic, allocation,
locking, SRCU and RCU, callback, and timeout primitives named by each retained
boundary table. C also retains every complete fallback and the independently
buildable C-only path. For B4 and B5, the selected Rust names are internal
glue entries and are accurately absent from C-only; the original public C
mutex and rwsem entries own the complete state directly. No public C entry is
a tail-call adapter to Rust.

The 11 selected entries preserve one ordinary export and ten unexported
internal entries; no selected entry is GPL-only. The ordinary export retains
its unchanged symbol class and namespace. Surrounding public mutex, rwsem,
rtmutex, and other frozen lock exports retain their existing GPL-only or
ordinary categories but are not selected Stage B entries. Every package
helper, internal entry, test control, and package KUnit symbol remains
unexported.

Integrated runtime gate
-----------------------

The final Stage B integration built Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at ``LLVM=1 W=1``. It enabled the applicable B1-B6
production and KUnit configurations, kept ``CONFIG_KUNIT_ALL_TESTS``
disabled, and disabled ``CONFIG_PARAVIRT_SPINLOCKS`` so the queued-spinlock
state ran directly. B4 and B5 remained disabled in PREEMPT_RT through their
existing configuration dependencies. KCSAN booted with ``nohz=off``;
queued-spinlock runs used the documented ``clearcpuid=159`` feature clear.

Each exact package suite ran at SMP1 and SMP4 in every configuration class
where its production path is present.

.. list-table::
   :header-rows: 1

   * - Suite
     - Cases per start
     - SMP1 across applicable classes
     - SMP4 across applicable classes
   * - ``qspinlock``
     - 6
     - 8 pass, 16 expected skip
     - 24 pass
   * - ``osq``
     - 6
     - 8 pass, 16 expected skip
     - 24 pass
   * - ``rtmutex_pi_chain_state``
     - 7
     - 28 pass
     - 28 pass
   * - ``mutex_slowpath_state``
     - 8
     - 24 pass
     - 24 pass
   * - ``rwsem_wake_state``
     - 8
     - 24 pass
     - 24 pass
   * - ``wake_nohz_cpu_state``
     - 10
     - 40 pass
     - 40 pass
   * - Total
     - 45
     - 132 pass, 32 expected skip
     - 164 pass

The four configuration classes are Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep. B4 and B5 contribute to the three applicable classes
in each CPU count, while the other four suites contribute to all four
classes.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across applicable suites
     - SMP4 across applicable suites
   * - Native
     - 37 pass, 8 expected skip
     - 45 pass
   * - KASAN Native
     - 37 pass, 8 expected skip
     - 45 pass
   * - KCSAN
     - 37 pass, 8 expected skip
     - 45 pass
   * - PREEMPT_RT with lockdep
     - 21 pass, 8 expected skip
     - 29 pass
   * - Total
     - 132 pass, 32 expected skip
     - 164 pass

The 44 integrated starts selected 328 cases. All 296 eligible cases passed.
The 32 SMP1 concurrency cases skipped as expected. No case failed, no retry
was needed, and no start reported an unexpected runtime diagnostic. The four
expected skips per applicable SMP1 suite in ``qspinlock`` and ``osq`` account
for the 32 skipped cases.

Diagnostics and failure recovery
--------------------------------

Each package passed its focused suite in the applicable direct KUnit classes
at SMP1 and SMP4, plus the recorded auxiliary Fallback, C-only, KASAN, and
package-specific proxy or runtime runs. All accepted logs contain no
unexpected ``BUG``, ``WARNING``, Oops, KASAN report, KCSAN report, lock
dependency complaint, RCU stall, or call trace attributable to the package.

Every package also ran its exact failure selector and verified one-shot
failure plus retry without stale publication, duplicate ownership, lost
references, or premature final release:

* B1 injects exhaustion of all four nested per-CPU MCS nodes and verifies
  pending rollback, direct-spin recovery, exact node-count release, successor
  handoff, and repeated cleanup. The queued quiet path and the concurrent
  four-worker exclusion cases passed in all applicable classes.
* B2 injects cancellation after publication and verifies Step A, Step B, and
  Step C tail recovery, predecessor stabilization, retry acquisition, and
  final unlock.
* B3 injects a safe early chain exit and verifies reverse-lock release,
  tree and owner restoration, task-reference rollback, and a clean retry.
  It separately covers ownerless requeue, full-chain deadlock cleanup, and
  repeated chain reuse.
* B4 injects a failure after waiter publication bound to a selected mutex
  address and verifies waiter removal, owner-flag restoration, task-state
  restoration, wake cleanup, retry, and final reference release. Signal and
  wound/wait cancellation independently cover their policy rollback.
* B5 injects one failure after waiter publication bound to a selected
  semaphore and verifies queue removal, owner and task-state restoration,
  wake cleanup, retry, and final release. Interruptible signal rollback and
  owner-change termination cover separate recovery paths.
* B6 injects abort before each irreversible publication point and verifies
  that both ordinary task and full-NOHZ IRQ-work state unwind without stale
  bit publication; retry completes normally. The real ABI entry is also run
  on current and online remote CPUs.

The package records retain the intermediate diagnostics that were isolated to
frozen code, including the run-to-run RT-mutex ``failure_count`` fixture
observation and the PREEMPT_RT hrtimer requeue failure reproduced on a
B6-disabled control. Those accepted package decisions retain byte-identity
and control evidence and do not reopen frozen Wave 7 work.

Adjacent and startup coverage
-----------------------------

Each package retained its recorded adjacent regression matrix:

* B1 selected the queued ``rwlock``, ``mutex``, and ``lockref`` consumers. The
  final adjacent matrix passed without a selected case failure.
* B2 selected the frozen ``mutex`` and ``rwsem`` consumers and passed 42 cases
  across four SMP1/SMP4 boots.
* B3 selected ``rtmutex_pi_transition``, ``mutex``, ``rwsem``,
  ``futex_pi_owner``, and ``futex_requeue``; the accepted matrix passed 102
  cases across nine boots. The frozen SMP1 rtmutex blocking-harness limitation
  remains documented and no frozen test was changed.
* B4 selected ``mutex``, ``rwsem``, ``semaphore``, and ``waitqueue`` and
  passed 94 cases across eight boots. Its separate RT adjacent matrix passed
  all 66 selected cases and retained the established expected qspinlock CPU
  skips.
* B5 passed 94 adjacent cases across eight boots for ``mutex``, ``rwsem``,
  ``semaphore``, and ``waitqueue``. Its RT matrix selected 78 cases, passed
  70, and took eight expected qspinlock skips without a failure.
* B6 selected ``sched_wake``, ``timer_wheel``, ``timerqueue``, and
  ``tick_broadcast_state``. Each of its Native and PREEMPT_RT matrices ran
  eight boots and selected 140 cases, passing 133 with seven expected SMP1
  skips. The frozen ``hrtimer_core`` distinguishing failure was reproduced
  without B6 and remained outside the B6 boundary.

All 96 package startup runs across the eight formal configurations at SMP1
and SMP4 reached only the expected missing-root-filesystem panic. KUnit was
disabled or absent at that path, and no startup run produced an unexpected
KUnit trace or other fatal diagnostic.

Static and ABI gate
-------------------

Each package passed Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production ``LLVM=1 W=1`` builds. B1-B3 and B6
also completed four auxiliary test, failure, or adjacent trees; B4 and B5
completed six auxiliary trees. The final unchanged-source builds produced
zero warning or error diagnostics attributable to Stage B sources and valid
``bzImage`` outputs.

Strict 2048-byte ordinary and 4096-byte KASAN frame checks passed for every
package and restored both configuration files and package objects byte for
byte. Object and disassembly audits verified direct Rust entry ownership in
each applicable class, exact helper isolation, complete fallback, complete
C-only public paths, package KUnit object placement, absence of public C
tail-call adapters, and absence of selected package definitions in the
disabled PREEMPT_RT configurations. Helper and adapter audits confirmed every
helper was declared, defined, referenced, and unexported and stayed within
its recorded package prefix.

All formal ``vmlinux.symvers`` records preserve the original export classes
and namespaces. The six external-module ABI matrices passed 240 probes in
total: 24 each for B1 and B2, and 48 each for B3 through B6. They checked
resolution and rejection by GPL and proprietary clients, rejected references
to every private entry, helper, and control where applicable, and exercised
the package-specific public lock layouts, inline APIs, flags, and link
categories. The B4 and B5 C-only probes accounted for their absent internal
Rust glue names and verified that public APIs remained available.

Every package passed seven negative package gates for wrong export class,
helper count, helper prefix, missing C fallback bodies, missing Native Rust
direct definitions, injected definitions in Fallback Rust, and malformed
records. Clippy in Native and Production, byte-identical object restoration,
scoped Rustfmt, Rustdoc, focused Sphinx, changed-hunk clang-format,
``git diff --check``, strict checkpatch, and commit-email checkpatch all
passed. Package records retain any unchanged baseline formatting diagnostics
and their exact attribution.

Gate decision
-------------

Stage B passes. All six packages are complete and their commits are ancestors
of ``master`` and ``rs``. The integrated matrix passed 296 of 328 selected
case instances and skipped 32 expected SMP1 concurrency cases. No Stage B
package or gate dependency remains pending.

Wave 8 now has 12 completed mandatory packages and two completed stage gates.
Stage C may start with ``timer-wheel-enqueue-state``.
