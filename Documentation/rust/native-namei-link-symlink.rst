.. SPDX-License-Identifier: GPL-2.0

Native hard links and symbolic links
====================================

Introduction
------------

``CONFIG_RUST_NAMEI_LINK_SYMLINK`` selects native Rust for filesystem link
and symbolic-link creation. Rust directly defines ``vfs_link()`` and
``vfs_symlink()``.

The native build excludes the corresponding C implementations. C fallback and
C-only configurations retain the complete C implementations. The higher-level
``filename_linkat()`` and ``filename_symlinkat()`` lookup, retry, and delegation
wait loops remain in C.

Ownership boundary
------------------

Rust owns these decisions:

* Destination creation validation for hard links and symbolic links.
* Source inode, same-superblock, inode-flag, idmap, and directory rejection.
* Missing filesystem callback rejection.
* LSM hook ordering for both operations.
* Source inode lock acquisition and every unlock path.
* Unlinked-file and temporary-file link eligibility.
* Hard-link limit enforcement.
* Directory and source inode delegation ordering.
* Filesystem link and symlink callback dispatch.
* Successful temporary-file ``I_LINKABLE`` transition.
* Hard-link and symbolic-link notification ordering.
* Every error, rollback, unlock, and successful return path.

C retains these primitives:

* Dentry, inode, mount idmap, and delegated-inode layouts.
* Permission, inode flag, idmap, inode state, and inode locking operations.
* LSM, lease, filesystem callback, and fsnotify calls.
* The complete fallback implementations.

The helper ABI is in ``include/linux/namei-link-symlink-rust.h``.

Exported ABI
------------

Native and fallback builds retain ordinary ``EXPORT_SYMBOL`` entries for
``vfs_link()`` and ``vfs_symlink()``. A separate Proprietary module that
references both symbols links against either build tree. The Rust test control
entry points and all helper functions are not exported.

Hard-link sequence
------------------

``vfs_link()`` preserves this sequence:

1. Reject a source dentry without an inode.
2. Run destination creation validation.
3. Reject a source on a different superblock.
4. Reject append-only or immutable source files.
5. Reject source IDs that the mount idmap does not represent.
6. Reject a directory without a filesystem link callback.
7. Reject a directory source.
8. Run the LSM hard-link hook.
9. Lock the source inode.
10. Reject an unlinked source without ``I_LINKABLE``.
11. Enforce the filesystem hard-link limit.
12. Break destination directory delegation.
13. Break source inode delegation.
14. Invoke the filesystem link callback.
15. Clear ``I_LINKABLE`` after a successful temporary-file link.
16. Unlock the source inode.
17. Emit a successful hard-link notification.

Every failure after source inode lock acquisition releases the source inode
before returning. A callback failure suppresses the ``I_LINKABLE`` transition
and notification.

Symbolic-link sequence
----------------------

``vfs_symlink()`` preserves this sequence:

1. Run destination creation validation.
2. Reject a directory without a filesystem symlink callback.
3. Run the LSM symbolic-link hook.
4. Break destination directory delegation.
5. Invoke the filesystem symlink callback.
6. Emit a successful creation notification.

A validation, callback, security, or delegation failure returns without a
notification. The caller retains the destination parent lock in every case.

Focused KUnit
-------------

``CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST`` enables
``lib/tests/test_namei_link_symlink.c``.

Native, KASAN, and PREEMPT_RT lockdep runs execute eight cases:

* Successful hard-link creation and dentry publication.
* Existing-target, append-only, immutable, unlinked, limit, absent-callback,
  directory, and cross-superblock rejection.
* Successful ``I_LINKABLE`` temporary-file linking.
* Successful symbolic-link creation and existing-target and absent-callback
  rejection.
* Filesystem hard-link and symbolic-link callback failures.
* Single-failure injection at all nineteen failure stages.
* Success-only notification suppression for hard links and symbolic links.
* Four workers that create sixteen hard links and sixteen symbolic links.

Fallback and C-only runs execute the six behavior cases that do not require
native failure injection.

The matrix covers Native, fallback, C-only, generic KASAN, and PREEMPT_RT with
``PROVE_LOCKING`` at SMP1 and SMP4. Every KUnit run passed all selected cases.
The concurrent case completed 32 successful mutations through four kernel
threads.

Production and symbol gate
--------------------------

Native production boots disabled KUnit. The image started at SMP1 and SMP4 and
reached the expected missing-root-filesystem panic without an unexpected
warning, BUG, Oops, KASAN report, or lockdep report.

Native ``rust/kernel.o`` defines both production entries. Native
``fs/namei.o`` leaves both undefined. Fallback and C-only ``fs/namei.o`` define
both implementations. Native and fallback ``Module.symvers`` preserve the two
ordinary exports, and a Proprietary external module links both symbols in both
builds.

No ``rust_helper_namei_link_*`` or ``rust_helper_namei_symlink_*`` symbol and
no Rust test entry appears in ``Module.symvers``. Disassembly shows direct Rust
implementations in native builds.

Failure handling
----------------

Hard-link policy failures before source inode lock acquisition return directly.
Every failure after lock acquisition unlocks the source inode. The destination
parent lock remains owned by the caller.

The ``I_LINKABLE`` transition occurs only after filesystem callback success and
while the source inode remains locked. Notification suppression consumes the
injected action and leaves the successful result unchanged.

Risk and reopening conditions
-----------------------------

A wrong source inode lock can race an unlink, link-count change, or temporary
file transition. A wrong eligibility check can create a link to an
unrepresentable, immutable, cross-superblock, or deleted object. A wrong
delegation order can publish a link while a lease transition is unresolved.
A wrong cleanup path can leave the source inode locked.

Reopen this boundary if hard-link eligibility, idmap rules, inode state and
lock classes, LSM or lease ordering, filesystem callback signatures,
``I_LINKABLE`` semantics, or fsnotify ordering change.
