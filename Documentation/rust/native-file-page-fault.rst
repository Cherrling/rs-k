.. SPDX-License-Identifier: GPL-2.0

Native file-backed page-fault dispatch and completion
=====================================================

Introduction
------------

``CONFIG_RUST_FILE_PAGE_FAULT`` selects native Rust for file-backed missing
page faults. The option builds on the Rust page-fault core, filemap page
cache, and native reverse-map boundaries.

Rust defines two production entries:

* ``finish_fault()``
* ``do_fault()``

Ownership boundary
------------------

Rust owns these decisions:

* Read fault-around fallback and stable-address checking.
* Private COW preparation, anonymous folio allocation, page copy, and rollback.
* Shared-write ``page_mkwrite`` dispatch and dirty-page publication.
* File-size and PMD fallback selection.
* PTE-range alignment, locking, revalidation, and TLB update selection.
* Folio reference, reverse-map, PTE, and MM accounting order.
* Source and COW folio release after every failure.
* Preallocated page-table cleanup after the mmap lock can be released.

C retains these primitives:

* Fault, VMA, file, mapping, page, folio, and page-table layouts.
* VMA, mmap, folio, page, and page-table locks.
* Filesystem fault, map-pages, and page-mkwrite callbacks.
* Page-cache lookup, allocation, copy, and dirty throttling.
* Page-table construction and installation.
* Reverse mapping, LRU insertion, MM counters, and TLB maintenance.
* The complete fallback implementation.

The helper ABI is in ``include/linux/file-page-fault-rust.h``. Rust defines
the two production entries and their state transitions. The helpers perform
layout access, allocation, locking, page-table, reverse-map, and accounting
operations.

Entry lifecycle
---------------

``do_fault()`` captures the owning mm before dispatch. A shared write can
reach dirty-page throttling, which can release the mmap lock and invalidate
the VMA pointer. Final preallocated page-table cleanup uses the captured mm.
This preserves the original C lifetime contract.

The missing-fault entry first checks for a fault callback. A VMA without one
locks and rechecks the PTE. A present PTE returns ``VM_FAULT_NOPAGE`` so the
hardware can retry. A missing PTE returns ``VM_FAULT_SIGBUS``.

Read faults
-----------

Rust tries fault-around first. If no surrounding page is ready, it dispatches
the filesystem fault callback, locks the source folio, and completes the
mapping through ``finish_fault()``.

The completion path checks stable addresses for private mappings. It prevents
PTE mappings beyond the regular-file size and PMD mappings across the file
size. Shmem remains allowed to map PMDs across the inode size for its existing
ABI.

Private COW faults
------------------

Rust prepares the anon_vma, allocates a COW folio, dispatches the file fault,
and copies the source page. A copy-machine-check failure returns
``VM_FAULT_HWPOISON``. The normal path marks the COW folio uptodate and
publishes it through ``finish_fault()``.

The source folio is unlocked and released after copy completion. A COW folio
is released after every failed publication. A retry from the file callback
does not retain unused COW state.

Shared write faults
-------------------

Rust dispatches the file fault callback and then calls ``page_mkwrite`` when
the VMA supplies one. A zero, error, or no-page result releases the source
folio.

After successful PTE publication, Rust enters dirty-page processing. This
marks the folio dirty, unlocks it, updates the file time when needed, applies
dirty throttling, and returns ``VM_FAULT_COMPLETED`` if mmap-lock release
occurred.

PTE and PMD completion
----------------------

``finish_fault()`` aligns a large folio to the first PTE that can be mapped.
It falls back to one page when the folio crosses VMA, file-size, or PTE-range
limits. Userfaultfd mappings always use one page.

Rust tries ``do_set_pmd()`` before a PTE table exists. A PMD fallback installs
the preallocated PTE table, or allocates one, and continues with PTE
publication.

Normal publication follows this order:

1. Revalidate the complete PTE range under the PTE lock.
2. Add references for the remaining pages.
3. Publish the complete PTE range and update the MMU cache.
4. Add the file or anonymous MM counter.

Shmem folios use ``MM_SHMEMPAGES``. Other file folios use ``MM_FILEPAGES``.
Private COW folios use ``MM_ANONPAGES``.

Focused KUnit
-------------

``CONFIG_FILE_PAGE_FAULT_KUNIT_TEST`` enables
``lib/tests/test_file_page_fault.c``. Native runs seven cases. Fallback and
C-only configurations run six behavior cases.

The native cases cover:

* File read faults and private COW writes.
* Shared writes and file-data visibility.
* Stable-address SIGBUS recovery.
* Fault-around PTE population.
* PMD completion with a shmem large folio under ``huge=advise``.
* Mapping limits, PTE state, mapcount, LRU, dirty state, and MM accounting.
* All 17 fault-stage failure injections.
* Four concurrent shared-mapping workers.

The PMD case uses ``CONFIG_TRANSPARENT_HUGEPAGE_SHMEM_HUGE_ADVISE`` in the
native focused configuration. A configuration without transparent huge pages
skips the PMD case and still verifies the injected PMD fallback.

Validation
----------

================  ========================================  =======  =======
Configuration     Features                                  SMP1     SMP4
================  ========================================  =======  =======
Native            Rust entries, shmem THP                   7 of 7   7 of 7
Rust fallback     Rust enabled, C entries                   6 cases  6 cases
C-only            ``CONFIG_RUST=n``                         6 cases  6 cases
KASAN             Rust entries, generic KASAN               7 cases  7 cases
Lockdep           PREEMPT_RT, ``PROVE_LOCKING``             7 cases  7 cases
================  ========================================  =======  =======

Every focused run reached the expected reboot. The KASAN runs produced no
KASAN report. The PREEMPT_RT lockdep runs produced no lock-dependency warning.
The production image uses native Rust, disables the focused test, and starts
SMP1 and SMP4 with ``kunit.enable=0``. Both production boots reach the expected
missing-root-filesystem panic.

Native ``rust/kernel.o`` defines each production entry once. Native
``mm/memory.o`` defines neither entry. Fallback and C-only ``mm/memory.o``
define each entry once. Native ``Module.symvers`` keeps the existing exports
and contains no focused-test symbol.

Rustfmt, Clippy, Rustdoc, targeted ``W=1`` compilation, strict checkpatch,
focused Sphinx, and ``git diff --check`` complete the gate.

Risk and reopening conditions
-----------------------------

A wrong shared-VMA decision can expose private memory. A wrong stable-address
or PTE revalidation decision can publish a mapping after its mm becomes
unstable. A wrong reference or counter order can leak a folio, undercount
mapped memory, or unmap a live page.

Reopen this boundary if fault flags, VMA flags, mmap locking, file callbacks,
large-folio mapping, PMD fallback, reverse mapping, MM counters, dirty-page
throttling, or the fallback implementation changes.
