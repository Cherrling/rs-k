.. SPDX-License-Identifier: GPL-2.0

Wave 5 reclaim and swap-release state
=====================================

Scope
-----

This package moves mapping removal, unevictable LRU rescue, and swap-cache
release into native Rust. It is the fifth production package in Stage E of
Wave 5.

The package adds ``CONFIG_RUST_RECLAIM_MIGRATION_WRITEBACK_STATE`` as a Rust
suboption. The option depends on ``CONFIG_RUST`` and ``CONFIG_MMU``, and
defaults to enabled. The original C definitions remain complete when the
option is disabled or Rust is unavailable.

Direct entries
--------------

The package moves these production entries:

* ``remove_mapping()``.
* ``check_move_unevictable_folios()``.
* ``folio_free_swap()``.

Rust also defines
``rust_reclaim_migration_writeback_remove_mapping()`` for the shrinker call
that formerly entered ``__remove_mapping()``. That internal Rust entry owns
the reclaim-specific removal path.

C callers enter the Rust bodies directly when the option is enabled.
Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Swap-cache lock selection versus page-cache inode and xarray locking.
* Expected refcount calculation, refcount freeze, and unfreeze on rollback.
* Dirty-folio rollback after the refcount freeze.
* Workingset shadow creation for eligible swap-cache and file pages.
* Swap-cache deletion versus page-cache deletion.
* Xarray, inode, swap-cluster, and inode-lock release order.
* The ``free_folio`` callback dispatch decision.
* Unevictable batch iteration, LRU isolation, and LRU-vector relocking.
* Evictability and unevictable-flag rescue decisions.
* LRU list removal, flag clearing, reinsertion, and event accounting.
* Swap-cache membership, writeback, and suspended-storage rejection.
* The final ``folio_maybe_swapped()`` release decision.
* Swap-cache deletion and dirty publication on successful release.

Every selected production entry has a Rust function body. The helpers do not
contain a fallback decision, a forwarding call, or a tail call to the old C
entry.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The folio, page, address-space, inode, swap, LRU, and batch layouts.
* Folio flags, refcounts, locks, mapping membership, and LRU membership.
* Xarray, inode-lock, and swap-cluster lock primitives.
* Workingset eviction and filemap removal primitives.
* Swap-table access, swap-cache deletion, and swap device state.
* LRU-vector selection, accounting primitives, and event counters.
* ``free_folio`` callback storage and filesystem callback code.
* The existing ``folio_swapcache_freeable()`` helper used by another swap
  path.
* Export metadata and the complete C fallback.

The helpers validate one contract, read one field, test one flag, acquire or
release one lock, invoke one existing primitive, or dispatch one callback.
They do not choose a production result or forward an entry to C.

State behavior
--------------

``remove_mapping()`` and the shrinker removal entry lock the selected mapping
object, freeze the expected refcount, reject a dirty folio, and then remove the
folio from either the swap cache or page cache. A rejected removal unfreezes
the refcount when required and releases the selected locks.

Page-cache removal drops the xarray lock, conditionally adds the inode to the
inode LRU, drops the inode lock, and then calls the original ``free_folio``
callback. Swap-cache removal deletes the swap-cache entry and releases the
swap-cluster lock.

``check_move_unevictable_folios()`` isolates each eligible batch folio,
relocks the selected LRU vector, rescues an evictable folio from the
unevictable list, republishes LRU membership, and accounts the scanned and
rescued pages.

``folio_free_swap()`` rejects a folio that is not in the swap cache, is under
writeback, or belongs to suspended storage. It also rejects a folio with a
remaining swap reference. On success, it removes the swap-cache reference,
clears swap-cache membership, and marks the folio dirty.

Failure behavior
----------------

A failed refcount freeze, a dirty folio, a non-swap-cache folio, writeback,
suspended storage, or a remaining swap reference returns the original failure
value. Every path releases exactly the locks acquired before the failure.

The focused tests inject refcount, dirty, writeback, and remaining-swap
failures. A real swap area also verifies the successful swap-cache deletion
commit.

Focused tests
-------------

``CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST`` adds the
``reclaim_migration_writeback_state`` suite. Common cases cover successful,
busy, and dirty mapping removal, unevictable rescue, a non-LRU folio, swap
release rejection, successful swap release, and four-worker concurrency.

The successful release case allocates a swap slot with
``folio_alloc_swap()``, verifies swap-cache membership, calls the production
release entry, and verifies that swap-cache membership clears and the dirty
bit is set. A minimal initramfs enables a 64 MiB virtio swap area before it
triggers the suite through debugfs.

Native cases also verify each Rust stage counter, the complete stage inventory,
and the final forced-remaining-reference rollback. SMP4 runs four workers for
128 unevictable-scan rounds each. SMP1 configurations skip only the concurrency
case.

ABI behavior
------------

``check_move_unevictable_folios()`` remains a GPL-only export with
``EXPORT_SYMBOL_GPL``. ``remove_mapping()`` and ``folio_free_swap()`` remain
unexported. The internal shrinker entry and every helper and test selector
remain unexported.

A GPL external module imports ``check_move_unevictable_folios()`` and calls it
with an empty folio batch. The production image runs this probe at SMP4
without a runtime failure. Symbol scans reject accidental exports of the
other production entries and all test selectors.

Validation record
-----------------

Native, fallback, and C-only builds use GCC 16.2.0. KASAN and PREEMPT_RT with
lockdep use Clang and LLD 21.1.8. All Rust builds use Rust 1.97.1. QEMU 11.1.3
runs the focused boots.

The focused results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 8 pass, 1 skip
     - 9 pass
   * - Fallback
     - 7 pass, 1 skip
     - 8 pass
   * - C-only
     - 7 pass, 1 skip
     - 8 pass
   * - KASAN
     - 8 pass, 1 skip
     - 9 pass
   * - PREEMPT_RT with lockdep
     - 8 pass, 1 skip
     - 9 pass

The ten focused boots pass 81 cases with five expected SMP1 concurrency
skips. No case fails. The KASAN logs contain no KASAN report. The PREEMPT_RT
lockdep logs contain no lock dependency complaint or suspicious RCU use. No
focused boot contains a BUG, Oops, RCU stall, or unexpected panic.

Targeted ``W=1`` builds for the changed helper, swap, reclaim, test, and Rust
objects pass in all five configurations. The changed Rust file passes
``rustfmt --check``. Clippy, Rustdoc, focused Sphinx, changed-line
clang-format, the Kconfig symbol scan, and ``git diff --check`` pass. A native
production image with ``CONFIG_SWAP=n`` also builds and passes targeted
``W=1`` checks.

Strict checkpatch reports no errors or warnings. It reports expected checks
for long Rust helper declarations, the original ``BUG_ON`` contracts, and
function-call layout selected by clang-format.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The folio, mapping, swap, LRU, refcount, xarray, or callback layout changes.
* Mapping or swap-cache lock ordering changes.
* Refcount freeze or dirty-check ordering changes.
* Workingset shadow policy or deletion order changes.
* Unevictable LRU accounting or rescue policy changes.
* Swap writeback or suspended-storage policy changes.
* The GPL-only export class of ``check_move_unevictable_folios()`` changes.
* One of the other production entries becomes exported.
* A helper starts forwarding a production entry to C.
* Rust stops defining one of the production entries.
* A fallback or C-only caller starts to use a native state symbol.
