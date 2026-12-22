.. SPDX-License-Identifier: GPL-2.0

Wave 7 native inode cache shrink state
======================================

Scope
-----

This package closes superblock shrinker counting and scanning, dentry,
inode, and filesystem-cache phase order, and superblock inode eviction
traversal.
``CONFIG_RUST_INODE_SHRINK_STATE`` depends on ``RUST``,
``RUST_INODE_LIFECYCLE``, and ``RUST_SUPERBLOCK_LIFECYCLE``.
It selects direct Rust definitions for three production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these three production entries:

* ``super_cache_scan()``
* ``super_cache_count()``
* ``evict_inodes()``

``super_cache_scan()`` and ``super_cache_count()`` remain unexported.
``evict_inodes()`` keeps its existing GPL-only export through C metadata.
The 23 helpers, six KUnit controls, and KUnit object symbols receive no
module export.

Rust ownership
--------------

Rust owns cache admission, scan ratios, dentry-inode-filesystem scan order,
shared superblock locking, lockless count barriers, inode-list traversal,
eviction filtering, rescheduling handoff, rollback, and completion.

C retains superblock, inode, LRU, list, lock, callback, operation-table,
page-cache, cache-pruning, disposal, and diagnostic boundaries.
C also retains every original implementation for Fallback, non-direct KASAN,
and C-only configurations.
No C production entry forwards one of the three selected entries to Rust.

Superblock cache counting and scanning
--------------------------------------

``super_cache_count()`` admits a non-null shrinker and shrink control, obtains
the superblock from the shrinker, and rejects a superblock without
``SB_BORN``.
Rust emits the retained read barrier after the born check, then counts the
optional filesystem cache and both retained LRUs without taking the shared
superblock lock.
An empty cache returns ``SHRINK_EMPTY``.
Otherwise Rust applies the retained cache-pressure ratio and records
completion.

``super_cache_scan()`` rejects a scan control without ``__GFP_FS`` and stops
when the retained shared superblock lock cannot be acquired.
While it holds that lock, Rust counts the optional filesystem cache and both
LRUs, normalizes a zero total to one, and apportions ``nr_to_scan`` with the
retained ``mult_frac`` helper.
Rust scans dentries first, inodes second, and a nonzero filesystem cache last.
Each phase receives its proportional count plus one.
Rust releases the shared lock before it records completion and returns the
sum of the three phase results.

Inode eviction and rescheduling
-------------------------------

``evict_inodes()`` initializes a private disposal list through the retained
inode-lifecycle interface, acquires the superblock inode-list lock, and walks
the retained first and next operations.

Rust rejects a null superblock before it initializes or dereferences storage.
For each inode whose unlocked reference count is zero, Rust acquires the
inode lock and repeats the count and state checks under that lock.
It skips ``I_NEW``, ``I_FREEING``, and ``I_WILL_FREE`` inodes.
Rust marks an eligible inode ``I_FREEING``, removes it from the inode LRU
through the inode-lifecycle entry, and releases the inode lock.

If rescheduling is needed, Rust releases the superblock inode-list lock,
calls the retained ``cond_resched()`` operation, disposes previously isolated
inodes, and reacquires the list lock.
The current inode remains on the superblock list as the traversal cursor.
Rust adds it to the private disposal list after the rescheduling handoff.
After the walk, Rust releases the list lock, disposes all remaining isolated
inodes, and records completion.

Retained C helpers and fallback
-------------------------------

The package adds 23 narrow helpers under the
``rust_helper_inode_shrink_`` prefix.
The header ``include/linux/inode-shrink-state-rust.h`` declares the complete
boundary.

Seventeen helpers live beside retained superblock state and cache operations
in ``fs/super.c``:

* ``super()`` obtains the shrinker's superblock.
* ``reclaim_allowed()`` preserves the ``__GFP_FS`` admission test.
* ``trylock_shared()`` and ``unlock_shared()`` preserve shared superblock
  locking.
* ``born()`` and ``read_barrier()`` preserve mount publication observation.
* ``has_nr_cached_objects()``, ``nr_cached_objects()``,
  ``dentry_count()``, and ``inode_count()`` preserve cache counts.
* ``nr_to_scan()`` and ``set_nr_to_scan()`` preserve scan-control access.
* ``scan_dcache()``, ``scan_icache()``, and ``free_cached_objects()``
  preserve each retained pruning or freeing operation.
* ``share()`` and ``pressure_ratio()`` preserve cache arithmetic.

Six helpers live beside retained inode-list and disposal state in
``fs/inode.c``:

* ``lock_sb_inodes()`` and ``unlock_sb_inodes()`` preserve the superblock
  inode-list lock.
* ``first_sb_inode()`` and ``next_sb_inode()`` preserve list traversal.
* ``need_resched()`` preserves scheduling-pressure observation.
* ``dispose_add()`` preserves insertion into the private disposal list.

The package reuses the earlier inode-lifecycle refcount, state, lock, LRU
removal, disposal, list initialization, and reschedule interfaces.
No new helper selects a cache ratio, scan phase, lock lifetime, inode filter,
rescheduling point, rollback decision, or completion order.
The 23 production helpers are absent from Fallback, non-direct KASAN, and
C-only builds.

Fallback, non-direct KASAN, and C-only retain complete C implementations of all
three entries.
C-only builds no Rust migration object.
The original GPL-only export directive for ``evict_inodes()`` remains
unchanged.
All production helpers, six package test controls, and package KUnit symbols
remain unexported through the shared Rust unexported-symbol list.

KUnit, failure, and isolation
-----------------------------

The package adds 12 KUnit cases in
``lib/tests/inode_shrink_state_kunit.c``.
The following nine common cases exercise both the complete C implementation
and the native Rust implementation:

* An unborn superblock reports no cached objects.
* Cached dentry, inode, and filesystem counts follow the cache-pressure ratio.
* A scan without ``__GFP_FS`` stops before cache work.
* A scan that cannot acquire the shared lock stops before cache work.
* A scan apportions and orders dentry, inode, and filesystem cache work.
* A filesystem-only cache receives the full scan share plus one.
* Eviction filters referenced, new, freeing, and will-free inodes.
* Rescheduling-required eviction still completes all eligible work.
* Four coordinated workers repeat counting and scanning concurrently.

The three native-only cases cover:

* Direct observation of all three entries, including entry, progress, and
  completion stages.
* A complete three-entry by two-stage failure matrix.
  Each entry and progress failure must consume the injection, record rollback,
  suppress completion, and return before an unsafe argument dereference or
  live side effect.
* Stage ordering for a real cache scan with both a dentry and an inode.

Failure injection runs only in the native Rust implementation.
Rust adds six focused KUnit controls with the prefix
``rust_inode_shrink_test_``.
These controls live outside the 23 production helpers and are absent from
Production, Fallback, and C-only builds.
The KUnit object is ``lib/tests/inode_shrink_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

The suite uses a private superblock with a synthetic filesystem type and
operation table.
It does not claim to mount a real filesystem or storage device.
Every SMP4 boot exercises real superblock creation, LRU membership, list
locking, shutdown, and disposal paths before KUnit runs.
The matrix covers admission, ratio pressure, phase ordering, filesystem-cache
sharing, inode filtering, rescheduling, four-worker concurrency, failure
injection, rollback, stage order, KASAN, KCSAN, PREEMPT_RT with lockdep, and
full startup.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed the 12-case
suite at SMP1 and SMP4.
The eight starts select 96 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
KCSAN runs with ``nohz=off``.
Native also passes six consecutive final-source SMP4 stress starts with 72
selected cases.

Temporary Fallback, C-only, and non-direct KASAN configurations passed the nine
common cases at SMP1 and SMP4.
The six starts select 54 cases.
Every case passes without a failure, skip, or runtime diagnostic.
The final Fallback, C-only, and non-direct KASAN configurations restore KUnit
to disabled.

An adjacent Native tree enables the current package and related dcache,
dentry, inode-lifecycle, dentry-inode-lock, file-lock, filemap, folio,
superblock, writeback, mount-namespace, path, open, namei, truncate, vfsmount,
unmount, and VFS I/O suites.
Seventeen categorized SMP4 starts cover 24 unique suites and 206 case
instances.
Every selected case passes without a failure, skip, or runtime diagnostic.

Build, object, and export evidence
----------------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
The selected final build logs report no compiler warning or error.
The final build image numbers are Native 40, Fallback 27, C-only 26, KASAN 23,
KASAN Native 28, KCSAN 29, PREEMPT_RT 27, and Production 22.
The sixteen KUnit-disabled startup images are Native 38, Fallback 27,
C-only 26, KASAN 23, KASAN Native 26, KCSAN 27, PREEMPT_RT 25, and
Production 22.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all three entries.
Their C objects define none of the entries and retain exactly 23 helpers.
Typical Native and Production builds place 17 helpers in ``fs/super.o`` and
six in ``fs/inode.o``.
Fallback, non-direct KASAN, and C-only C objects retain all three complete
implementations and define no package helpers.
C-only has no Rust migration object and retains all three complete
implementations with no package helpers.
The final object audit covers eight classes and 24 entry instances.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production define three Rust
entries, no C entries, 23 helpers, and no ordinary exports.
Fallback and non-direct KASAN define three C entry instances, no Rust entries,
no helpers, and no ordinary exports.
C-only defines three C entries, no Rust object, no helpers, and no ordinary
exports.
The final KUnit isolation audit finds the exact six Rust controls and one
``lib/tests/inode_shrink_state_kunit.o`` object only in Native, KASAN Native,
KCSAN, and PREEMPT_RT.
Production, Fallback, non-direct KASAN, and C-only contain neither the
controls nor the object.

KASAN full-image links use the 4096-byte compatibility override only because
an unrelated existing ``vfs_coredump()`` frame exceeds the normal 2048-byte
limit.
KASAN fallback and KASAN Native separately rebuild all package objects under
the normal 2048-byte limit.
Every rebuilt object matches its saved final-image object byte for byte.

The eight final ``vmlinux.symvers`` and ``Module.symvers`` sets contain none
of the two unexported entries, 23 helpers, or six KUnit controls.
They retain the existing GPL-only export for ``evict_inodes()``.
Six external-module probes run in each of Native, Fallback, and Production.
Both licenses resolve the GPL-only export only for GPL modules.
The two unexported entries and a representative helper remain unresolved for
both licenses.

Final disassembly contains one non-empty body for each entry in every
configuration class.
The Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production classes contain 399, 269, 300, 623, 419, 399, 399, and 288
instructions across their three entries.
All 24 entry instances contain at least one instruction.

Static validation evidence
--------------------------

Rustfmt passes the final Rust source.
Changed-hunk ``clang-format`` and direct checks on the new C header and KUnit
source pass.
``git diff --check`` passes on the complete patch.
Strict full-patch checkpatch reports no errors, warnings, or checks.
Native focused Clippy and complete Production Clippy pass without lint
diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.

Risk: A count defect can dereference an unborn superblock, omit a retained
count barrier, include the wrong caches, or return a raw count without cache
pressure. A scan defect can ignore ``__GFP_FS``, scan without the shared lock,
reverse dentry-inode-filesystem order, omit the plus-one minimum, release the
lock early, or lose a phase result. An eviction defect can evict a referenced
or in-progress inode, traverse a freed list node, reschedule while holding the
list lock, dispose the current cursor, skip an eligible inode, or leave an
inode on the LRU. A fallback or helper defect can hide an entry body,
duplicate ownership, leak an export, or move a Rust-owned decision into C.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, retained helper, helper prefix, or export class
  changes.
* The superblock, inode, LRU, list, cache-control, callback, operation-table,
  shrinker, or disposal layout changes.
* Cache admission, scan ratios, phase ordering, shared-lock scope, count
  barriers, inode filtering, rescheduling handoff, rollback, or completion
  ordering changes.
* A retained superblock, inode-lifecycle, cache, or fallback boundary changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object,
  disassembly, static, or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, LRU, list,
lock, callback, operation-table, cache-pruning, disposal, or fallback body
without an opaque projection or unguarded shared access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all three entries, keep the required export
classes, the 23 helpers and documented KUnit isolation form the complete new
C boundary, Fallback, non-direct KASAN, and C-only retain complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, lint, and startup gates pass.
