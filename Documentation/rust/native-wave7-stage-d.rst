.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage D gate
===================

Scope
-----

Stage D closes Tree RCU grace-period state, SRCU grace-period state, classic
Tasks RCU state, per-CPU reader-writer semaphore admission, CPU stop
sequencing, and workqueue rescuer lifecycle state.

The stage contains six mandatory production packages. Each package directly
defines its selected production entries in Rust and retains complete C
fallback and C-only implementations.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - D1
     - ``rcu-gp-state``
     - ``1b30e469b281``
   * - D2
     - ``srcu-gp-state``
     - ``41bb6377e870``
   * - D3
     - ``rcu-tasks-state``
     - ``f01e26232f38``
   * - D4
     - ``percpu-rwsem-state``
     - ``65fdf98e2cbe``
   * - D5
     - ``stop-machine-state``
     - ``1739548dbbd4``
   * - D6
     - ``workqueue-rescuer-state``
     - ``89ac1759ccef``, ``7ff9d9a4abb2``

The D6 fix commit stabilizes the rescuer lifecycle KUnit synchronization. It
does not change a production entry or a C fallback path.

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected entries in ``rust/kernel.o``:

* D1 defines the fifteen ordinary and expedited Tree RCU grace-period entries
  and adds 37 ``rust_helper_rcu_gp_*`` helpers.
* D2 defines the seven Tree SRCU grace-period entries and adds 32
  ``rust_helper_srcu_gp_*`` helpers.
* D3 defines the nine classic Tasks RCU entries and adds 147
  ``rust_helper_rcu_tasks_*`` helpers.
* D4 defines the seven per-CPU rwsem entries and adds 48
  ``rust_helper_percpu_rwsem_*`` helpers. Its retained Rust wake callback
  remains outside the helper prefix.
* D5 defines the four stop-machine entries and adds 40
  ``rust_helper_stop_machine_*`` helpers. Its retained callback ABI remains
  separate from the entries.
* D6 defines the seven rescuer entries and adds 62
  ``rust_helper_workqueue_rescuer_*`` helpers. Eight C test controls and seven
  Rust observers stay behind the KUnit configuration.

The six packages directly define 49 selected entry symbols and add 366 named
helpers. Rust owns state-machine admission, progression, ordering, rollback,
publication, wakeup, attachment, release, retry, concurrency lifetimes,
recovery, and final result conversion. C retains layouts, locks, RCU and
scheduler primitives, allocation, task and kthread primitives, timers, work
and pool primitives, CPU masks, diagnostics, and complete fallback and C-only
bodies.

The original export classes remain unchanged. The 49 entries contain 38
GPL-only exports and 11 unexported symbols. No selected entry has an ordinary
export, and no entry has a module namespace.

* D1, D2, and D4 retain all selected entries as GPL-only exports.
* D3 keeps seven entries as GPL-only exports and two as unexported symbols.
* D5 keeps two entries as GPL-only exports and two as unexported symbols.
* D6 keeps all seven entries unexported.

Integrated runtime gate
-----------------------

The final Native image enabled all six Stage D KUnit suites and kept
``CONFIG_KUNIT_ALL_TESTS`` disabled. Each exact selector ran at SMP1 and
SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1
     - SMP4
   * - ``rcu-gp-state``
     - 5 pass
     - 5 pass
   * - ``srcu-gp-state``
     - 5 pass
     - 5 pass
   * - ``rcu-tasks-state``
     - 5 pass
     - 5 pass
   * - ``percpu-rwsem-state``
     - 5 pass
     - 5 pass
   * - ``stop-machine-state``
     - 8 pass
     - 8 pass
   * - ``workqueue-rescuer-state``
     - 8 pass
     - 8 pass
   * - Total
     - 36 pass
     - 36 pass

The 12 final integrated starts selected 72 cases. All 72 passed, with no
failure, skip, or diagnostic report.

The same six suites ran in Native, KASAN Native, KCSAN, and PREEMPT_RT with
lockdep at SMP1 and SMP4:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 36 pass
     - 36 pass
   * - KASAN Native
     - 36 pass
     - 36 pass
   * - KCSAN
     - 36 pass
     - 36 pass
   * - PREEMPT_RT with lockdep
     - 36 pass
     - 36 pass
   * - Total
     - 144 pass
     - 144 pass

The 48 focused starts selected 288 cases. All 288 passed, with no failure,
skip, or diagnostic report.

Adjacent and startup coverage
-----------------------------

The final Native SMP4 image passed 15 adjacent KUnit suites:
``completion`` (7 cases), ``waitqueue`` (19), ``swait`` (6),
``wait_bit`` (7), ``rcuwait`` (8), ``percpu_ref`` (8),
``workqueue_pool_lifecycle`` (8), ``workqueue_work_lifecycle`` (6),
``rcu_callback_lifecycle`` (5), ``rcu-gp-state`` (5),
``srcu-gp-state`` (5), ``rcu-tasks-state`` (5),
``percpu-rwsem-state`` (5), ``stop-machine-state`` (8), and
``workqueue-rescuer-state`` (8).

The 15 starts selected 110 cases. All 110 passed, with no failure, skip, or
diagnostic report.

Production, Fallback, C-only, and KASAN SMP1 and SMP4 starts reached only the
expected missing-root-filesystem panic. KUnit stayed disabled in all eight
starts and no image reported a diagnostic.

Diagnostics and failure recovery
--------------------------------

Every package exercised independent injected failures and restored paths:

* D1 injects entry and progress failures through each of the fifteen
  production entries, restores request, node, worker, and sequence state, and
  retries ordinary and expedited paths.
* D2 injects failures through each of the seven entries, restores per-CPU,
  stack, sequence, callback, and funnel state, and retries synchronous and
  polled paths.
* D3 injects failures through each of the nine entries, releases queues,
  locks, callbacks, timers, and read-side guards, and retries each path.
* D4 injects failures through each of the seven entries, restores counters,
  synchronization state, wait owners, and block flags, and retries admission
  and release paths.
* D5 injects failures through each of the four entries, releases CPU hotplug
  serialization and restores participant, callback, and interrupt state
  before retry.
* D6 injects failures through each of the seven entries, restores worker,
  task, mayday, timer, cursor, reference, and attachment state, and retries
  creation and release paths.

All packages run four-worker concurrency cases. The final Native, KASAN
Native, KCSAN, PREEMPT_RT, and adjacent logs contain no unexpected ``BUG``,
warning, Oops, KASAN report, KCSAN report, lock dependency complaint, RCU
stall, or call trace. KCSAN ran with ``nohz=off``. PREEMPT_RT enabled
lockdep. KASAN Native and KCSAN used
``KCFLAGS=-Wno-frame-larger-than``.

The first integrated Native run exposed one real KUnit race. The D6 SMP4
lifecycle case observed zero ``rescuer_thread`` completions when
``kthread_stop()`` set the stop bit before the new kthread entered its thread
function. The kernel can skip ``threadfn()`` in that normal start-stop
interval. Commit ``7ff9d9a4abb2`` waits for the rescuer entry observer before
teardown and leaves the production and fallback semantics unchanged. Eight
consecutive D6 SMP4 stress starts then passed 64 of 64 cases. The final
integrated and diagnostic matrices passed all recorded cases.

Static and ABI gate
-------------------

The eight final Stage D builds passed ``LLVM=1 W=1`` in Native, Fallback,
C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production.
No build reported a source warning or error.

The final object audit covers all 49 selected entries and 366 helpers across
all eight configurations. Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production ``rust/kernel.o`` objects own all 49 entries. Their C objects own
none of the entries and retain exactly 366 package helpers. Fallback, KASAN,
and C-only C objects own all 49 complete C entries with zero package helpers,
and their Rust objects define none of the entries.

The six KUnit test objects are present only in Native, KASAN Native, KCSAN,
and PREEMPT_RT. Each Rust observation prefix is present in those four builds
and absent from Fallback, KASAN, C-only, and Production objects. Temporary
Fallback and C-only runs passed the common five-case suite at SMP1 and SMP4.

All eight ``Module.symvers`` files preserve 38 GPL-only exports and 11
unexported entries. No helper, KUnit observer, or KUnit control enters
``Module.symvers``. The selected GPL exports use no module namespace.

An external GPL module references all 49 entries in Native, Fallback, and
Production builds. Modpost resolves the 38 original GPL exports and reports
exactly the 11 expected unexported entries as unresolved. No namespace
violation or additional module ABI appears.

Disassembly contains 49 non-empty Native Rust bodies with 3970 instructions,
49 Production Rust bodies with 1685 instructions, and 49 Fallback C bodies
with 2815 instructions. Native and Production C objects define none of the
selected entries, so Rust does not call a same-named C implementation in
those configurations.

Package Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk clang-format,
strict checkpatch, ``git diff --check``, and commit-message checks passed.
The gate fix passes strict checkpatch, clang-format, and ``git diff --check``.
Commit ``483ecd98a153`` corrects the D4 toctree indentation that caused
Sphinx to treat existing Wave 7 documents as missing. The focused Sphinx build
then reports only the pre-existing unresolved ``kernel-docs`` reference.
The stage gate documentation checks pass for this record and the roadmap
update.

Gate decision
-------------

Stage D passes. All six packages are complete. The 48 focused starts passed
288 of 288 cases. The adjacent matrix passed 110 of 110 cases. All eight
KUnit-disabled starts reached only the expected missing-root panic. Final
object, helper, export, external-module, and disassembly audits report no
mismatch.

No Stage D package or gate dependent remains pending. Wave 7 progress is now
24 completed mandatory packages and four completed stage gates. Stage E may
start with ``irq-domain-state``.
