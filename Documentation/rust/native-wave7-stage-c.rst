.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage C gate
===================

Scope
-----

Stage C closes direct reclaim, background reclaim, compaction, memory-locking,
NUMA memory-policy, and out-of-memory victim state.

The stage contains six mandatory production packages. Each package directly
defines its selected production entries in Rust and retains a complete C
fallback and C-only implementation.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - C1
     - ``direct-reclaim-state``
     - ``efcd1af3c35b``
   * - C2
     - ``kswapd-state``
     - ``b7c62525cfa0``
   * - C3
     - ``compaction-state``
     - ``2a9ed64ac351``
   * - C4
     - ``mlock-state``
     - ``f12be1260543``
   * - C5
     - ``numa-mempolicy-state``
     - ``599ba67c4aed``
   * - C6
     - ``oom-kill-state``
     - ``61a45168f3f2``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected entries in ``rust/kernel.o``:

* C1 defines the six direct-reclaim production entries and the two shared
  ``flush_reclaim_state()`` and ``snapshot_refaults()`` entries. It adds 105
  ``rust_helper_direct_reclaim_*`` helpers.
* C2 defines the six kswapd production entries and adds 79
  ``rust_helper_kswapd_*`` helpers.
* C3 defines the eight compaction production entries and adds 139
  ``rust_helper_compaction_*`` helpers.
* C4 defines the nine memory-locking production entries and adds 51
  ``rust_helper_mlock_*`` helpers.
* C5 defines the eight NUMA memory-policy production entries and adds 37
  ``rust_helper_mempolicy_*`` helpers.
* C6 defines the eleven OOM killer production entries and adds 129
  ``rust_helper_oom_*`` helpers.

The six packages directly define 50 selected entry symbols and add 540 named
helpers. Rust owns operation and candidate selection, admission, scoring,
policy classification, rebinding, ordering, rollback, retry, publication,
concurrency lifetimes, reaping, and final result conversion. C retains
layouts, locks, RCU, allocator, page, folio, VMA, task, callback, accounting,
diagnostic, timer, and architecture primitives, plus complete fallback and
C-only bodies.

The original export classes remain unchanged. The 50 entries contain one
ordinary export, three GPL-only exports, and 46 unexported symbols:

* C1 keeps both production entries and both shared entries unexported.
* C2 keeps all six production entries unexported.
* C3 keeps all eight production entries unexported.
* C4 keeps ``can_do_mlock()`` as an ordinary export and eight entries
  unexported.
* C5 keeps ``get_task_policy()`` as a GPL-only export with the ``module:kvm``
  namespace and seven entries unexported.
* C6 keeps ``register_oom_notifier()`` and ``unregister_oom_notifier()`` as
  GPL-only exports and nine entries unexported.

Integrated runtime gate
-----------------------

The final Native image enabled all six Stage C KUnit suites and kept
``CONFIG_KUNIT_ALL_TESTS`` disabled. Each exact selector ran at SMP1 and
SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1
     - SMP4
   * - ``direct-reclaim-state``
     - 5 pass
     - 5 pass
   * - ``kswapd-state``
     - 4 pass
     - 4 pass
   * - ``compaction-state``
     - 4 pass
     - 4 pass
   * - ``mlock-state``
     - 4 pass
     - 4 pass
   * - ``numa-mempolicy-state``
     - 4 pass
     - 4 pass
   * - ``oom-kill-state``
     - 4 pass
     - 4 pass
   * - Total
     - 25 pass
     - 25 pass

The 12 integrated boots selected 50 cases. All 50 passed, with no failure or
skip. The integrated source passed eight ``LLVM=1 W=1`` builds without a
source warning or error.

The same six suites ran in Native, KASAN Native, KCSAN, and PREEMPT_RT with
lockdep at SMP1 and SMP4:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 25 pass
     - 25 pass
   * - KASAN Native
     - 25 pass
     - 25 pass
   * - KCSAN
     - 25 pass
     - 25 pass
   * - PREEMPT_RT with lockdep
     - 25 pass
     - 25 pass
   * - Total
     - 100 pass
     - 100 pass

The 48 focused diagnostic starts selected 200 cases. All 200 passed, with no
failure or skip.

Adjacent and startup coverage
-----------------------------

The final integrated Native SMP4 image passed 23 adjacent KUnit suites:
``brk-entry-state`` (5 cases), ``compaction-state`` (4),
``direct-reclaim-state`` (5), ``dup_mmap`` (2), ``exit_mmap`` (2),
``gup-pin-state`` (8), ``kswapd-state`` (4), ``maple-tree-entry-state`` (5),
``mlock-state`` (4), ``mm-teardown-state`` (4), ``mm_lifetime`` (6),
``mmap-entry-state`` (4), ``mprotect-entry-state`` (6),
``mremap-entry-state`` (6), ``numa-mempolicy-state`` (4),
``page-table-map-state`` (7), ``page-table-walk-state`` (8 pass and one
skip), ``process_vm_access_state`` (6), ``vma-modify-state`` (4),
``vma-region-state`` (4), ``vma_state`` (9), ``vma_unmap`` (1), and
``xarray-entry-state`` (7).

The 23 starts selected 116 cases. All 115 runnable cases passed. The
configured page-table-walk case skipped because this image does not
preallocate the required 2 MiB huge page. No case failed, and no start
reported a diagnostic.

Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
SMP4 starts reached only the expected missing-root-filesystem panic. KUnit
stayed disabled in those images.

Diagnostics and failure recovery
--------------------------------

Every package exercised independent injected failures and a restored path:

* C1 injects entry and progress failures through each of the six production
  entries, restores scan and task state, retries node and zone scans, and
  runs four concurrent workers.
* C2 injects failures at each of the six entries and restores request fields,
  task publication, and reclaim state before retry.
* C3 injects failures at each of the eight entries and preserves zone,
  request, page, and task state across rollback and retry.
* C4 injects failures at each of the nine entries and releases acquired
  locks and folio state before retry.
* C5 injects failures at each of the eight entries and restores policy,
  nodemask, VMA, task, and address-space state before retry.
* C6 injects failures at each of the eleven entries and releases the OOM
  mutex, RCU read side, and task and MM references before retry.

All six packages also run four-worker concurrency cases. The final focused,
adjacent, and diagnostic logs contain no unexpected ``BUG``, warning, Oops,
KASAN report, KCSAN report, lock dependency complaint, RCU stall, or call
trace. KCSAN ran with ``nohz=off`` in its normal non-strict configuration.
PREEMPT_RT enabled lockdep. KASAN and KASAN Native builds used
``KCFLAGS=-Wframe-larger-than=4096`` to relax existing unrelated frame-size
diagnostics; the packages and integrated image added no compiler warning.

Static and ABI gate
-------------------

The eight final Stage C builds passed ``LLVM=1 W=1`` in Native, Fallback,
C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production.
No build reported a source warning or error.

The final object audit covers all 50 selected entries and 540 helpers across
all eight configurations. Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production ``rust/kernel.o`` objects own all 50 entries. Their C objects own
none of those entries and retain exactly 540 package helpers. Fallback and
non-direct KASAN C objects retain all 50 complete C entries with zero package
helpers, and their Rust objects define none of the selected entries. C-only
retains all 50 C entries and defines no helpers.

All eight ``Module.symvers`` files preserve one ordinary export, three
GPL-only exports, and 46 unexported symbols. The ordinary export is
``can_do_mlock()``. The GPL-only exports are ``get_task_policy()`` with
``module:kvm``, ``register_oom_notifier()``, and
``unregister_oom_notifier()``. No selected entry keeps an automatic Rust
export, and no helper or KUnit control enters ``Module.symvers``.

An external GPL module named ``kvm`` references all 50 entries in Native,
Fallback, and Production builds. Modpost resolves the four original exports
and reports exactly the 46 originally unexported entries as unresolved. No
namespace violation or new module ABI appears.

Disassembly contains 50 non-empty Native Rust bodies, 50 Production Rust
bodies, and 50 Fallback C bodies. Native and Production C objects define none
of the selected entries, so Rust does not call a same-named C implementation
in those configurations. Package Rustfmt, Clippy, Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, ``git diff --check``, and
commit-message checks passed. The stage gate source checks pass for this
record and the roadmap update.

Gate decision
-------------

Stage C passes. All six packages are complete. The integrated matrix passed
50 of 50 cases. The 48 diagnostic starts passed 200 of 200 cases. The
adjacent matrix passed all 115 runnable cases and skipped one configured
huge-page case. Final object, helper, export, ABI, and disassembly audits
report no mismatch.

No Stage C package or gate dependent remains pending. Wave 7 progress is now
18 completed mandatory packages and three completed stage gates. Stage D may
start with ``rcu-gp-state``.
