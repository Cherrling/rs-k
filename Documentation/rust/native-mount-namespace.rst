.. SPDX-License-Identifier: GPL-2.0

Native mount namespaces
=======================

Introduction
------------

``CONFIG_RUST_MOUNT_NAMESPACE`` selects native Rust for mount namespace copy
and attachment. Rust directly defines ``copy_mnt_ns()`` and
``mntns_install()``.

The native build excludes the corresponding C implementations. C fallback and
C-only configurations retain the complete C implementations.

Ownership boundary
------------------

Rust owns these decisions:

* Clone, fork, and unshare flag decoding.
* The reference-only fast path when the mount namespace is shared.
* Null source rejection before any namespace state is accessed.
* Completion of the private namespace allocation error path.
* Namespace and mount lock order.
* Empty-tree clone and complete-tree copy selection.
* Unbindable, expire, and cross-user slave copy policy.
* Parallel old and new mount tree traversal.
* Namespace-binding skip selection for the copied tree.
* Private filesystem root and working-directory mount remapping.
* Namespace mount count and root publication.
* Setns capability, anonymous-namespace, and filesystem-sharing checks.
* Namespace proxy replacement and reference replacement order.
* Target root lookup and private filesystem root update.
* Every copy, install, and rollback error path.

C retains these primitives:

* Mount namespace, mount, filesystem state, namespace proxy, and path layouts.
* Namespace allocation and reference operations.
* Mount tree clone, copy, traversal, and namespace insertion.
* Namespace and mount lock acquisition and release.
* Capability checks and path lookup.
* Filesystem root and working-directory updates.
* The complete fallback implementations.

The helper ABI is in ``include/linux/mount-namespace-rust.h``.

Copy sequence
-------------

``copy_mnt_ns()`` preserves this sequence:

1. Reject a null source namespace with ``-EINVAL``.
2. Take a namespace reference when ``CLONE_NEWNS`` is absent.
3. Allocate an ordinary, non-anonymous namespace.
4. Acquire the exclusive namespace lock.
5. Select the empty-tree or complete-tree policy.
6. Add the slave flag when the target user namespace differs.
7. Clone the root mount or copy the complete mount tree.
8. Acquire the mount writer lock and tree locks for cross-user copies.
9. Publish the new tree as the namespace root.
10. Remap private filesystem paths and mount namespace membership.
11. Release replaced path references.
12. Publish the namespace into the namespace tree.

An allocation failure returns its error pointer unchanged. A later failure
records the private namespace in ``emptied_ns`` so the namespace unlock path
can reclaim it. A successful copy returns without releasing the new namespace
reference.

Complete tree traversal
-----------------------

Full copies traverse the old and new mount trees in parallel. Rust adds each
new mount to the namespace and increments ``nr_mounts`` before any path
remapping for that mount.

When the private filesystem state points at the old mount, the helper transfers
the old mount reference into temporary root or working-directory path storage.
Rust then installs a new reference to the matching copied mount. Both temporary
paths are released after traversal on every path.

Some mount namespaces contain bindings that the copy operation omits. Rust
compares root dentries and skips the complete old subtree until the traversal
aligns with the copied tree. The loop also stops safely if either traversal
ends.

Empty copies clone only the old root mount. If a private filesystem state is
present, Rust replaces its root and working directory with references to the
cloned root. The new namespace then publishes that root with a mount count of
one.

Setns sequence
--------------

``mntns_install()`` preserves this sequence:

1. Check ``CAP_SYS_ADMIN`` in the target mount namespace user namespace.
2. Check ``CAP_SYS_CHROOT`` and ``CAP_SYS_ADMIN`` in the prepared credential
   user namespace.
3. Reject an anonymous mount namespace.
4. Reject a filesystem state that another task shares.
5. Take one target namespace reference.
6. Replace and retain the old namespace proxy reference.
7. Look up the target root with ``LOOKUP_DOWN``.
8. Commit the proxy by releasing the old namespace reference.
9. Set the private filesystem working directory and root.
10. Release the temporary root path.

Every failure before commit restores the old proxy namespace and releases the
attempted target reference. A root lookup or final commit failure also releases
any acquired root path.

Focused KUnit
-------------

``CONFIG_MOUNT_NAMESPACE_KUNIT_TEST`` enables
``lib/tests/test_mount_namespace.c``.

Native, KASAN, and PREEMPT_RT lockdep runs execute seven cases:

* Reference-only fast path and reference accounting.
* Empty namespace clone with root and working-directory remapping.
* Complete namespace copy and mount count publication.
* Successful setns proxy replacement, reference replacement, and root update.
* Failure injection at all four copy stages.
* Failure injection at all seven install stages.
* Four workers that complete eight empty namespace copies each.

Fallback and C-only runs execute the five behavior cases that do not require
native failure injection.

Validation
----------

Native focused KUnit passed 7 of 7 cases at SMP1 and SMP4. Fallback and C-only
configurations passed 5 of 5 behavior cases at both CPU counts. Native KASAN
and PREEMPT_RT with ``PROVE_LOCKING`` passed all seven cases at SMP1 and SMP4.

Native, fallback, and C-only production boots used ``kunit.enable=0``. Every
SMP1 and SMP4 image reached the expected missing-root-filesystem panic without
an unexpected warning, BUG, Oops, KASAN report, or lockdep report.

Targeted Clippy, Rustdoc, ``W=1``, Rustfmt, clang-format, strict checkpatch,
Sphinx, and ``git diff --check`` passed. The focused boots reported no failed
case.

Symbol ownership
----------------

Native ``rust/kernel.o`` defines ``copy_mnt_ns()`` and ``mntns_install()``.
Native ``fs/namespace.o`` defines neither symbol and leaves
``mntns_install()`` undefined for ``mntns_operations``. Fallback and C-only
``fs/namespace.o`` define both implementations.

Neither production entry is exported. No ``copy_mnt_ns``, ``mntns_install``,
``rust_helper_mount_ns_*``, or Rust test symbol appears in
``vmlinux.symvers``. Disassembly shows direct Rust implementations in the
native object.

Failure handling
----------------

The helper layer does not own copy or install control flow. It exposes state
reads, lock operations, tree primitives, path references, and commit
primitives. Rust retains the decision and cleanup order.

Cross-user copies hold the mount writer lock before locking the new tree. The
namespace lock remains held through tree publication. Setns restores the old
proxy before releasing the attempted namespace, and releases the old proxy
only after the root lookup and commit decisions succeed.

Risk and reopening conditions
-----------------------------

A wrong copy policy can retain propagation relationships across a user namespace
boundary. A traversal mismatch can omit mounts or corrupt namespace mount
counts. A wrong path reference transfer can leak a mount or leave a private
filesystem state pointing at an old namespace.

A wrong setns rollback can publish a namespace without a valid root. A wrong
reference order can double release a namespace. A wrong capability or
filesystem-sharing check can attach a namespace to an incompatible task.

Reopen this boundary if mount copy flags, mount tree traversal, propagation
rules, namespace or mount lock classes, filesystem path updates, setns
validation, namespace proxy layout, or root lookup semantics change.
