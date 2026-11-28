.. SPDX-License-Identifier: GPL-2.0-only

Native page-cache insertion, lookup, and removal
================================================

Introduction
------------

``CONFIG_RUST_FILEMAP_PAGE_CACHE`` selects native Rust for page-cache
insertion, lookup, and removal policy. The option builds on the native Rust
page allocation and release boundaries.

Rust defines five production symbols:

* ``__filemap_add_folio()``
* ``filemap_add_folio()``
* ``__filemap_remove_folio()``
* ``filemap_remove_folio()``
* ``__filemap_get_folio_mpol()``

``filemap_add_folio()`` is GPL-only.
``__filemap_get_folio_mpol()`` is an ordinary export. The other three entries
remain non-exported.

Ownership boundary
------------------

Rust owns these decisions:

* Insertion validation order for folio lock, swapbacked, mapping order, and
  index alignment.
* Page-cache reference addition and rollback after a failed insertion.
* Conflict handling between duplicate folios and shadow entries.
* Memory-cgroup charging, kernel-file accounting context, and charge rollback.
* Active-folio diagnostics, refault accounting, and LRU placement.
* Lookup retry, truncation detection, folio locking, and ``FGP`` flag policy.
* Creation order, alignment, nonblocking fallback, allocation flags, and
  ``EEXIST`` retry.
* Removal lock order, unaccounting, xarray deletion, inode LRU insertion, free
  callback, and page-cache reference release.

C retains these primitives:

* Address-space, folio, xarray, LRU, and writeback layouts.
* Xarray conflict traversal, split, store, retry, and memory reservation.
* Address-space, inode, and xarray locks.
* Memory-cgroup charging and NUMA-aware folio allocation.
* Filesystem ``free_folio`` callbacks.
* Page-cache statistics, workingset accounting, and tracepoints.

The helper ABI is in ``include/linux/filemap-page-cache-rust.h``. The helpers
perform layout, locking, xarray, allocation, accounting, and trace operations.
They do not define a production page-cache entry.

Insertion and lookup
--------------------

``filemap_add_folio()`` charges a kernel-file folio with the root memory cgroup
context, locks the folio, and calls the insertion core. Insertion failure
uncharges and unlocks the folio before returning the original error.

``__filemap_add_folio()`` validates the mapping and folio state, adds the
page-cache reference, and records the mapping and index. It then stores the
folio through the xarray primitive. The primitive accounts the inserted pages
while the xarray lock is held. Failure clears the mapping and restores the
reference and page counts.

``__filemap_get_folio_mpol()`` separates lookup from creation. Existing folios
retry after truncation, honor nonblocking locking, apply access and write
flags, and wait for stability. Missing folios use the creation policy when
``FGP_CREAT`` is set. Creation clamps and aligns the folio order, adjusts the
allocation flags, retries smaller orders, and converts a nonblocking allocation
failure to ``EAGAIN``.

Removal
-------

``__filemap_remove_folio()`` owns the caller-locked unaccounting and deletion
sequence. ``filemap_remove_folio()`` acquires the inode and xarray locks,
removes the folio, updates the shrinkable inode LRU, and releases the locks in
the original order.

After removal, Rust invokes the filesystem free callback and drops one
page-cache reference for each folio page. The caller keeps its folio reference.

Focused KUnit
-------------

``CONFIG_FILEMAP_PAGE_CACHE_KUNIT_TEST`` enables
``lib/tests/filemap_page_cache_kunit.c``. Native Rust runs 14 cases.
Fallback and C-only configurations run 12 cases. They cover:

* Injected insertion rejection after mapping and reference setup.
* Injected high-level failure with charge and lock rollback.
* Order-0 insertion, lookup, and removal.
* Direct insertion through ``__filemap_add_folio()``.
* Duplicate insertion and reference rollback.
* Missing-entry lookup.
* Create lookup, accessed state, and locked return.
* Nonblocking lock conflict.
* ``FGP_FOR_MMAP`` unlock policy.
* Order alignment fallback.
* Large folio insertion and mapping-page accounting.
* Dropbehind clearing.
* Four concurrent workers performing insertion, lookup, and removal.

Validation
----------

These configurations passed SMP1 and SMP4:

* Native Rust with 14 of 14 cases.
* Rust fallback with 12 of 12 cases.
* C-only with 12 of 12 cases.
* KASAN with lockdep and 14 of 14 cases.
* PREEMPT_RT with lockdep and ``PROVE_LOCKING`` with 14 of 14 cases.
* DEBUG_VFS with PREEMPT_RT and 14 of 14 cases.

Native ``rust/kernel.o`` defines all five production entries. Fallback and
C-only ``mm/filemap.o`` retain all five definitions. Native
``Module.symvers`` contains one ordinary export and one GPL-only export. The
three non-exported entries are absent.

External GPL and non-GPL modules linked the exports that match their license.
Modpost rejected a non-GPL module that used the GPL-only export. Both license
classes rejected the three non-exported entries. Reverse disassembly shows
Rust implementations for all five entries.

Rustfmt, Clippy, Rustdoc, focused Sphinx, and ``git diff --check`` pass.
Strict checkpatch reports the new-file path warning and the retained
``BUG_ON()`` and ``BUG()`` validation primitives.

Risk and reopening conditions
-----------------------------

A wrong page-cache reference transition can free a folio still present in a
mapping. A wrong charge rollback can leak memory-cgroup state. A wrong xarray
retry can hide a duplicate folio or retain a stale shadow entry. A wrong lock
or removal order can deadlock against reclaim, truncation, or writeback.

Reopen this boundary if page-cache reference ownership, xarray insertion or
split semantics, mapping accounting, LRU placement, memory-cgroup charging,
lookup flags, truncation retry, removal lock order, or filesystem free
callbacks change.
