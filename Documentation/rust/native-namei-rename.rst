.. SPDX-License-Identifier: GPL-2.0

Native name rename
==================

Introduction
------------

``CONFIG_RUST_NAMEI_RENAME`` selects native Rust for rename preparation and
dispatch. Rust directly defines ``start_renaming()``,
``start_renaming_dentry()``, ``start_renaming_two_dentries()``,
``end_renaming()``, and ``vfs_rename()``.

The native build excludes the corresponding C implementations. C fallback and
C-only configurations retain the complete C implementations.

Ownership boundary
------------------

Rust owns these decisions:

* Permission-checked old and target name validation for a fresh rename.
* Rename-domain and parent lock acquisition for one or two directories.
* Source and target lookup intent for replace, exchange, and no-replace
  operations.
* Lookup rollback and every error-path parent unlock.
* Source and target ancestor trap detection.
* Existing-dentry hash state and explicit parent validation.
* ``RENAME_NOREPLACE`` rejection of a positive target.
* Stable source, target, and source-parent reference acquisition.
* The complete source-equals-target fast path.
* Source deletion and target creation or deletion validation.
* Missing filesystem rename callback rejection.
* Cross-directory source and exchange-target write permission checks.
* LSM rename-hook ordering.
* Source name snapshot lifetime.
* Source and target child inode lock ordering.
* Swapfile and local mountpoint rejection.
* Hard-link limit enforcement for directory moves and mixed exchanges.
* Source directory, destination directory, source inode, and target inode
  delegation ordering.
* Filesystem rename callback dispatch.
* Target directory retirement and mount detachment.
* Filesystem-owned dentry movement selection.
* ``d_move()`` and ``d_exchange()`` selection.
* Ordinary and exchange fsnotify ordering.
* Every error, rollback, unlock, and successful return path.

C retains these primitives:

* Dentry, inode, qstr, mount idmap, delegated-inode, name-snapshot, and
  rename-data layouts.
* Lookup, inode locking, rename-domain locking, and lock class selection.
* Dentry state, inode access, parent access, and reference operations.
* Permission, LSM, lease, filesystem callback, dentry relocation, mount, and
  fsnotify calls.
* The complete fallback implementation.

The helper ABI is in ``include/linux/namei-rename-rust.h``.

Exported ABI
------------

Native and fallback builds retain ordinary ``EXPORT_SYMBOL`` entries for the
five public rename entry points. A separate Proprietary module that references
all five symbols links against both build trees. The private no-permission
caller and the KUnit control entry points are not exported.

Rename preparation
------------------

``start_renaming()`` validates both final names and directory search
permission. It then acquires the rename-domain and parent locks, looks up the
source and target, rejects ancestor traps, stores both dentries in the rename
data, and retains the source parent.

``start_renaming_dentry()`` starts with an existing source dentry. It validates
the target name, uses the source parent for ``lock_rename_child()``, verifies
that the source remains hashed and belongs to the expected parent, looks up the
target, stores all three references, and rejects ancestor traps.

``start_renaming_two_dentries()`` locks the current source parent, validates
both dentries and their requested parents, checks ancestor traps and
``RENAME_NOREPLACE``, and retains both dentries plus the source parent.

``end_renaming()`` releases both directory locks before dropping the source,
target, and retained parent references.

The internal path-resolution caller uses
``rust_namei_rename_start_no_permission()`` after parent resolution has
already checked permissions. This remains a Rust implementation rather than a
C adapter.

Target lookup intent
--------------------

For a replacement, Rust requests ``LOOKUP_RENAME_TARGET |
LOOKUP_CREATE``. ``RENAME_NOREPLACE`` adds ``LOOKUP_EXCL``. For
``RENAME_EXCHANGE``, Rust uses no target creation or rename-target intent
because both names must already exist.

Filesystem rename sequence
--------------------------

``vfs_rename()`` preserves this sequence:

1. Return success when source and target are the same inode.
2. Run source deletion validation.
3. Run target creation validation or target deletion validation.
4. Reject a source filesystem without a rename callback.
5. Check cross-directory write permissions.
6. Run the LSM rename hook.
7. Take a source-name snapshot.
8. Acquire one temporary target reference.
9. Lock source and target children in VFS lock-class order.
10. Reject swapfiles.
11. Reject local mountpoints.
12. Enforce the destination filesystem hard-link limit.
13. Break source directory delegation.
14. Break destination directory delegation.
15. Break source and target inode delegations.
16. Invoke the filesystem rename callback.
17. Retire and detach a replaced target when required.
18. Move or exchange dentries unless the filesystem owns that operation.
19. Unlock children and release the temporary target reference.
20. Emit ordinary and exchange notifications.
21. Release the source-name snapshot.

The child-lock decision preserves all four VFS cases:

* A directory source and target use directory lock classes.
* A non-directory source and directory target lock the target child before the
  source.
* Two non-directories use ``lock_two_nondirectories()``.
* Same-parent exchanges avoid unnecessary child locks.

All failures before the filesystem callback release child locks, temporary
references, and the name snapshot. A callback failure also suppresses dentry
movement, mount detachment, and notifications.

Focused KUnit
-------------

``CONFIG_NAMEI_RENAME_KUNIT_TEST`` enables
``lib/tests/test_namei_rename.c``.

Native, KASAN, and PREEMPT_RT lockdep runs execute four cases:

* All three rename preparation entries and their reference and lock cleanup.
* Ordinary cross-directory rename, replacement, exchange, callback failure,
  absent callback, and source-equals-target behavior.
* Single-failure injection for all preparation decisions and all sixteen
  pre-callback rename decisions.
* Suppression-only injection for detach, dentry movement, and notification.
* Stage-count checks across all twenty-six rename stages.
* Four workers that complete eight renames each, for thirty-two successful
  concurrent renames.

Fallback and C-only runs execute the three behavior cases that do not require
native failure injection.

The matrix covers Native, fallback, C-only, generic KASAN, and PREEMPT_RT with
``PROVE_LOCKING`` at SMP1 and SMP4.

Failure handling
----------------

A lookup, lock, trap, or dentry-state failure releases everything acquired for
that preparation attempt. A successful preparation remains owned by the caller
until ``end_renaming()``.

``vfs_rename()`` does not release the caller's parent or rename-domain locks.
Every child lock and temporary dentry reference acquired by ``vfs_rename()`` is
released before it returns. A delegation error leaves the prepared rename valid
for the caller's retry or cleanup sequence.

Risk and reopening conditions
-----------------------------

A wrong rename lock order can deadlock two namespace operations. A wrong child
lock order can deadlock against ordinary lookup. A missed trap check can create
a directory cycle. A wrong delegated-inode reference can expose a target while
an NFS delegation is unresolved. A wrong dentry-move or notification order can
report a failed rename or expose inconsistent names.

Reopen this boundary if rename flags, lookup intent, parent or child lock
classes, trap rules, dentry validation, delegation ordering, rename callback
signatures, dentry movement ownership, fsnotify ordering, or snapshot lifetime
requirements change.
