.. SPDX-License-Identifier: GPL-2.0

Native write-protect and copy-on-write faults
=============================================

Introduction
------------

``CONFIG_RUST_WRITE_PROTECT_FAULT`` selects native Rust for present
write-protected page faults. The option builds on the Rust page-fault,
reverse-map, anonymous-fault, file-fault, and swap-fault boundaries.

Rust directly defines the production ``do_wp_page()`` entry.

Ownership boundary
------------------

Rust owns these decisions:

* Userfaultfd write-protect delivery and asynchronous bit clearing.
* Deferred userfaultfd TLB flush selection.
* Shared and private mapping dispatch.
* Shared PFN and page callbacks, completion, dirtying, and release.
* Private anonymous folio reuse and exclusive state.
* ``FAULT_FLAG_UNSHARE`` handling.
* COW reference acquisition, anon-vma preparation, allocation, and copy.
* COW mmu-notifier lifecycle and PTE revalidation.
* MM-counter, reverse-map, LRU, PTE, and TLB publication order.
* New-page rollback and old-page release on every failure path.

C retains these primitives:

* Fault, VMA, page, folio, page-table, and mmu-notifier layouts.
* VMA, mmap, page, folio, and page-table locks.
* Page allocation, user copy, KSM copy, and dirty-page throttling.
* Userfaultfd, filesystem, PFN, and page-mkwrite callback bodies.
* Reverse mapping, LRU insertion, MM counters, and PTE construction.
* TLB maintenance and architecture MMU hooks.
* The complete fallback implementation.

The helper ABI is in ``include/linux/write-protect-fault-rust.h``. Rust
defines the production state machine. Helpers perform layout access, locking,
callbacks, page-table, reverse-map, accounting, and architecture operations.

Entry lifecycle
---------------

The caller enters ``do_wp_page()`` with the VMA or mmap lock and the original
mapped page-table lock. Rust consumes the page-table lock on every return
path.

For a write fault, Rust first checks the userfaultfd PTE bit. A synchronous
userfaultfd releases the PTE lock and enters the userfaultfd wait path. An
asynchronous userfaultfd clears the PTE bit and continues.

Rust then flushes a deferred userfaultfd TLB entry when required. This flush
must happen before COW reads or replaces the old mapping.

Shared mappings
---------------

Rust resolves the normal page after userfaultfd processing. A shared
``VM_PFNMAP``, ``VM_MIXEDMAP``, or FS DAX page enters the PFN transition.
Rust calls ``pfn_mkwrite()`` when the VMA supplies it. Otherwise, Rust reuses
the mapping.

A shared normal page holds an extra folio reference for the transition. Rust
calls ``page_mkwrite()`` when the VMA supplies it. A successful callback
releases the PTE lock, revalidates the PTE, and marks the PTE writable.

Rust then dirties the shared folio, updates file time when required, applies
dirty throttling, and releases the extra reference. A failure before the
dirty transition releases the same reference and folio lock.

Private reuse
-------------

Rust reuses a private anonymous folio when the page is already exclusive.
Rust can also reuse the folio when exclusive-state reconstruction succeeds.
The reuse path marks the PTE writable and dirty.

An unshare fault on an exclusive page returns without changing the PTE. This
keeps the read-only PTE required by the unshare contract.

Private COW
-----------

A non-reusable private mapping takes one extra folio reference and releases
the PTE lock. Rust prepares the anon-vma, allocates the destination folio, and
copies user data. A copy-machine-check error returns ``VM_FAULT_HWPOISON``.
Other copy failures return for a later retry.

Rust starts one mmu-notifier range, then reacquires the PTE lock. A changed
PTE returns without publication. An unchanged PTE completes this order:

1. Update the file-to-anonymous or zero-page MM counters.
2. Flush the old CPU cache mapping.
3. Construct the replacement PTE.
4. Clear and flush the old PTE.
5. Add new anonymous reverse mapping and LRU state.
6. Install the replacement PTE and update the MMU cache.
7. Remove the old reverse mapping.
8. Release the old mapping and copy references.

The old PTE remains untouched until every reversible preparation step
completes. Rust owns the publication point and every following reference
drop.

Failure boundaries
------------------

Every failure before publication returns to the original PTE. Rust unlocks
the PTE and releases the new folio, pre-copy folio reference, and callback
references as applicable.

The ``CowRmap`` failure boundary occurs after MM accounting. Its rollback
restores the anonymous or file counter and the original PTE remains present.
This prevents a failed COW from changing the mm RSS state.

The ``CowInstall`` and ``CowRelease`` stages are observation points. A fault
that reaches these stages has already committed the new mapping. An injected
failure at these points would violate the completed-fault contract.

``PfnFinish`` and ``SharedDirty`` are also observation points. Their callbacks
have already changed lock or dirty state when these stages become visible.

Focused KUnit
-------------

``CONFIG_WRITE_PROTECT_FAULT_KUNIT_TEST`` enables
``lib/tests/test_write_protect_fault.c``. Native runs nine cases. Fallback and
C-only configurations run seven behavior cases.

The native cases cover:

* Private anonymous reuse, reuse failure, and reuse-check COW.
* Exclusive unshare and real fork with parent-child data isolation.
* File-backed private COW and counter preservation.
* Shared page callbacks, dirtying, reuse, and callback failures.
* Shared PFN callback and no-callback reuse transitions.
* Synchronous and asynchronous userfaultfd write protection.
* Userfaultfd clear, deferred TLB flush failure, and safe recovery.
* COW preparation, allocation, copy, notifier, relock, accounting, and
  reverse-map failure injection.
* Four concurrent writers that force one COW transition.

Tests verify PTE presence, write, dirty, userfaultfd, PFN identity, folio
identity, anonymous state, LRU state, mapcount, MM counters, callback counts,
and user-visible data.

Validation
----------

================  ========================================  =======  =======
Configuration     Features                                  SMP1     SMP4
================  ========================================  =======  =======
Native            Rust entry, focused failures              9 of 9   9 of 9
Rust fallback     Rust enabled, C entry                     7 cases  7 cases
C-only            ``CONFIG_RUST=n``                         7 cases  7 cases
KASAN             Rust entry, generic KASAN                 9 cases  9 cases
Lockdep           PREEMPT_RT, ``PROVE_LOCKING``             9 cases  9 cases
================  ========================================  =======  =======

Every focused run reached the expected reboot. KASAN produced no report.
The PREEMPT_RT lockdep runs produced no lock-dependency warning. Native swap
page-fault regression passed 12 cases with one expected hardware-poison skip.

The production image uses native Rust, disables the focused test, and starts
SMP1 and SMP4 with ``kunit.enable=0``. Both production boots reach the
expected missing-root-filesystem panic.

Native ``rust/kernel.o`` defines ``do_wp_page()`` once, and native
``mm/memory.o`` leaves it undefined. Fallback and C-only ``mm/memory.o``
define it once. Native ``Module.symvers`` contains no focused-test symbol.

Rustfmt, Clippy, Rustdoc, targeted ``W=1`` compilation, strict checkpatch,
focused Sphinx, and ``git diff --check`` complete the gate.

Risk and reopening conditions
-----------------------------

A wrong exclusivity decision can expose private memory. A wrong unshare
decision can make a writable PTE visible to a read-only pin. A wrong
userfaultfd decision can bypass notification or retain a stale TLB entry.

A wrong PTE or reverse-map order can let another task reuse the old page
before all readers stop using it. A wrong counter rollback can corrupt mm RSS
accounting.

Reopen this boundary if fault flags, VMA flags, userfaultfd behavior, PFN and
page callbacks, COW accounting, mmu-notifier ordering, reverse mapping, MM
counters, TLB maintenance, or the complete fallback changes.
