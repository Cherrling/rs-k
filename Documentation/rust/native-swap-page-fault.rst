.. SPDX-License-Identifier: GPL-2.0

Native swap and migration page faults
=====================================

Introduction
------------

``CONFIG_RUST_SWAP_PAGE_FAULT`` selects native Rust for swap and migration
page faults. The option builds on the Rust page-fault core, reverse-map,
anonymous-fault, and file-fault boundaries.

Rust directly defines the production ``do_swap_page()`` entry.

Ownership boundary
------------------

Rust owns these decisions:

* Swap-entry classification for swap, migration, device, poison, marker, and
  invalid entries.
* Device-entry wait, retry, migration, and device-exclusive removal.
* Swap-device reference acquisition and release.
* Swap-cache lookup and synchronous or readahead swapin selection.
* Folio locking, PTE revalidation, entry matching, and uptodate checks.
* Hardware-poison, KSM-copy, and throttling transitions.
* Large-folio layout validation and partial-mapping rejection.
* Exclusive, stable-write, soft-dirty, userfaultfd, and RWP policy.
* Reverse-map, folio-reference, MM-counter, and PTE publication order.
* Swapcache removal and conditional swap release.
* Write-fault COW fallback and every rollback path.

C retains these primitives:

* Fault, VMA, swap-entry, swap-device, folio, page, and page-table layouts.
* VMA, mmap, folio, page, and page-table locks.
* Swap-cache lookup, swap I/O, readahead, and stable-write policy.
* KSM copy, hardware-poison checks, and dirty-page throttling.
* PTE encoding, installation, TLB maintenance, and architecture hooks.
* Reverse mapping, LRU insertion, MM counters, and swap accounting.
* The complete fallback implementation.

The helper ABI is in ``include/linux/swap-page-fault-rust.h``. Rust defines
the production state machine. Helpers perform layout access, locking, swap
I/O, page-table, reverse-map, architecture, and accounting operations.

Entry lifecycle
---------------

The caller enters ``do_swap_page()`` with the VMA or mmap lock and the original
mapped PTE. Rust first unmaps the PTE and checks that the current entry still
matches the original entry. A changed entry returns without acquiring another
resource.

Rust then classifies the softleaf entry:

* Migration entries wait for migration and return.
* Device-exclusive entries remove the device mapping and return.
* Device-private entries retry under the VMA lock or migrate the page.
* Hardware-poison entries return ``VM_FAULT_HWPOISON``.
* Marker entries dispatch through the marker handler.
* Invalid entries report a bad PTE and return ``VM_FAULT_SIGBUS``.

A swap entry acquires a swap-device reference before any cache lookup. Every
return path releases that reference.

Swap-cache and readahead path
-----------------------------

Rust looks up the swap cache. A cache hit updates swap readahead state. A cache
miss selects a synchronous swapin or readahead swapin. A successful swapin
adds ``VM_FAULT_MAJOR`` and updates the major-fault statistics.

An invalid swapin result reacquires the PTE lock and checks whether a
concurrent fault changed the entry. An unchanged entry returns
``VM_FAULT_OOM``. The failed swapin owns no folio reference.

The returned folio is referenced and unlocked. Rust records the swapcache
folio, locks the folio, and handles retry without retaining an extra lock.

Validation and copy transitions
-------------------------------

After folio locking, Rust checks the swap entry against the folio. A mismatch
returns the current fault result and releases the folio normally. A poisoned
page returns ``VM_FAULT_HWPOISON``.

The KSM copy helper can return the original swapcache folio, a new anonymous
copy, an allocation failure, or a hardware-poison error. Rust releases the
original locked swapcache on both error paths.

Dirty throttling can release the mmap lock. Rust reacquires the PTE lock and
checks the original entry again. A changed PTE returns without publication.
The folio must be uptodate before mapping.

Large-folio mapping
-------------------

For a large folio in the swap cache, Rust computes the aligned folio range.
The range must fit within the VMA and PMD boundary. Every PTE in the range must
contain the matching consecutive swap entry.

A successful check advances the mapped PTE pointer and the original PTE to the
first page in the range. The complete folio range is then published as one
mapping.

If a non-anonymous large swapcache folio cannot map its complete range, Rust
removes the stale swapcache state and returns without partial publication.

Exclusive and write policy
--------------------------

Rust obtains the swap exclusivity bit under the PTE lock. An exclusive entry
checks the page mapcount and waits for writeback when the swap device requires
stable writes.

A KSM copy is always exclusive. A normal exclusive writable mapping can use a
writable PTE and becomes dirty on a write fault. Soft-dirty and userfaultfd
write protection suppress that write upgrade.

An RWP-restored PTE remains ``PAGE_NONE``. The next access must fault through
the RWP handler instead of COW.

A non-exclusive write fault publishes a read-only anonymous PTE and then calls
the dirty-page handler. The normal COW state machine owns the final writable
mapping.

Publication and release
-----------------------

Rust restores architecture swap metadata while the original swap entry is
still available. The publication order is:

1. Update the ``MM_ANONPAGES`` and ``MM_SWAPENTS`` counters.
2. Construct the PTE and apply soft-dirty, userfaultfd, RWP, write, and dirty
   policy.
3. Add references for the remaining pages in the mapped range.
4. Add anonymous reverse mapping and the required exclusive flag.
5. Drop the swap-cache reference.
6. Install the complete PTE range and execute architecture swap hooks.
7. Remove the swap entry when the synchronous, full, locked, mlocked, or
   exclusive-write policy permits it.
8. Unlock the folio and original swapcache folio.

A KSM copy adds a new anonymous reverse mapping and LRU state. The original
swapcache folio stays locked until the swap-cache reference is dropped.

Every failure before publication releases the PTE lock, folio lock, folio
references, swapcache references, and swap-device reference in the same order
as the C fallback.

Focused KUnit
-------------

``CONFIG_SWAP_PAGE_FAULT_KUNIT_TEST`` enables
``lib/tests/test_swap_page_fault.c``. Native runs 13 cases. Fallback and
C-only run the two behavior cases that do not need synthetic swapin state.

The Native cases cover:

* Guard, poison-marker, and hardware-poison entries.
* Missing swap devices with the original swap PTE preserved.
* Complete swap-cache hits and swapin-miss major faults.
* Read write-back, non-exclusive COW, and exclusive write upgrades.
* Order-1 large-folio publication and large-layout fallback.
* Swapcache, folio, hardware-poison, KSM, throttling, revalidation,
  uptodate, layout, exclusive, rmap, install, COW, and free-swap failures.
* Four concurrent fault workers on one swap PTE.

The tests verify the PTE value, writability, dirtiness, folio identity,
mapcount, anonymous state, ``MM_ANONPAGES``, and ``MM_SWAPENTS``. User copies
verify that data is visible after the write fault.

Validation
----------

* Native: 12 of 13 cases pass on SMP1 and SMP4.
* Rust fallback: 2 of 13 cases pass on SMP1 and SMP4.
* C-only: 2 of 13 cases pass on SMP1 and SMP4.
* KASAN: 12 of 13 cases pass on SMP1 and SMP4.
* Lockdep: 12 of 13 cases pass on SMP1 and SMP4.

One hardware-poison case skips because ``CONFIG_MEMORY_FAILURE`` is disabled.
All other cases pass. The KASAN runs produce no KASAN report. The PREEMPT_RT
lockdep runs produce no lock-dependency warning.

The production image uses native Rust, disables the focused test, and starts
SMP1 and SMP4 with ``kunit.enable=0``. Both production boots reach the expected
missing-root-filesystem panic.

Native ``rust/kernel.o`` defines ``do_swap_page()`` once, and native
``mm/memory.o`` leaves it undefined. Fallback and C-only ``mm/memory.o``
define it once. Native ``Module.symvers`` contains no focused-test symbol.
The Native object contains relocation references for swap-cache lookup,
synchronous swapin, readahead, folio locking, KSM copy, anonymous reverse
mapping, PTE installation, and COW.

Risk and reopening conditions
-----------------------------

A wrong swap-entry or exclusivity decision can expose private memory or map a
writable PTE for a shared page. A wrong PTE revalidation can map a stale
entry. A wrong reference or counter order can leak a folio, lose a swap
accounting event, or retain a page-table lock.

Reopen this boundary if swap-entry encoding, swap-cache ownership,
large-folio swapin, stable-write policy, KSM copies, userfaultfd or RWP
semantics, reverse mapping, MM counters, architecture swap hooks, or the
complete fallback changes.
