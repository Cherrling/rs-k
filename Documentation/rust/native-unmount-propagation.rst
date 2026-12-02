.. SPDX-License-Identifier: GPL-2.0

Native unmount and propagation
==============================

Introduction
------------

``CONFIG_RUST_UNMOUNT_PROPAGATION`` selects native Rust for path-level
unmount and mount-tree propagation teardown. Rust directly defines
``path_umount()`` and ``umount_tree()``.

The native build excludes the corresponding C production implementations.
C fallback and C-only configurations retain the complete C implementations.

Ownership boundary
------------------

Rust owns these decisions:

* Path permission, mountpoint, namespace, and locked-mount validation.
* Forced-unmount capability validation.
* Security callback ordering.
* Expiry eligibility, race checks, and expiry-mark transitions.
* Forced-unmount notification and root remount selection.
* Namespace and mount lock order.
* Repeated namespace, locked-mount, and parent validation.
* Detach and synchronous teardown selection.
* Submount shrinking and propagation-aware busy checks.
* Mount-tree collection and unmount marking.
* Propagation-participant discovery and private-tree conversion.
* Cover selection and parent detachment order.
* Namespace mount accounting and namespace-pointer clearing.
* Detached-mount queueing and notification order.
* Every validation, expiry, busy, and teardown error path.

C retains these primitives:

* Mount, path, mount-namespace, propagation, and list layouts.
* Capability and security hooks.
* Superblock read-only remount and forced-unmount callbacks.
* Namespace, mount, and propagation locks.
* Mount tree traversal, propagation, and cover operations.
* Namespace accounting notifications and mount notification delivery.
* Dentry and mount reference release.
* The complete fallback implementations.

The helper ABI is in ``include/linux/unmount-propagation-rust.h``.

Path unmount sequence
---------------------

``path_umount()`` preserves this sequence:

1. Resolve the mount from the path without taking a new reference.
2. Check current mount-namespace capability.
3. Check that the path is mounted and belongs to the current namespace.
4. Reject a locked mount.
5. Check target-superblock capability for ``MNT_FORCE``.
6. Run the superblock unmount security hook.
7. Process ``MNT_EXPIRE`` eligibility and the two-request expiry state.
8. Run the optional forced-unmount callback.
9. Remount the current root read-only when ordinary root unmount is
   requested.
10. Acquire the namespace writer lock and mount writer lock.
11. Repeat namespace, locked-mount, and parent validation.
12. Increment the mount event sequence.
13. Detach the tree immediately for ``MNT_DETACH`` or perform synchronous
    teardown after the busy checks.
14. Release the transferred dentry and mount references without clearing the
    expiry mark.

The last reference release uses ``mntput_no_expire()``. An ordinary
``path_put()`` would clear the expiry mark and break the two-request
``MNT_EXPIRE`` contract.

Expiry handling
---------------

``MNT_EXPIRE`` rejects the current root and every combined use with
``MNT_FORCE`` or ``MNT_DETACH``. Rust then holds the mount writer lock while
it checks for child mounts and for an exact reference count of two. A mount
with a child or an extra reference returns ``-EBUSY``.

The first eligible request atomically installs the expiry mark and returns
``-EAGAIN``. The second eligible request proceeds with teardown. A concurrent
request that does not install the mark also proceeds under the normal
namespace and mount locks.

Mount-tree teardown
-------------------

``umount_tree()`` requires the mount writer lock and the exclusive namespace
lock. It preserves this sequence:

1. Unlock propagation from the requested root when propagation is enabled.
2. Traverse the requested subtree in preorder.
3. Reject any mount already marked for unmount.
4. Mark each mount and move attached mounts out of their namespace.
5. Collect the complete local tree on a temporary list.
6. Remove every collected mount from its parent child list.
7. Expand the temporary list through propagation peers when requested.
8. Convert the complete detached set to a private propagation tree.
9. Drain the list in stable order.
10. Remove each mount from expiry and namespace lists.
11. Decrement namespace accounting and publish the accounting change.
12. Clear the namespace pointer before notification.
13. Mark synchronous teardown when requested.
14. Select a cover when the parent is also unmounted and the requested policy
    requires one.
15. Detach the mount from its parent.
16. Queue the mount for namespace-unlock cleanup.
17. Queue the mount notification only after namespace removal.

The native implementation keeps the C traversal, propagation, cover, and
notification primitives. Rust owns the order in which those primitives run
and the policy that selects each transition.

Focused KUnit
-------------

``CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST`` enables
``lib/tests/test_unmount_propagation.c``.

Native, KASAN, and PREEMPT_RT lockdep runs execute eight cases:

* Ordinary tmpfs unmount and path-reference consumption.
* Busy rejection followed by lazy detach.
* Two-request expiry and expiry-mark preservation.
* Propagation from a shared mount to a peer child mount.
* Unmounted-path, root-expiry, and locked-mount rejection.
* Failure injection across 26 validation and teardown stages.
* Direct tree teardown with cover selection and synchronous-flag suppression.
* Four workers that each complete four root, mount, and unmount cycles.

Fallback and C-only runs execute the six behavior cases that do not require
native failure injection.

Validation
----------

Native focused KUnit passed 8 of 8 cases at SMP1 and SMP4. Fallback focused
KUnit passed 6 of 6 behavior cases at both CPU counts. Native KASAN and
PREEMPT_RT with ``PROVE_LOCKING`` passed all eight cases at SMP1 and SMP4.

Native, fallback, and C-only production boots used ``kunit.enable=0``. Every
SMP1 and SMP4 image reached the expected missing-root-filesystem panic without
an unexpected warning, BUG, Oops, KASAN report, or lockdep report.

Targeted Clippy, Rustdoc, ``W=1``, Rustfmt, clang-format, strict checkpatch,
Sphinx, and ``git diff --check`` passed. The focused boots reported no failed
case.

Symbol ownership
----------------

Native ``rust/kernel.o`` defines ``path_umount()`` and ``umount_tree()``.
Native ``fs/namespace.o`` defines neither symbol and leaves both undefined for
its mount namespace and mountpoint callers.

Fallback and C-only ``fs/namespace.o`` define both implementations. Neither
production entry is exported. No ``path_umount``, ``umount_tree``,
``rust_helper_unmount_*``, or Rust test symbol appears in ``vmlinux.symvers``.

Failure handling
----------------

Taking the namespace and mount locks happens only after path validation,
security, expiry policy, and the root-remount decision. Guards release the
mount lock before the namespace lock on every return path.

Detached mounts remain on the global unmounted queue until namespace unlock
can drop path references and run delayed cleanup. Rust clears the namespace
pointer before notification, so notification selection cannot use a
namespace that no longer owns the mount.

A force or expiry callback failure returns before any mount is marked. A busy
check failure leaves the collected tree attached. A propagation or cover
selection failure can leave a hidden mount or stale cover, leak a mount
reference, or corrupt namespace mount accounting.

Risk and reopening conditions
-----------------------------

This boundary directly changes visible mount topology and mount namespace
accounting. A wrong lock order can deadlock against mount or namespace
operations. A wrong expiry transition can unmount a busy path. A wrong
propagation expansion can remove an unrelated peer tree. A wrong cover or
notification order can expose stale mountpoint state.

Reopen this boundary if unmount flags, expiry semantics, mount-tree traversal,
propagation rules, cover lifetime, namespace or mount lock classes,
notification ordering, superblock remount, or mount reference release
semantics change.
