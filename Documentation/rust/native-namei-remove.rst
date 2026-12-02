.. SPDX-License-Identifier: GPL-2.0

Native name removal
===================

Introduction
------------

``CONFIG_RUST_NAMEI_REMOVE`` selects native Rust for named-object removal.
Rust directly defines ``start_removing()``, ``start_removing_killable()``,
``start_removing_noperm()``, ``start_removing_dentry()``, and
``vfs_unlink()``.

The native build excludes the corresponding C implementations. C fallback and
C-only configurations retain the complete C implementations.

Ownership boundary
------------------

Rust owns these decisions:

* Removal lookup with or without a directory search permission check.
* Blocking and killable parent inode lock acquisition.
* Child lookup and parent unlock when the child lookup fails.
* Parent and child identity, hash state, and positive-state validation.
* Dentry reference acquisition for direct removal.
* Deletion permission validation against the final dentry.
* Missing filesystem unlink callback rejection.
* Target inode lock timing and every target-unlock path.
* Swapfile and local mountpoint rejection.
* LSM unlink hook ordering.
* Directory and target delegation break ordering.
* Filesystem unlink callback dispatch.
* Success-only mount detachment and notification selection.
* NFS sillyrename and ordinary deletion notification branches.
* Every error, rollback, unlock, and successful return path.

C retains these primitives:

* Dentry, inode, qstr, mount idmap, and delegated-inode layouts.
* Inode locking and nested parent-lock classes.
* Dentry lookup, hash checks, identity checks, inode access, and reference
  operations.
* Directory permission checks, filesystem flags, and mountpoint tests.
* LSM, lease, filesystem callback, mount detachment, and fsnotify calls.
* The complete fallback implementation.

The helper ABI is in ``include/linux/namei-remove-rust.h``.

Lookup entries
--------------

``start_removing()`` first validates the name and directory search permission.
It then takes the parent inode write lock with ``I_MUTEX_PARENT`` and performs
an exclusive lookup without creation intent.

``start_removing_killable()`` uses the same ordering and performs a killable
parent lock acquisition. A pending or delivered fatal signal returns
``-EINTR`` before the child lookup.

``start_removing_noperm()`` skips directory search permission checking while
retaining name validation, parent locking, and child lookup.

All three entries return a referenced positive dentry with the parent lock
held. A missing child or child lookup error releases the parent lock before
returning the error pointer.

Direct dentry validation
------------------------

``start_removing_dentry()`` takes the parent lock and returns ``-EINVAL`` when
any of these conditions is true:

* The parent inode is marked dead.
* The child does not belong to the supplied parent.
* The child is not hashed.

A negative child returns ``-ENOENT``. A valid positive child receives one
additional dentry reference and keeps the parent lock.

Filesystem removal
------------------

``vfs_unlink()`` preserves this sequence:

1. Run deletion permission validation.
2. Reject a parent without a filesystem unlink callback with ``-EPERM``.
3. Lock the target inode.
4. Reject a swapfile with ``-EPERM``.
5. Reject a local mountpoint with ``-EBUSY``.
6. Run the LSM unlink hook.
7. Break a directory delegation.
8. Break a target inode delegation.
9. Invoke the filesystem unlink callback.
10. Detach mounts after callback success.
11. Unlock the target inode.
12. Emit the NFS sillyrename or ordinary unlink notification.

Permission, callback, lock, swapfile, mountpoint, security, delegation, and
filesystem failures return without notification. Every failure after target
lock acquisition releases the target lock first.

The ordinary notification branch reports the target link count and then calls
``d_delete_notify()``. The NFS sillyrename branch calls
``fsnotify_unlink()`` and leaves the dentry in place.

Focused KUnit
-------------

``CONFIG_NAMEI_REMOVE_KUNIT_TEST`` enables
``lib/tests/test_namei_remove.c``.

Native, KASAN, and PREEMPT_RT lockdep runs execute five cases:

* Permission-checked, killable, and no-permission removal lookups.
* Missing-name and invalid-name behavior.
* Valid, negative, unhashed, wrong-parent, and dead-directory dentries.
* Successful, callback-failure, absent-callback, and directory unlink.
* Single-failure injection at all fifteen removal stages.
* Mount-detachment and notification suppression after callback success.
* Four workers that remove independent names concurrently.

Fallback and C-only runs execute the four behavior cases that do not require
native failure injection.

The matrix covers Native, fallback, C-only, generic KASAN, and PREEMPT_RT with
``PROVE_LOCKING`` at SMP1 and SMP4. Each native and diagnostic run passed five
of five cases. Each fallback and C-only run passed four of four behavior
cases. The concurrent case completed 32 removals through four kernel threads.

Production and symbol gate
--------------------------

Native, fallback, and C-only production boots disabled KUnit. Each image
started at SMP1 and SMP4 and reached the expected missing-root-filesystem
panic. The six boots produced no unexpected warning, BUG, Oops, KASAN report,
or lockdep report.

Native ``rust/kernel.o`` defines all five production entries. Native
``fs/namei.o`` leaves them undefined. Fallback and C-only ``fs/namei.o``
define all five implementations. Native and fallback ``Module.symvers``
preserve the five ordinary exports. A proprietary external module links all
five symbols in both native and fallback builds.

No ``rust_helper_namei_remove_*`` symbol and no Rust test entry appears in
``Module.symvers``. Direct object inspection shows no C wrapper or tail-call
adapter for a Rust entry.

Failure handling
----------------

A permission or parent-lock failure returns before child lookup. A child lookup
failure releases the parent lock. A dentry validation failure releases the
parent lock without acquiring a child reference.

``vfs_unlink()`` does not release the caller's parent lock. A may-delete or
callback failure returns before target lock acquisition. A swapfile,
mountpoint, security, delegation, or filesystem failure unlocks the target
before returning.

A detach injection consumes the injected action after filesystem callback
success and leaves the unlink result unchanged. A notification injection
likewise consumes the action after callback success.

Risk and reopening conditions
-----------------------------

A wrong lock state can deadlock directory operations or expose an unlocked
dentry. A wrong target reference can unlink an unrelated object. A wrong
security or delegation order can remove an object while an LSM or lease
transition is unresolved. A wrong notification order can report a failed
removal or expose a removed name through lookup.

Reopen this boundary if removal lookup flags, parent or target lock classes,
killable semantics, dentry validation rules, deletion checks, LSM or lease
ordering, unlink callback signatures, mount detachment, fsnotify ordering, or
delegated-inode lifetimes change.
