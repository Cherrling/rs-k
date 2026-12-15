.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage B gate
===================

Scope
-----

Stage B closes address-space destruction, Maple Tree and XArray entry
boundaries, page-table walks and maps, and GUP pin ownership.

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
   * - B1
     - ``mm-teardown-state``
     - ``ede87c59a807``
   * - B2
     - ``maple-tree-entry-state``
     - ``cff0e8f3a304``
   * - B3
     - ``xarray-entry-state``
     - ``5025b0953db9``
   * - B4
     - ``page-table-walk-state``
     - ``be8901b66d91``
   * - B5
     - ``page-table-map-state``
     - ``550ecfb90536``
   * - B6
     - ``gup-pin-state``
     - ``9ffe51a2bc6c``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected production entries in ``rust/kernel.o``:

* B1 defines ``__mmput()`` and reuses the existing 15
  ``rust_helper_mm_final_*`` helpers without adding a helper.
* B2 defines fourteen advanced Maple Tree traversal, preallocation, store,
  erase, and cleanup entries and adds 10 named helpers.
* B3 defines twenty-four XArray load, allocation, store, mark, split,
  iteration, search, range-store, order, and teardown entries and adds two
  named helpers.
* B4 defines nine page-table range-walk entries and adds 54 named helpers.
* B5 defines fourteen page-table mapping and remapping entries and adds 94
  named helpers.
* B6 defines fourteen GUP acquisition and pin-release entries and adds 52
  named helpers.

The six packages directly define 76 production symbols and add 212 named
helpers. Rust owns the operation selection, argument and state validation,
lock and publication order, partial-progress accounting, failure rollback,
retry, concurrency lifetimes, and final result conversion. C retains layouts,
architecture and page-table primitives, locks and RCU, allocators, page and
folio ownership, callbacks, and complete fallback bodies.

The original export classes remain unchanged. The 76 entries contain 25
normal exports, 38 GPL-only exports, and 13 unexported symbols:

* B1 keeps ``__mmput()`` unexported.
* B2 keeps all fourteen Maple Tree entries GPL-only.
* B3 keeps four XArray entries as normal exports and twenty as GPL-only.
* B4 keeps all nine page-table walk entries unexported.
* B5 keeps ten normal exports, one GPL-only export, and three unexported
  symbols.
* B6 keeps eleven normal exports and three GPL-only exports.

Integrated runtime gate
-----------------------

The final Native image enabled all six Stage B KUnit suites and kept
``CONFIG_KUNIT_ALL_TESTS`` disabled. Each exact selector ran at SMP1 and
SMP4. The page-table walk runs used
``default_hugepagesz=2M hugepagesz=2M hugepages=8``.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1
     - SMP4
   * - ``mm-teardown-state``
     - 4 pass
     - 4 pass
   * - ``maple-tree-entry-state``
     - 5 pass
     - 5 pass
   * - ``xarray-entry-state``
     - 7 pass
     - 7 pass
   * - ``page-table-walk-state``
     - 9 pass
     - 9 pass
   * - ``page-table-map-state``
     - 7 pass
     - 7 pass
   * - ``gup-pin-state``
     - 8 pass
     - 8 pass
   * - Total
     - 40 pass
     - 40 pass

The 12 integrated boots selected 80 cases. All 80 passed. No case failed or
skipped. The integrated build passed ``LLVM=1 W=1`` with no source warning
or error.

The packages also ran their focused suites on Native, KASAN Native, KCSAN,
and PREEMPT_RT with lockdep at SMP1 and SMP4:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 40 pass
     - 40 pass
   * - KASAN Native
     - 40 pass
     - 40 pass
   * - KCSAN
     - 40 pass
     - 40 pass
   * - PREEMPT_RT with lockdep
     - 40 pass
     - 40 pass
   * - Total
     - 160 pass
     - 160 pass

The 48 focused diagnostic starts selected 320 cases. All 320 passed. No
case failed or skipped.

Adjacent and userspace coverage
-------------------------------

The final integrated Native SMP4 image passed twelve adjacent KUnit suites:
``mm_lifetime`` (6 cases), ``exit_mmap`` (2), ``dup_mmap`` (2),
``mmap-entry-state`` (4), ``vma_state`` (9), ``vma-region-state`` (4),
``vma-modify-state`` (4), ``mprotect-entry-state`` (6), ``vma_unmap`` (1),
``page-table-map-state`` (7), ``page-table-walk-state`` (9), and
``process_vm_access_state`` (6). The twelve runs reported 60 passes with no
failure or skip.

Package evidence also records the wider upstream consumers:

* B1 passes the userspace ``exit_mmap`` suite in all seven non-production
  configurations at SMP4.
* B2 passes all eight existing Maple Tree KUnit suites, totaling 56 cases at
  SMP4, plus the six-case debug-enabled suite at SMP1 and SMP4. All seven
  non-production configurations pass 3,809,321 of 3,809,321 Maple Tree
  runtime checks.
* B3 passes all twenty existing XArray KUnit suites, totaling 120 cases at
  SMP4. Native, Fallback, and C-only pass 158,825,682 of 158,825,682 XArray
  runtime checks.

Production SMP1 and SMP4 reach only the expected missing-root-filesystem
panic for all six packages. KUnit stays disabled in every Production image.

Diagnostics and failure recovery
--------------------------------

Every package exercised independent injected failures and a restored path:

* B1 leaves ``mm_count`` unchanged after an entry failure, flushes an
  asynchronous ``mmput_async()`` work item, and completes 64 synchronous and
  asynchronous finalizations across four workers.
* B2 injects failure before each of the fourteen entries and retries through
  the same state. Preallocation, store, erase, and destroy failures preserve
  nodes and flags. Four workers validate 128 completions for each selected
  operation.
* B3 injects failure at each of the twenty-four entries without changing the
  cursor or array, then retries. Split preparation, teardown, and RCU
  reclamation restore reusable state.
* B4 injects failure at each of the nine entries, missing-table allocation,
  PTE installation, callback errors, mapping clipping, premature stop, and
  hugetlb rejection. Retry completes without a partial walk published.
* B5 injects failure at each of the fourteen entries, partial mappings,
  batched and mixed insertion, PFN and mixed mapping, remap preparation, and
  tracking reclamation. Rollback leaves no live mapping or tracking context.
* B6 injects failure at each of the fourteen entries, after the first slow
  page, during a fast walk, and during release. Slow and fast rollback remove
  unpublished state, and release retry finishes exactly one pin release.

The final focused logs contain no unexpected ``BUG``, warning, Oops, KASAN
report, KCSAN report, lock dependency complaint, RCU stall, or call trace.
KCSAN ran with its normal non-strict configuration. PREEMPT_RT enabled
lockdep. KASAN and KASAN Native builds used
``KCFLAGS=-Wframe-larger-than=4096`` to relax existing unrelated frame-size
diagnostics; the packages and integrated image added no compiler warning.

Static and ABI gate
-------------------

Each package passed Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production ``LLVM=1 W=1`` builds. All 48
package builds and the final integrated Native build completed without a
source warning or error.

The final object audit covers all 76 entries across all eight configurations.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production ``rust/kernel.o``
objects own all 76 entries. Their corresponding C objects own none of the
entries and retain exactly 212 package helpers. Fallback and non-direct
KASAN C objects retain all 76 complete C entries with zero package helpers.
C-only retains all 76 C entries. Rust objects present in Fallback and KASAN
define none of the selected entries.

The 15 existing ``rust_helper_mm_final_*`` helpers remain in kernel/fork.c for
every Rust-enabled configuration. C-only defines none. No package helper or
KUnit control enters ``Module.symvers``.

All eight final ``vmlinux.symvers`` files preserve the 25 normal exports, 38
GPL-only exports, and 13 unexported symbol classes. External-module probes
resolve the 63 exported entries and leave exactly the 13 originally
unexported entries undefined in Native, Fallback, and Production builds. No
new module ABI is introduced.

Disassembly contains 76 non-empty Native Rust bodies, 76 Fallback C bodies,
and 76 Production Rust bodies. Native and Production Rust objects do not call
a same-named C implementation. Scoped Rustfmt, Clippy, Rustdoc, focused
Sphinx, clang-format, strict checkpatch, and ``git diff --check`` passed for
the package records and this gate.

Gate decision
-------------

Stage B passes. All six packages are complete. The integrated matrix passed
80 of 80 cases with no failure or skip. The 48 diagnostic starts passed 320 of
320 cases. Final object, helper, export, ABI, and disassembly audits report no
mismatch.

No Stage B package or gate dependent remains pending. Wave 7 progress is now
12 completed mandatory packages and two completed stage gates. Stage C may
start with ``direct-reclaim-state``.
