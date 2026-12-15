.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage A gate
===================

Scope
-----

Stage A closes the remaining public and internal C adapters around user memory
mapping, heap growth, VMA region creation, VMA modification, remapping, and
protection changes.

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
   * - A1
     - ``mmap-entry-state``
     - ``db6a59318839``
   * - A2
     - ``brk-entry-state``
     - ``ab643a0efe24``
   * - A3
     - ``vma-region-state``
     - ``e4f6d3829add``
   * - A4
     - ``vma-modify-state``
     - ``232dd34cf509``
   * - A5
     - ``mremap-entry-state``
     - ``5328c1fea426``
   * - A6
     - ``mprotect-entry-state``
     - ``a4377ee603bf``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected production entries in ``rust/kernel.o``:

* A1 defines ``do_mmap()`` and retains 45 named layout and operation helpers.
* A2 defines ``__x64_sys_brk()`` and, on IA32-enabled x86-64 builds,
  ``__ia32_sys_brk()``. It retains 22 named helpers.
* A3 defines ``mmap_region()`` and retains 10 named helpers.
* A4 defines ``copy_vma()``, ``vma_expand()``, ``split_vma()``,
  ``__split_vma()``, ``vma_shrink()``, ``vma_modify()``, and
  ``commit_merge()``. It adds one named state-initialization helper.
* A5 defines ``copy_vma_and_data()``, ``move_vma()``, ``move_page_tables()``,
  ``move_pgt_entry()``, ``mremap_to()``, ``mremap_at()``, ``remap_move()``,
  and ``do_mremap()``. It adds two named state-initialization helpers.
* A6 defines ``mprotect_fixup()`` and ``do_mprotect_pkey()``. It adds two
  named state-initialization helpers.

The six packages directly define 21 production symbols and 82 named helpers.
The helpers expose projections, predicates, shared layouts, locks, RCU
operations, allocation and page-table primitives, TLB and user-copy
operations, security callbacks, and accounting steps. Rust owns operation
selection, validation order, lock and release order, rollback, publication,
and final result conversion.

C retains the mm, VMA, map, file, page-table, TLB, reverse-map, userfaultfd,
security, accounting, syscall, trace, and architecture boundaries used by
those helpers. C also retains every complete fallback and C-only body.

Integrated runtime gate
-----------------------

The final Native image enabled all six Stage A KUnit suites and kept
``CONFIG_KUNIT_ALL_TESTS`` disabled. Each exact selector ran at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1
     - SMP4
   * - ``mmap-entry-state``
     - 3 pass, 1 skip
     - 4 pass
   * - ``brk-entry-state``
     - 4 pass, 1 skip
     - 5 pass
   * - ``vma-region-state``
     - 3 pass, 1 skip
     - 4 pass
   * - ``vma-modify-state``
     - 3 pass, 1 skip
     - 4 pass
   * - ``mremap-entry-state``
     - 5 pass, 1 skip
     - 6 pass
   * - ``mprotect-entry-state``
     - 5 pass, 1 skip
     - 6 pass
   * - Total
     - 23 pass, 6 skip
     - 29 pass

The 12 integrated boots selected 58 cases. They passed 52 cases and skipped
six expected SMP1 concurrency cases. No case failed. The integrated build
passed ``LLVM=1 W=1`` with no source warning or error.

The packages also ran their focused suites on Native, KASAN Native, KCSAN,
and PREEMPT_RT with lockdep at SMP1 and SMP4:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 23 pass, 6 skip
     - 29 pass
   * - KASAN Native
     - 23 pass, 6 skip
     - 29 pass
   * - KCSAN
     - 23 pass, 6 skip
     - 29 pass
   * - PREEMPT_RT with lockdep
     - 23 pass, 6 skip
     - 29 pass
   * - Total
     - 92 pass, 24 skip
     - 116 pass

The 48 focused diagnostic starts selected 232 cases. They passed 208 cases
and skipped 24 expected SMP1 concurrency cases.

All seven non-production configurations ran the package userspace suites at
SMP4. The 42 configuration runs passed. The mremap suite planned 26 cases on
each of its seven runs and reported 23 passes, three expected failures, and
no ordinary failure.

Native adjacent runs covered ``vma_state``, ``exit_mmap``, ``vma_unmap``,
``dup_mmap``, and every earlier Stage A suite. Adjacent userspace runs
covered ``vma_merge``, ``vma_unmap``, ``dup_mmap``, ``exit_mmap``,
``copy_vma``, ``mmap_entry``, ``mprotect``, and ``brk``. No adjacent run
reported failure.

Production SMP1 and SMP4 reached only the expected missing-root-filesystem
panic for all six packages. KUnit stayed disabled in every Production image.

Diagnostics and failure recovery
--------------------------------

Every package exercised independent injected failures and a restored path:

* A1 leaves the map count and population output unchanged after a region
  failure and permits a successful retry.
* A2 restores the exact break after unmap and expansion failures.
* A3 removes shared writable registration after a region failure, leaves the
  VMA tree unchanged, and permits a retry.
* A4 restores split, shrink, modify, and copy state after entry and link
  failures. Copy failure runs the reverse-order cleanup path.
* A5 injects failures at each direct entry and in page-table movement.
  Rollback restores the source mapping and data, and retry succeeds.
* A6 injects failures at both direct entries without changing VMA flags, map
  count, or the fixup output pointer.

The final logs contain no unexpected ``BUG``, warning, Oops, KASAN report,
KCSAN report, lock dependency complaint, RCU stall, or call trace. KCSAN
reported its normal non-strict configuration. PREEMPT_RT enabled lockdep.

KASAN Native focused and userspace reruns used
``QEMU_CPU=Skylake-Client,pku=on``. QEMU ``-cpu max`` produced a startup-only
KASAN false positive before KUnit started. The clean reruns exercised the
allocated protection-key path without a KASAN report.

The A6 KASAN and KASAN Native builds used
``KCFLAGS=-Wframe-larger-than=4096`` only to relax the existing unrelated
``fs/coredump.c:1156`` stack-frame diagnostic. The package and integrated
source changes introduced no compiler warning.

Static and ABI gate
-------------------

Each package passed Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT, and Production ``LLVM=1 W=1`` builds. The 48 package builds and
the integrated Native build all completed with no source warning or error.

Native and Production ``rust/kernel.o`` objects own the 21 selected entries.
The corresponding C objects contain only the named helpers. Fallback and
C-only objects retain the complete C entry paths. A4, A5, and A6 retain their
component adapters only in Fallback and non-direct configurations.

Every selected production entry keeps its original unexported symbol class.
No selected entry, new helper, or KUnit control enters ``Module.symvers``.
Existing component adapter exports remain only where the prior Fallback or
non-direct configuration used them. Out-of-tree module probes failed modpost
for every selected entry in Native, Fallback, and Production builds.

Disassembly shows complete Rust bodies for every selected entry and no call
to a same-named C implementation or removed adapter. Fallback disassembly
shows the complete C bodies for A1 through A3 and the retained C wrappers and
matching adapter calls for A4 through A6.

Gate decision
-------------

Stage A passes. All six packages are complete. The integrated matrix passed
52 of 58 selected cases and skipped six expected SMP1 concurrency cases. No
Stage A package or gate dependent remains pending.

Wave 7 progress is now six completed mandatory packages and one completed
stage gate. Stage B may start with ``mm-teardown-state``.
