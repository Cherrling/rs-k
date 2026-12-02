.. SPDX-License-Identifier: GPL-2.0-only

Native anonymous page-fault preparation and publication
=======================================================

Introduction
------------

``CONFIG_RUST_ANON_PAGE_FAULT`` selects native Rust for anonymous missing
page faults. The option builds on the Rust page-fault core and native reverse
map boundaries.

Rust defines two production entries:

* ``__vmf_anon_prepare()``
* ``do_anonymous_page()``

Ownership boundary
------------------

Rust owns these decisions:

* Anonymous VMA preparation and mmap-lock retry policy.
* Anonymous-fault anon_vma preparation and OOM recovery.
* Shared-VMA rejection.
* Page-table allocation order.
* Read-only zero-page selection.
* Anonymous folio allocation, retry, and OOM recovery.
* Faulting-address alignment for a folio.
* PTE lock, range revalidation, and TLB update selection.
* Stable-address rejection.
* Userfaultfd missing-fault dispatch.
* Folio reference, reverse-map, LRU, PTE, and accounting publication order.
* Folio and page-table release after every failure.

C retains these primitives:

* Fault, VMA, anon_vma, folio, page, and page-table layouts.
* VMA, mmap, anon_vma, and page-table locks.
* Anonymous VMA preparation and folio allocation.
* Transparent-hugepage order selection and memory-cgroup charging.
* Zero-page and PTE construction.
* Reverse-map and LRU operations.
* Page-table installation and TLB maintenance.
* MM counters, multi-size-THP statistics, diagnostics, and userfaultfd
  callbacks.
* The complete fallback implementation.

The helper ABI is in ``include/linux/anon-page-fault-rust.h``. The helpers
perform layout access, allocation, locking, page-table, reverse-map, and
accounting operations. Rust defines the two production entries and their
state transitions.

Preparation
-----------

An existing anon_vma bypasses preparation. A missing anon_vma requires the
original VMA or mmap lock. If only the VMA lock is held, Rust tries the mmap
read lock. A failed acquisition returns ``VM_FAULT_RETRY``. Anonymous VMA
preparation failure returns ``VM_FAULT_OOM``.

Unknown fault injections preserve the lock contract. A failure under the
VMA lock returns ``VM_FAULT_RETRY``. The same failure under the mmap lock
returns ``VM_FAULT_OOM`` because no per-VMA lock can be ended by the retry
path.

Read-only zero-page path
------------------------

A private read fault can use the system zero page when the mm does not forbid
the zero page. Rust allocates the page table, locks the PTE, and revalidates
the original entry. A changed entry updates the TLB and returns success.

The stable-address check runs while the PTE is locked. A missing userfaultfd
event unmaps and unlocks the PTE before the callback. The normal path installs
the zero-page PTE, updates the MMU cache, and releases the PTE lock.

Private anonymous folio path
----------------------------

A write fault prepares the anon_vma, allocates an anonymous folio, and
aligns the fault address to the folio size. A retry allocation returns
success so the fault can retry. A null allocation returns ``VM_FAULT_OOM``.

Rust marks the folio uptodate and locks the aligned PTE. PTE-range
revalidation and the stable-address check run before any publication.
A missing userfaultfd event unmaps the PTE, drops the folio reference, and
dispatches the callback.

Normal publication follows this order:

1. Add the references for the remaining pages.
2. Publish the new anonymous reverse mapping.
3. Add the folio to the VMA-appropriate LRU list.
4. Install the complete PTE range and update the MMU cache.
5. Update the anonymous-page counter and multi-size-THP statistic.

Every failure after PTE locking drops the folio reference and releases the
PTE. A failed PTE acquisition also drops the folio reference.

Focused KUnit
-------------

``CONFIG_ANON_PAGE_FAULT_KUNIT_TEST`` enables
``lib/tests/test_anon_page_fault.c``. The native configuration runs six
cases. Fallback and C-only configurations run four cases.

The cases cover:

* Private read-only zero-page faults.
* Private write faults and repeated faults.
* Shared mappings without VM operations, including SIGBUS delivery.
* THP suppression with ``MADV_NOHUGEPAGE``.
* Preparation, page-table, zero-page, allocation, mapping, and publication
  failure injection.
* Stable-address SIGBUS recovery.
* Userfaultfd missing-fault dispatch.
* PTE, anonymous mapcount, LRU, and MM anonymous-page accounting.
* Four concurrent workers.

Validation
----------

================  ==============================  =======  =======
Configuration     Features                        SMP1     SMP4
================  ==============================  =======  =======
Native            Rust entries                    6 of 6   6 of 6
Rust fallback     Rust enabled, C entries         4 of 4   4 of 4
C-only            ``CONFIG_RUST=n``               4 of 4   4 of 4
KASAN             Rust entries, generic KASAN     6 of 6   6 of 6
Lockdep           PREEMPT_RT, ``PROVE_LOCKING``   6 of 6   6 of 6
================  ==============================  =======  =======

Every focused run reached the expected reboot. The KASAN runs produced no
KASAN report. The lockdep run with PREEMPT_RT produced no lock-dependency
warning. The production image uses native Rust, disables the focused test,
and starts SMP1 and SMP4 with ``kunit.enable=0``. Both production boots reach
the expected missing-root-filesystem panic.

Native ``rust/kernel.o`` defines each production entry once. Native
``mm/memory.o`` defines neither entry. Fallback and C-only ``mm/memory.o``
define each entry once. Native ``Module.symvers`` keeps the existing exports
and contains no focused-test symbol.

Rustfmt, Clippy, Rustdoc, targeted ``W=1`` compilation, strict checkpatch, and
``git diff --check`` complete the gate.

Risk and reopening conditions
-----------------------------

A wrong shared-VMA decision can expose shared memory or return success for an
unsupported mapping. A wrong PTE revalidation order can overwrite a concurrent
mapping. A wrong publication order can expose a PTE before its reverse map or
LRU state is valid. A wrong failure path can leak a folio, leave a PTE lock
held, or misaccount anonymous memory.

Reopen this boundary if fault flags, VMA flags, mmap locking, page-table
locking, transparent huge pages, reverse mapping, LRU insertion, MM counters,
userfaultfd delivery, or the fallback implementation changes.
