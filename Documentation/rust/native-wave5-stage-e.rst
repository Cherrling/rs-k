.. SPDX-License-Identifier: GPL-2.0

Wave 5 stage E checkpoint
=========================

Scope
-----

Stage E establishes native Rust ownership for address-space flags, VMA
construction and flags, buddy allocation wrappers, folio page-cache
classification, reclaim and swap release, slab object release, and built-in
dentry and inode-lock state.

The roadmap baseline is
``da37dc518535144d3533231bd1beca8b874f7872``. Stage E starts after the Stage D
checkpoint and contains seven production packages.

Each package defines its selected production entries directly in Rust. Each
package keeps complete C fallback and C-only behavior.

Package record
--------------

.. list-table::
   :header-rows: 1
   :widths: 10 60 25

   * - Order
     - Package
     - Commit
   * - E1
     - ``mm-lifetime-state-ownership``
     - ``5b2ce3748233``
   * - E2
     - ``vma-maple-tree-state``
     - ``82b1c39f90e8``
   * - E3
     - ``buddy-zone-allocator-state``
     - ``53bb2a93afa1``
   * - E4
     - ``folio-page-cache-state``
     - ``ed0351b11e33``
   * - E5
     - ``reclaim-migration-writeback-state``
     - ``85f29cef2070``
   * - E6
     - ``slab-object-layout-state``
     - ``4f05e7da182e``
   * - E7
     - ``dentry-inode-lock-state``
     - ``82e0074c4125``

The stage adds 39 direct Rust production definitions. Rust now owns these
production decisions:

* Address-space flag observation, atomic exchange, set and clear publication,
  complete bitmap clearing, and the complete-word size check.
* VMA zeroing, field and lock construction, write-lock admission, typed flag
  transitions, one-shot publication, and soft-dirty diagnostic order.
* High-memory filtering, zeroed-page policy, NUMA selection, allocation
  conversion, exact-page rounding, and allocation rollback.
* Slab, swap-cache, tagged-mapping, host-inode, large-folio, PMD-order, and
  maximum-size page-cache classification.
* Mapping lock selection, refcount freeze and rollback, dirty rollback,
  workingset shadow creation, callback dispatch, unevictable rescue, and
  swap-cache release.
* Slab availability, sensitive clearing and release, no-lock release,
  per-CPU sheaf admission, detached-freelist selection, bulk partition, and
  caller propagation.
* Built-in dentry inode access, read-once RCU access, dentry type
  classification, exclusive inode lock, unlock, trylock, and lock-held
  inspection.

C retains task, mm, VMA, maple-tree, folio, page, swap, LRU, slab, dentry,
and inode layouts. C also retains architecture bit operations, atomics,
page-table and TLB operations, locks and RCU primitives, allocator backends,
sanitizer and accounting hooks, filesystem callbacks, and complete fallback
implementations.

Integrated runtime gate
-----------------------

The final ten-boot matrix used one initramfs for each configuration and CPU
count. The initramfs triggered all seven Stage E suites through debugfs. It
also configured a 64 MiB virtio swap device before the reclaim suite, so the
successful swap-cache deletion path ran.

Every configuration used 4 GiB of guest memory. Native, fallback, C-only,
KASAN, and PREEMPT_RT with lockdep each ran at SMP1 and SMP4.

.. list-table::
   :header-rows: 1
   :widths: 30 35 35

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 49 pass, 8 skip
     - 57 of 57
   * - Fallback
     - 38 pass, 8 skip
     - 46 of 46
   * - C-only
     - 38 pass, 8 skip
     - 46 of 46
   * - KASAN
     - 49 pass, 8 skip
     - 57 of 57
   * - Lockdep
     - 49 pass, 8 skip
     - 57 of 57

The ten boots executed 526 selected cases. The matrix passed 486 cases and
skipped 40 expected SMP1 concurrency cases. No case failed.

The SMP4 suite results are:

.. list-table::
   :header-rows: 1
   :widths: 55 25 25

   * - Suite
     - Native, KASAN, Lockdep
     - Fallback, C-only
   * - ``mm_lifetime_state``
     - 8 of 8
     - 6 of 6
   * - ``vma_state``
     - 9 of 9
     - 7 of 7
   * - ``buddy_zone_allocator_state``
     - 9 of 9
     - 6 of 6
   * - ``folio_page_cache_state``
     - 8 of 8
     - 7 of 7
   * - ``slab_object_layout_state``
     - 10 of 10
     - 9 of 9
   * - ``dentry_inode_lock_state``
     - 4 of 4
     - 3 of 3
   * - ``reclaim_migration_writeback_state``
     - 9 of 9
     - 8 of 8

The expected SMP1 misses cover the concurrent mm flag, VMA flag, buddy
allocation, folio classification, slab release, dentry and inode lock, and
reclaim scan cases. Fallback and C-only expose fewer cases because Native
only state and failure-injection cases are not built.

Diagnostic matrix
-----------------

All five diagnostic configurations used ``LLVM=1``:

* Native Rust with all seven Stage E state options enabled.
* Matching fallback with all seven Stage E state options disabled.
* C-only with ``CONFIG_RUST=n``.
* Generic inline KASAN with every Stage E state option enabled.
* PREEMPT_RT with lockdep and every Stage E state option enabled.

Every diagnostic configuration built its seven focused KUnit suites. No Stage
E log contains a KASAN report, lockdep complaint, ``BUG``, warning, Oops, RCU
stall, or unexpected panic.

The gate includes ``ae03834ee136``. KASAN sets ``SLAB_NO_MERGE`` for new
caches with per-object metadata. The slab cache lifecycle suite now skips its
merge case only when KASAN makes that alias impossible. The change is limited
to tests and does not alter production behavior.

Cross-package invariants
------------------------

The integrated matrix checks these Stage E contracts:

* Address-space and VMA flag transitions preserve atomic results,
  complete-word clearing, soft-dirty diagnostics, and write-lock order.
* Buddy allocations preserve GFP policy, NUMA selection, page geometry,
  rounded exact sizes, and reverse release order.
* Folio classification rejects slab and tagged mappings before selecting
  page-cache, swap-cache, inode, or geometry state.
* Reclaim freezes and rolls back refcounts before removing mappings. The swap
  release path deletes real swap-cache state and publishes dirty state.
* Slab release preserves sensitive clearing, sanitizer and accounting order,
  sheaf admission, detached-freelist partitioning, and caller propagation.
* Built-in dentry and inode-lock entries preserve read-once access, type
  classification, rwsem ownership, and loadable-module inline fallback.
* Fallback and C-only builds retain the complete historical behavior.

Static and ABI gate
-------------------

Every Stage E package passed targeted ``W=1`` builds for its configuration
class. Every package also passed rustfmt, Clippy, Rustdoc, focused Sphinx,
changed-line clang-format, strict checkpatch, the Kconfig symbol scan, and
``git diff --check``.

Native, KASAN, PREEMPT_RT with lockdep, and production ``rust/kernel.o``
objects define all 39 Stage E entries. Fallback and C-only Rust objects define
none of them. Each linked image has one strong definition for each entry.

The production ``Module.symvers`` contains 27 Stage E exports. There are 25
ordinary exports and two GPL-only exports. Eight external modules cover every
export class. All eight modules load in the production SMP4 image and return
status zero. The proprietary dentry module calls all eight built-in entries
and imports none of them.

The final production configuration disables all seven Stage E KUnit options.
Its linked image and test archive contain no Stage E test object, suite, or
selector. Retained helpers and unexported production entries remain absent
from ``Module.symvers``.

Disassembly in the package records confirms direct Rust bodies for each entry.
The retained C helpers expose layouts, locks, RCU access, bit operations,
allocator backends, page state, sanitizers, callbacks, and rwsem primitives.
No Stage E production entry uses a C adapter or forwarding wrapper.

Gate decision
-------------

Stage E passes. All seven packages are complete. The ten-boot matrix passed
486 of 526 selected cases and skipped 40 expected SMP1 concurrency cases. No
Stage E package remains pending in the roadmap.

Stage F may start with ``signal-queue-state-ownership``. Stage F must preserve
the address-space, VMA, page-cache, reclaim, allocator, dentry, and inode-lock
contracts recorded here.
