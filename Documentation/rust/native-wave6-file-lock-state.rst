.. SPDX-License-Identifier: GPL-2.0

Native file-lock state
======================

Scope
-----

This package moves POSIX file-lock testing and application, blocked-request
removal, VFS lock dispatch, and inode lock presence checks into native Rust.
It is the sixth production package in Stage K of Wave 6.

The package adds ``CONFIG_RUST_FILE_LOCK_STATE`` as a Rust suboption. The
option depends on file locking and defaults to enabled. The complete C
implementation remains available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``posix_test_lock()``.
* ``posix_lock_file()``.
* ``locks_delete_block()``.
* ``vfs_test_lock()``.
* ``vfs_lock_file()``.
* ``vfs_cancel_lock()``.
* ``vfs_inode_has_locks()``.

Rust owns conflict classification, expirable-lock retry, waiting admission,
deadlock rejection, same-owner merge, replacement, split, deferred-request
insertion, blocked-request wake and removal ordering, VFS callback dispatch,
and final lock cleanup.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* File-lock, file-lock-core, file-lock-context, inode, and file layouts.
* Per-context lock, global file-lock read lock, and global blocked lock.
* POSIX, flock, lease, and globally hashed lock lists.
* POSIX owner, conflict, expirability, expiration, and deadlock helpers.
* Lock allocation, copying, global-list insertion, deletion, and disposal.
* Waitqueue wake operations and the blocked-request chain.
* File-operation lock callbacks, diagnostics, and tracing.
* The complete C fallback.

The package declares 50 narrow helper interfaces. C defines 49 layout, lock,
list, allocation, callback, wait, wake, diagnostic, or trace helpers. The
remaining interface is a Rust-owned bridge for the C wait loop to enter the
native POSIX state machine. No helper selects conflict resolution, merge,
split, deferred admission, dispatch, or cleanup order.

POSIX test and apply
--------------------

``posix_test_lock()`` returns immediately for an inode with no lock context
or an empty POSIX list. Otherwise Rust locks the context, walks POSIX locks,
expires a conflict when requested, copies a conflicting lock, or publishes
``F_UNLCK``.

``posix_lock_file()`` obtains the context for the request type. It allocates
up to two replacement locks before entering the retry loop. A conflicting lock
causes expiration and retry, a nonblocking conflict, or insertion into the
blocked-request graph. Deadlock detection runs before deferred admission.

Rust merges adjacent or overlapping locks with the same owner and type. A
different type can replace one or more locks, trim the left or right neighbor,
or split one lock into two. Temporary locks that are not published are freed.
Deleted locks are disposed after the context lock and global read lock are
released.

Blocked removal
---------------

``locks_delete_block()`` first uses acquire ordering to check the blocker and
blocked-request list without the global lock. It takes the global blocked lock
only when removal is necessary.

Rust wakes blocked requests, unlinks the waiter, releases the blocker with
release ordering, and unlocks the global blocked lock. A request that is not
blocked returns ``-ENOENT``.

VFS dispatch
------------

``vfs_test_lock()``, ``vfs_lock_file()``, and ``vfs_cancel_lock()`` validate
the file and request relationship, dispatch an available file-operation
callback, or enter the native POSIX state machine.

``vfs_test_lock()`` converts a deferred callback result to ``-EIO``.
``vfs_inode_has_locks()`` returns false for an inode without a context and
otherwise checks both POSIX and flock lists under the context lock.

Failure behavior and concurrency
--------------------------------

The native test controls observe 28 state-machine stages. The failure control
injects an entry failure and records the reached stage.

Focused tests cover shared and exclusive locks, conflicts, adjacent merge,
split and re-merge, blocked-request removal, deadlock admission, VFS callback
dispatch, inode lock presence, failure recovery, and four concurrent workers.

Focused tests
-------------

``CONFIG_FILE_LOCK_STATE_KUNIT_TEST`` adds the ``file_lock_state`` suite.
The behavior cases run with the native Rust and C implementations.

Native, KASAN, KCSAN, and PREEMPT_RT with lockdep configurations run seven
cases. Fallback and C-only configurations run six behavior cases.

The concurrent case starts four workers. Each worker performs 512 write-lock
and unlock pairs on one inode. The workers use distinct ranges and owners.

ABI behavior
------------

The seven production entries retain their original export classes:

* ``posix_test_lock()``, ``posix_lock_file()``, and
  ``locks_delete_block()`` remain ordinary exports.
* ``vfs_test_lock()``, ``vfs_lock_file()``, ``vfs_cancel_lock()``, and
  ``vfs_inode_has_locks()`` remain GPL-only exports.

The 49 C helpers, Rust internal bridge, four Rust test controls, C test
controls, and KUnit suite remain unexported. The automatic Rust exporter
skips all seven production entries so the retained C export annotations
define the exact classes.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* A file-lock, context, inode, or file layout changes.
* Context, global read, or blocked-lock scope or ordering changes.
* POSIX owner, conflict, expiration, or deadlock semantics change.
* Deferred admission, wake, unlink, or release ordering changes.
* Merge, replacement, split, or disposal ordering changes.
* File-operation dispatch or deferred callback conversion changes.
* A production entry changes export class.
* An unexported helper or test symbol becomes exported.
* A helper starts forwarding a production entry to C.

Validation record
-----------------

The package passed the following validation on 2026-12-11.

* Native, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, and
  Production passed ``LLVM=1 W=1`` builds.
* Native, KASAN, KCSAN, and PREEMPT_RT with lockdep passed seven cases on
  SMP1 and seven cases on SMP4.
* Fallback and C-only passed six behavior cases on SMP1 and six behavior
  cases on SMP4.
* Adjacent dentry and inode-lock state passed four cases on SMP4. Adjacent
  VFS I/O passed 20 cases on SMP4.
* KASAN logs contain the known QEMU boot CPU interrupt report before the
  suite. No report names the file-lock state machine or its test.
* Production SMP1 and SMP4 loaded the ordinary probe for a proprietary
  module and the GPL probe for a GPL module. The probes imported all three
  ordinary and all four GPL-only entries.
* A module that imports the unexported POSIX bridge fails modpost. A module
  built with modpost warnings enabled fails loading with an unknown-symbol
  error.
* Native ``rust/kernel.o`` defines all seven production entries.
  ``fs/locks.o`` retains the 49 pair helpers, import references, export
  metadata, and the complete fallback.
* The production image excludes the package test object and test controls.
  None of the helpers or four test controls is exported.
* Reverse disassembly shows that native production entries call the narrow
  helpers or Rust-owned state machine and do not forward to a same-name C
  production body.
* Rustfmt, Clippy, Rustdoc, changed-line clang-format, Sphinx, and
  ``git diff --check`` pass. Strict checkpatch reports zero errors, warnings,
  and checks. ``MAINTAINERS`` covers the new files.
