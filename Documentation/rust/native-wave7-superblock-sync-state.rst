.. SPDX-License-Identifier: GPL-2.0

Wave 7 native superblock synchronization state
==============================================

Scope
-----

This package closes single-superblock writeback and metadata synchronization,
global and per-type superblock traversal, normal global synchronization, and
emergency synchronization work lifecycle.
``CONFIG_RUST_SUPERBLOCK_SYNC_STATE`` depends on ``RUST``.
It selects direct Rust definitions for five production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these five production entries:

* ``sync_filesystem()``
* ``iterate_supers()``
* ``iterate_supers_type()``
* ``ksys_sync()``
* ``emergency_sync()``

``sync_filesystem()`` and ``iterate_supers_type()`` keep their ordinary
exports.
``iterate_supers()``, ``ksys_sync()``, and ``emergency_sync()`` remain
unexported.
The 27 helpers, six KUnit controls, and KUnit object symbols receive no module
export.

Rust ownership
--------------

Rust owns read-only admission, writable synchronization order, first and
second metadata phases, block-device synchronization order and error
propagation, global and per-type traversal, passive-reference acquisition,
shared-lock and release ordering, callback dispatch, normal global
synchronization, emergency work allocation and lifecycle, rollback, and
completion.

C retains superblock, filesystem-type, list, hlist, lock, passive-reference,
callback, operation-table, writeback, block-device, workqueue, allocation, and
diagnostic boundaries.
C also retains every original implementation for Fallback, non-direct KASAN,
and C-only configurations.
No C production entry forwards one of the five selected entries to Rust.

Single-superblock synchronization
---------------------------------

``sync_filesystem()`` checks for non-null input before it uses the locked
superblock.
Rust emits the retained lock assertion and returns success without a
filesystem callback when the superblock is read-only.

For a writable superblock, Rust starts inode writeback through the retained
writeback boundary.
It invokes the optional non-wait filesystem callback, then the non-wait
block-device operation.
An error from either operation stops the sequence and returns that error.
Rust then synchronizes inodes, invokes the optional wait filesystem callback,
and waits for block-device synchronization.
An error from either final phase stops the sequence and returns that error.
Rust records completion only after the final operation succeeds.

The retained superblock callback does not change errors from the metadata
callback into a global return value during traversal.
``sync_filesystem()`` does propagate errors from its own callback calls.

Global and per-type traversal
-----------------------------

``iterate_supers()`` and ``iterate_supers_type()`` acquire the retained global
superblock-list lock.
For each list node, Rust rejects a dying superblock and acquires one passive
reference through the retained reference primitive.

Rust releases the global list lock before it acquires the shared superblock
lock.
When the shared lock succeeds, Rust invokes the supplied callback while it
holds that lock and then releases it.
When the shared lock fails, Rust invokes no callback.
The passive reference keeps the current list node live while the global lock
is released.

Rust releases the previous retained passive reference only after it returns
from the current callback and lock cleanup.
It then acquires the global lock again and advances from the current node.
After the traversal ends, Rust releases the remaining passive reference.
The same order applies to the filesystem-type hlist, using the retained
per-type first and next operations.

Normal and emergency synchronization
------------------------------------

``ksys_sync()`` wakes flusher threads, traverses live superblocks to
synchronize inodes, invokes a non-wait metadata phase, invokes a wait metadata
phase, and performs non-wait and wait block-device synchronization in the
original order.

``emergency_sync()`` allocates one standalone work item through the retained
atomic allocator.
Rust initializes that work item with the direct Rust work callback, schedules
it, and releases ownership to the work subsystem.
Allocation failure returns without work publication.

The work callback performs the two original synchronization passes.
Each pass synchronizes inodes, runs the selected metadata phase, and runs the
non-wait block-device operation.
The first pass uses the non-wait metadata value and the second pass uses the
wait value.
The callback emits the retained completion message and frees the work object
after both passes finish.

Retained C helpers and fallback
-------------------------------

The package adds 27 narrow helpers under the
``rust_helper_super_sync_`` prefix.
The header ``include/linux/superblock-sync-state-rust.h`` declares the complete
boundary.

Eleven helpers live beside the retained superblock list state in ``fs/super.c``:

* ``global_first()`` and ``global_next()`` preserve global-list traversal.
* ``type_first()`` and ``type_next()`` preserve filesystem-type hlist
  traversal.
* ``lock_global()`` and ``unlock_global()`` preserve global-list locking.
* ``is_dying()`` preserves dying-state classification.
* ``passive_get()`` preserves conditional passive-reference acquisition.
* ``lock_shared()`` and ``unlock_shared()`` preserve shared locking.
* ``put()`` preserves passive-reference release.

Sixteen helpers live beside the retained synchronization operations in
``fs/sync.c``:

* ``is_rdonly()``, ``is_skip_sync()``, and ``has_sync_fs()`` preserve
  superblock admission facts.
* ``warn_unlocked()`` preserves the lock assertion.
* ``writeback_inodes()``, ``call_sync_fs()``, and ``inodes()`` preserve
  inode and metadata operations.
* ``blockdev_nowait()`` and ``blockdev()`` preserve block-device operations.
* ``wakeup_flushers()`` and ``bdevs()`` preserve global synchronization
  primitives.
* ``alloc_work()``, ``init_work()``, ``schedule_work()``, and ``free_work()``
  preserve emergency work primitives.
* ``print_emergency()`` preserves the completion diagnostic.

No helper selects a synchronization phase, traversal order, callback identity,
reference lifetime, rollback decision, or completion order.
The 27 production helpers are absent from Fallback, non-direct KASAN, and
C-only builds.

Fallback, non-direct KASAN, and C-only retain complete C implementations of all
five entries.
C-only builds no Rust migration object.
The original unconditional export directives for ``sync_filesystem()`` and
``iterate_supers_type()`` remain unchanged.
All production helpers, six package test controls, and package KUnit symbols
remain unexported through the shared Rust unexported-symbol list.

KUnit, failure, and isolation
-----------------------------

The package adds 12 KUnit cases in
``lib/tests/superblock_sync_state_kunit.c``.
The following nine common cases exercise both the complete C implementation
and the native Rust implementation:

* Read-only synchronization returns success without a filesystem callback.
* Writable synchronization invokes the non-wait and wait callbacks in order.
* A non-wait callback error stops later phases and returns the original error.
* Global traversal visits a live born superblock once.
* Per-type traversal visits a live born superblock once.
* Normal global synchronization completes and drains its work.
* Emergency synchronization schedules work and completes after the work drain.
* A deterministic repeat case performs 64 read-only synchronizations.
* Four coordinated worker threads each repeat 64 per-type traversals.

The three native-only cases cover:

* Direct observation of all five entries, including entry, progress, and
  completion stages.
* A complete five-entry by two-stage failure matrix.
  Each entry and progress failure must consume the injection, record rollback,
  suppress completion, and return before an unsafe argument dereference or
  live side effect.
* Stage ordering for a real read-only synchronization.

Failure injection runs only in the native Rust implementation.
Rust adds six focused KUnit controls with the prefix
``rust_super_sync_test_``.
These controls live outside the 27 production helpers and are absent from
Production, Fallback, and C-only builds.
The KUnit object is ``lib/tests/superblock_sync_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

The suite uses a private superblock with a synthetic filesystem type and
operation table.
It does not claim to mount or synchronize a real storage device.
Every SMP4 boot exercises real superblock creation, list membership, lock
release, and shutdown paths before KUnit runs.
The matrix covers safe synchronization, metadata callback ordering and errors,
traversal, work lifecycle, repeat behavior, four-worker concurrency, failure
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

An adjacent Native tree enables the current package, the prior Stage G
task/namespace set, and related superblock, VFS, writeback, folio, filemap,
inode, dentry, cache, file-lock, vfsmount, mount, path, open, namei, and
truncate suites.
Seventeen categorized SMP4 starts cover 24 unique suites and 206 case
instances.
Every selected case passes without a failure, skip, or runtime diagnostic.

Build, object, and export evidence
----------------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
The final KUnit-enabled image numbers are Native 34, Fallback 25, C-only 24,
KASAN 21, KASAN Native 24, KCSAN 25, PREEMPT_RT 23, and Production 19.
The sixteen KUnit-disabled startup images are Native 35, Fallback 25,
C-only 24, KASAN 21, KASAN Native 25, KCSAN 26, PREEMPT_RT 24, and
Production 19.
The selected final build logs report no compiler warning or error.
Each final image runs at SMP1 and SMP4 without KUnit auto-run.
Every one of the 16 starts reaches only the expected missing-root-filesystem
panic.
No command line contains ``kunit.autorun`` in those startup checks.
No start reports an unexpected ``BUG``, warning, KASAN report, KCSAN report,
RCU stall, or lock-dependency complaint.
KCSAN startup uses ``nohz=off``.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all five entries.
Their C objects define none of the entries and retain exactly 27 helpers.
Typical Native and Production builds place 11 helpers in ``fs/super.o`` and
16 in ``fs/sync.o``.
Fallback, non-direct KASAN, and C-only C objects retain all five complete
implementations and define no package helpers.
C-only has no Rust migration object and retains all five complete
implementations with no package helpers.
The final object audit covers eight classes and 40 entry instances.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production define five Rust
entries, no C entries, 27 helpers, and two ordinary public exports.
Fallback and non-direct KASAN define five C entry instances, no Rust entries,
no helpers, and two ordinary public exports.
C-only defines five C entries, no Rust object, no helpers, and two ordinary
public exports.
The final KUnit isolation audit finds the exact six Rust controls and one
``lib/tests/superblock_sync_state_kunit.o`` object only in Native, KASAN
Native, KCSAN, and PREEMPT_RT.
Production, Fallback, non-direct KASAN, and C-only contain neither the
controls nor the object.

KASAN full-image links use the 4096-byte compatibility override only because
an unrelated existing ``vfs_coredump()`` frame exceeds the normal 2048-byte
limit.
KASAN fallback and KASAN Native separately rebuild all package objects under
the normal 2048-byte limit.
Every rebuilt object matches its saved final image object byte for byte.

The eight final ``vmlinux.symvers`` and ``Module.symvers`` sets contain none
of the five entries, 27 helpers, or six KUnit controls.
They retain the two existing ordinary exports for ``sync_filesystem()`` and
``iterate_supers_type()``.
Six external-module probes run in each of Native, Fallback, and Production.
Both GPL and proprietary modules resolve the two ordinary exports.
Both licenses receive undefined-symbol errors for all three unexported entries
and for the representative helper probe.
The probe objects contain all three unresolved entry symbols and the helper
reference.

Final disassembly contains one non-empty body for each entry in every
configuration class.
The Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production classes contain 309, 168, 187, 335, 363, 309, 309, and 157
instructions across their five entries.
All 40 entry instances contain at least one instruction.

Static validation evidence
--------------------------

Rustfmt passes the final Rust source.
Changed-hunk ``clang-format`` and direct checks on the new C header and KUnit
source pass.
``git diff --check`` passes on the complete patch.
Native focused Clippy, complete Production Clippy, complete Rustdoc, focused
Sphinx, strict full-patch checkpatch, commit checkpatch, and seven negative
gate tests are recorded by the final package validation logs.

Risk: A single-superblock defect can skip the lock assertion, accept a
read-only superblock as writable, reverse metadata or block-device phases,
downgrade a callback error, or return success before the wait phase and final
block-device operation finish. A traversal defect can retain a dying or
unreferenced superblock, hold the global list lock while invoking a callback,
invoke a callback without the shared lock, release the previous reference too
early, advance from a freed list node, or leave a passive reference behind. A
global synchronization defect can skip a phase or reverse block-device
ordering. An emergency defect can leak an allocation, schedule an uninitialized
work item, publish completion before ownership transfer, resume after an
injected failure, free the wrong object, or omit the final diagnostic. A
fallback or helper defect can hide an entry body, duplicate ownership, leak a
helper export, or move a Rust-owned decision into C.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, retained helper, helper prefix, or export class
  changes.
* The superblock, filesystem-type, list, lock, reference, operation-table,
  callback, block-device, workqueue, or diagnostic layout changes.
* Read-only admission, metadata phase ordering, callback error propagation,
  traversal locking, passive-reference lifetime, emergency work publication,
  rollback, or completion ordering changes.
* A retained superblock or synchronization boundary, C fallback body, or KUnit
  harness changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object,
  disassembly, static, or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, list, lock,
reference, callback, operation-table, writeback, block-device, workqueue,
allocation, diagnostic, or fallback body without an opaque projection or
unguarded shared access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all five entries, keep the required export classes,
the 27 helpers and documented KUnit isolation form the complete new C
boundary, Fallback, non-direct KASAN, and C-only retain complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, lint, and startup gates pass.
