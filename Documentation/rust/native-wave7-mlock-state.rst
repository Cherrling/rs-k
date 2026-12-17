.. SPDX-License-Identifier: GPL-2.0

Wave 7 native memory-locking state
==================================

Scope
-----

This package closes the native memory-locking admission, per-CPU drain, folio
transition, and shared-memory quota boundaries.
``CONFIG_RUST_MLOCK_STATE`` selects direct Rust definitions after the
compaction package and the core memory-management configuration are enabled.

Rust directly defines nine production entries:

* ``can_do_mlock()``
* ``mlock_drain_local()``
* ``mlock_drain_remote()``
* ``need_mlock_drain()``
* ``mlock_folio()``
* ``mlock_new_folio()``
* ``munlock_folio()``
* ``user_shm_lock()``
* ``user_shm_unlock()``

Disabling ``CONFIG_RUST_MLOCK_STATE`` restores the complete C
implementations. C-only builds disable all Rust options.

Replacement decision
--------------------

Package C4 replaces the planned ``hugepage-split-state`` candidate within
Stage C. ``CONFIG_TRANSPARENT_HUGEPAGE`` depends on ``!PREEMPT_RT`` in
``mm/Kconfig``. The required PREEMPT_RT build therefore does not build
``mm/huge_memory.o``. A package on that object cannot enable its Rust
configuration or define direct production entries in all eight build
classes.

The replacement keeps the mandatory package count and closes an independent
reclaim and memory-policy boundary. The complete C implementation remains
available in Fallback, KASAN, and C-only builds.

Rust ownership
--------------

``rust/kernel/mlock_state.rs`` defines the nine production entries with
their original signatures. Rust owns current-limit and capability admission,
local and remote drain decisions, folio pointer tag decoding, LRU, new, and
munlock batch order, folio classification, count maintenance, active and
unevictable transitions, LRU removal and replacement, flag publication, zone
and VM-event accounting order, publication and rollback around batch
addition, and shared-memory page rounding, quota admission, reference
acquisition, denial rollback, and final release.

C retains task and capability queries, the per-CPU batch and local-lock
storage, batch insertion and drain primitives, folio and LRU layout and flags,
LRU locks, list operations, statistics, VM events, shared-memory locking, and
ucount operations.

The package depends on ``CONFIG_RUST_COMPACTION_STATE``. It does not require
transparent huge pages.

``can_do_mlock()`` retains its ordinary ``EXPORT_SYMBOL()`` class. The other
eight entries preserve their original unexported class. Rust suppresses
automatic GPL exports for all nine entries, while C emits the ordinary export
metadata for ``can_do_mlock()`` in every build class.

Retained C boundary
-------------------

The C boundary contains 51 helpers in
``include/linux/mlock-state-rust.h``. The helper prefix is
``rust_helper_mlock_``. Every helper is enabled only with
``CONFIG_RUST_MLOCK_STATE`` and provides one layout operation, policy query,
lock operation, accounting operation, or callback ABI.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task policy, limits, capabilities, and constants
     - C task, resource-limit, capability, and architecture interfaces
     - The memlock limit, capability check, long sentinel, page size, and page
       shift use retained task and architecture state. Rust owns zero-limit
       admission, capability fallback, page rounding, and quota comparison.
     - policy, failure injection, rollback, KASAN Native, and Production.
   * - Per-CPU batch and local-lock storage
     - C ``mm/mlock.c`` per-CPU structure and local-lock interfaces
     - Per-CPU address, local lock acquisition, and local lock release use
       retained storage and synchronization. Rust owns when to lock, inspect,
       drain, and unlock.
     - local and remote drains, folio entries, PREEMPT_RT lockdep, and
       workers.
   * - Folio flags, LRU membership, and folio references
     - C folio layout, page flags, reference operations, and LRU membership
       interfaces
     - Flag tests and updates, folio page count, reference acquisition, LRU
       test and set, active clearing, and mlock count use retained folio state.
       Rust owns classification, compare, count adjustment, and transition
       order.
     - folio policy, rollback, KASAN Native, KCSAN, and disassembly.
   * - Batch entries and pointer tags
     - C batch layout and add, get, replace, and put primitives
     - Batch capacity, array slots, and reference release use retained batch
       storage. Rust owns low-bit tag encoding, decoding, per-entry rewriting,
       traversal, and drain order.
     - LRU, new, and munlock policies, failure matrix, rollback, and KCSAN.
   * - LRU locks, lists, zone statistics, and VM events
     - C lruvec, list, vmstat, and event interfaces
     - LRU relock and unlock, list removal and addition, zone counter
       modification, and event counts use retained locks and statistics. Rust
       owns when to isolate, relock, remove, reinsert, publish flags, unlock,
       and count events.
     - on-LRU and off-LRU policy, PREEMPT_RT lockdep, KASAN Native, and
       disassembly.
   * - Shared-memory spinlock and quota references
     - C ``shmlock_user_lock`` and ucount interfaces
     - Spinlock acquisition, quota counter adjustment, reference acquisition,
       and final reference release use retained synchronization and ucount
       ownership. Rust owns rounding, admission, denial order, rollback, and
       final release order.
     - quota policy, failure injection, rollback and retry, KCSAN, and
       PREEMPT_RT lockdep.
   * - Direct symbols and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all nine entries. C retains complete fallback
       and C-only implementations and 51 helpers.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A permission or quota defect can admit an over-limit allocation, leak
the quota increment or reference, or release a reference too early. A batch
defect can misclassify a tagged folio, drain in the wrong order, leave a
folio reference queued, or unlock a stale lruvec. A folio transition defect
can lose the mlock count, remove or reinsert the wrong LRU class, publish
unevictable state too early, or count the wrong VM event. An injected failure
can leave a retained local or shared-memory lock held.

Exit condition: Remove a row when Rust can own its layout or primitive without
an opaque projection or unguarded shared access. This package exits only when
Native and Production directly define all nine entries, the 51 helpers are the
complete new C boundary, the ordinary and unexported export classes remain
unchanged, Fallback and C-only retain complete implementations, and all
focused, adjacent, diagnostic, object, symbol, ABI, disassembly,
documentation, and production-boot gates pass.

Ordering and invariants
-----------------------

1. Permission admission reads the current memlock limit first. A nonzero
   limit permits locking before any capability query. A zero limit queries
   ``CAP_IPC_LOCK``.
2. Local drains acquire the retained local lock before reading the current
   batch. Remote drains issue the retained online warning before batch access.
   A count of zero skips transition work.
3. Low pointer bits encode LRU and new folios. Decoding checks LRU before new;
   zero tag bits select munlock.
4. Batch processing records the original count, replaces every tagged slot
   with its untagged folio, processes entries in order, unlocks a retained
   lruvec after the loop, and releases the batch references last.
5. An off-LRU folio is not removed or reinserted. An evictable folio already
   marked unevictable is removed, cleared, reinserted, counted as rescued, and
   marked LRU.
6. An unevictable folio remains on its list. An mlocked folio increments its
   count. A new unevictable transition removes the folio, clears active,
   publishes unevictable state, initializes the count, reinserts the folio,
   counts the pull, and marks LRU.
7. A new folio checks the retained not-LRU invariant before relocking. An
   evictable folio is only added and marked LRU. A non-evictable folio first
   publishes unevictable state and its mlock count.
8. Munlocking isolates an on-LRU folio before relocking. A positive shared
   mlock count is decremented; a remaining count returns after marking LRU.
   Clearing the mlock flag updates the zone count before the munlocked,
   stranded, or rescued decision.
9. After an Mlocked flag clears, an isolated folio is rescued only when it is
   still unevictable and now evictable. It is removed, cleared, reinserted,
   counted as rescued, and marked LRU.
10. A queued mlock or munlock folio acquires one reference before batch
    insertion. A full batch, an ineligible cache, or a disabled cache drains
    before the local lock is released.
11. Shared-memory locking rounds pages and scales the non-infinite limit
    before acquiring the quota spinlock. Increment occurs under the lock.
12. A quota denial or failed reference acquisition decrements the quota
    before releasing the lock. Successful admission retains one reference and
    releases it only after the final quota decrement under the lock.
13. Injected entry failures occur before retained resources or folio state
    change. Progress failures occur after local-lock or quota-lock acquisition
    and record rollback before releasing the lock. Retained locks are never
    leaked.

Testing
-------

``CONFIG_MLOCK_STATE_KUNIT_TEST`` registers the ``mlock-state`` suite. It
contains four cases:

1. Permission, page rounding, batch classification, folio classification,
   new-folio policy, and sentinel policy.
2. An entry failure for each of the nine production entries. Every call
   returns ``-EIO``, records exactly one failed entry, publishes no complete
   stage, and leaves no retained test state.
3. A progress failure for each entry followed by a retry through the same
   entry. Every failure records one rollback, releases any acquired lock, and
   every retry completes without dereferencing the null fixture.
4. Four concurrent workers, eight iterations per worker, and exact completion
   and entry counts through the shared test bypass.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4. The eight starts select 32 cases.
All 32 pass with no failure, skip, or diagnostic report.

The Native SMP4 adjacent matrix selects ``compaction-state`` (4 cases),
``direct-reclaim-state`` (5), ``kswapd-state`` (4), ``mm_lifetime`` (6),
``mm-teardown-state`` (4), ``dup_mmap`` (2), ``exit_mmap`` (2),
``mmap-entry-state`` (4), ``mprotect-entry-state`` (6),
``vma-region-state`` (4), ``vma-modify-state`` (4), ``vma_state`` (9),
``brk-entry-state`` (5), ``mremap-entry-state`` (6),
``maple-tree-entry-state`` (5), ``xarray-entry-state`` (7),
``page-table-walk-state`` (8 pass and 1 skip),
``page-table-map-state`` (7), ``gup-pin-state`` (8), and
``process_vm_access_state`` (6). The 20 starts select 107 cases. All 106
runnable cases pass, and one huge-page case skips because the configuration
does not preallocate a 2 MiB huge page. No case fails, and no start reports a
diagnostic.

Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
SMP4 starts reach only the expected missing-root-filesystem panic. KUnit
stays disabled in those images. The focused and adjacent logs contain no
unexpected ``BUG``, warning, Oops, KASAN report, KCSAN report, lock dependency
complaint, or call trace.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production pass ``LLVM=1 W=1`` builds. KASAN and KASAN Native
build with ``KCFLAGS=-Wframe-larger-than=4096`` and add no package compiler
warning.

The object audit reports all nine production entries only in Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production Rust objects. Their C objects
retain 51 matching helpers and zero production-entry definitions. Fallback,
KASAN, and C-only objects retain all nine C production definitions, zero
package helpers, and no Rust production entry.

All eight vmlinux images define each production entry exactly once.
``can_do_mlock()`` retains its ordinary ``EXPORT_SYMBOL()`` metadata.
``mlock_drain_local()``, ``mlock_drain_remote()``, ``need_mlock_drain()``,
``mlock_folio()``, ``mlock_new_folio()``, ``munlock_folio()``,
``user_shm_lock()``, and ``user_shm_unlock()`` remain unexported.
External-module probes that reference all nine entries resolve
``can_do_mlock()`` and report each of the other eight entries undefined in
Native, Fallback, and Production builds.

Disassembly is nonempty for every entry. The Native instruction counts for the
nine entries in entry-list order are 62, 60, 59, 56, 88, 86, 75, 110, and 74.
Production counts are 15, 13, 16, 9, 41, 39, 28, 64, and 27. Fallback counts
are 11, 17, 17, 7, 58, 60, 27, 60, and 19.

Scoped Rustfmt, Native and Production Clippy, Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, and ``git diff --check`` pass.
