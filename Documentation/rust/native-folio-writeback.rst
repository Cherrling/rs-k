.. SPDX-License-Identifier: GPL-2.0-only

Native folio dirty and writeback state
======================================

Introduction
------------

``CONFIG_RUST_FOLIO_WRITEBACK`` selects native Rust for folio dirty and
writeback state transitions. Rust directly defines these production entries:

* ``rust_folio_mark_dirty_core()``
* ``rust_folio_mark_dirty_lock_core()``
* ``rust_folio_redirty_for_writepage_core()``
* ``__folio_mark_dirty()``
* ``rust_folio_cancel_dirty_core()``
* ``rust_folio_clear_dirty_for_io_core()``
* ``rust_folio_start_writeback_core()``
* ``__folio_end_writeback()``
* ``folio_end_writeback_no_dropbehind()``

Rust owns dirtying branches, reclaim clearing, page-cache dirty tags,
cancellation accounting branches, clear-for-I/O sequencing, redirty handling,
writeback tag transitions, waiters detection, and completion ordering.

The regular-export public entries ``folio_mark_dirty()``,
``folio_mark_dirty_lock()``, ``folio_redirty_for_writepage()``,
``__folio_cancel_dirty()``, ``folio_clear_dirty_for_io()``,
``__folio_start_writeback()``, and ``folio_end_writeback()`` remain C
wrappers. Each wrapper calls a Rust core entry and retains its existing
export class. ``folio_end_writeback_no_dropbehind()`` remains a direct Rust
GPL export.

Retained C boundary
-------------------

C retains these primitives and layouts:

* ``struct folio``, ``struct address_space``, ``struct inode``, and
  ``struct writeback_control`` layouts.
* Folio flag operations, xarray locks, mark operations, and page-cache tag
  storage.
* Filesystem ``dirty_folio`` callbacks and ``filemap_dirty_folio()``.
* Inode, BDI, memory-cgroup, dirty, reclaimable, writeback, written, and
  write-pending accounting.
* Tracepoints, task I/O accounting, architecture ``make_folio_accessible``,
  reclaim rotation, writeback wakeups, and dropbehind cleanup.
* Public regular-export wrappers and the complete C fallback.

Dirtying
--------

``rust_folio_mark_dirty_core()`` obtains the folio mapping. A mapped folio
clears a stale reclaim mark and calls its filesystem ``dirty_folio`` callback.
An unmapped folio takes the original no-op dirty path.

``__folio_mark_dirty()`` checks the swap-cache and shmem invariants. Rust then
locks the mapping xarray, rechecks that the folio is still mapped, emits the
up-to-date warning condition, accounts the dirty pages, and publishes the
page-cache dirty tag.

``rust_folio_mark_dirty_lock_core()`` locks, dirties, and unlocks the folio.
``rust_folio_redirty_for_writepage_core()`` increments skipped writeback pages,
uses the filemap dirty callback, and reverses the original dirty generation
accounting when the mapping supports writeback.

Cancellation and clear for I/O
------------------------------

``rust_folio_cancel_dirty_core()`` selects the writeback-aware or direct dirty
bit clear. The writeback-aware path holds the matching inode writeback
association while Rust clears the dirty bit and deaccounts the folio.

``rust_folio_clear_dirty_for_io_core()`` requires a locked folio. For a
writeback-capable mapping, Rust first invokes ``folio_mkclean()`` and re-dirties
the folio when a dirty page-table mapping was found. Rust then holds the inode
writeback association, clears the dirty bit, performs the dirty and write-pending
deaccounting, and returns the prior dirty state. Other mappings take the direct
dirty clear path.

Writeback start and completion
------------------------------

``rust_folio_start_writeback_core()`` verifies the locked and not-under-
writeback invariant. For a mapping that uses writeback tags, Rust holds the
xarray lock while it sets the folio writeback bit, records the existing
writeback-list state, publishes the writeback tag, accounts the inode and BDI
state, clears a stale dirty tag when needed, and clears the-to-write tag unless
``keep_write`` is set. Other mappings set only the folio writeback bit.

Rust then accounts writeback and write-pending pages and applies the
architecture folio-accessibility transition.

``__folio_end_writeback()`` holds the xarray lock when writeback tags apply. It
toggles the folio writeback bit, records whether tasks are waiting, clears the
writeback tag, updates inode and BDI completion state, and updates folio
writeback and written accounting.

``folio_end_writeback_no_dropbehind()`` also applies the reclaim rotation,
wakes writeback waiters when the flag transition reports them, and performs
reclaim writeback accounting. The public ``folio_end_writeback()`` wrapper
retains the folio reference and dropbehind cleanup around this entry.

Focused KUnit
-------------

``CONFIG_FOLIO_WRITEBACK_KUNIT_TEST`` adds nine cases:

* Dirty, no-mapping, clear-for-I/O, and writeback-tag branch selection.
* Dirty lifecycle, repeat dirtying, dirty tag publication, and cancellation.
* Truncation-race injection that verifies dirty accounting and tag publication
  are skipped after the folio mapping disappears.
* Locking dirty helper behavior and the unmapped no-op dirty path.
* Redirty accounting for skipped writeback pages.
* Sixty-four full start and completion cycles, including both
  ``keep_write`` tag decisions.
* Public completion and dropbehind wrapper behavior.
* A real waiter blocked on writeback and released by completion.
* Four concurrent dirty writers while the test holds the folio lock against
  truncation.

The tests install a local address-space operation that forwards dirtying to
``filemap_dirty_folio()``. This exercises tagged page-cache state while using
an otherwise real shmem inode and mapping.

Validation
----------

====================  ==========================  =============  =============
Configuration         Features                    SMP4           SMP1
====================  ==========================  =============  =============
Native                PREEMPT_RT, Rust folio      9 of 9         9 of 9
C fallback            Rust enabled, folio C       9 of 9         9 of 9
C-only                ``CONFIG_RUST=n``           9 of 9         9 of 9
Lockdep               PROVE_LOCKING               9 of 9         9 of 9
KASAN                 Generic inline KASAN        9 of 9         9 of 9
====================  ==========================  =============  =============

Adjacent ``filemap_page_cache`` and ``page_folio_release`` suites pass all 14
cases on SMP1 and SMP4. These suites exercise page-cache insertion, lookup,
removal, folio references, and release paths that share the dirty and
writeback transitions.

Symbol ownership checks show that the native objects omit the migrated C
definitions, and that the complete C definitions return in fallback and
C-only builds. External-module ABI probes can reference all seven ordinary
public exports and the one GPL completion export. The same probes reject
every internal Rust core and internal completion symbol.

Rustfmt, production Clippy, Rustdoc, focused Sphinx generation, focused
``W=1``, clang-format, and ``git diff --check`` pass. Strict checkpatch passes
when its ``AVOID_BUG`` warning is ignored for the helper that preserves the
original ``VM_BUG_ON_FOLIO()`` behavior.

Risk and reopening conditions
-----------------------------

A missed dirty tag can hide modified data from writeback. A wrong cancellation
accounting branch can leak or over-count dirty pages. A missed reclaim clear
can postpone reclaim. A wrong writeback tag transition can strand completion
or synchronization waiters. A missed waiter wakeup can hang the caller that
waits for a folio.

Reopen this boundary if folio flags, page-cache tags, xarray locking,
``dirty_folio`` protocol, inode or BDI accounting, writeback tags, reclaim
state, architecture accessibility, writeback waiters, or dropbehind cleanup
changes.
