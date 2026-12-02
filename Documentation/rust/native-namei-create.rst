.. SPDX-License-Identifier: GPL-2.0

Native name creation
====================

Introduction
------------

``CONFIG_RUST_NAMEI_CREATE`` selects native Rust for named-object creation.
Rust directly defines ``start_creating()``, ``start_creating_killable()``,
``start_creating_noperm()``, ``start_creating_dentry()``, and
``vfs_create()``.

The native build excludes the corresponding C implementations. C fallback and
C-only configurations retain the complete C implementations.

Ownership boundary
------------------

Rust owns these decisions:

* Creation lookup with or without a directory search permission check.
* Blocking and killable parent inode lock acquisition.
* Child lookup and parent unlock when the child lookup fails.
* Parent and child identity, hash state, and positive-state validation.
* Dentry reference acquisition for direct creation.
* Creation permission validation against the final dentry.
* Missing filesystem create callback rejection.
* Umask, set-group-ID, permission-mask, and regular-file type preparation.
* LSM creation hook ordering.
* Directory delegation break and retry state.
* Filesystem create callback dispatch.
* Success-only ``fsnotify_create()`` delivery.
* Every error, unlock, rollback, and successful return path.

C retains these primitives:

* Dentry, inode, qstr, mount idmap, and delegated-inode layouts.
* Inode locking and nested parent-lock classes.
* Dentry lookup, hash checks, identity checks, and reference operations.
* Directory permission checks and inode field access.
* VFS mode conversion.
* LSM, lease, filesystem callback, and fsnotify calls.
* The complete fallback implementation.

The helper ABI is in ``include/linux/namei-create-rust.h``.

Lookup entries
--------------

``start_creating()`` first validates the name and directory search permission.
It then takes the parent inode write lock with ``I_MUTEX_PARENT`` and performs
an exclusive creation lookup.

``start_creating_killable()`` uses the same ordering and performs a killable
parent lock acquisition. A pending or delivered fatal signal returns
``-EINTR`` before the child lookup.

``start_creating_noperm()`` skips directory search permission checking while
retaining name validation, parent locking, and child lookup.

All three entries return a referenced dentry with the parent lock held. A child
lookup error releases the parent lock before returning the error pointer.

Direct dentry validation
------------------------

``start_creating_dentry()`` takes the parent lock and returns ``-EINVAL`` when
any of these conditions is true:

* The parent inode is marked dead.
* The child does not belong to the supplied parent.
* The child is not hashed.

A positive child returns ``-EEXIST``. A valid negative child receives one
additional dentry reference and keeps the parent lock.

Filesystem creation
-------------------

``vfs_create()`` preserves this sequence:

1. Validate permission for the final dentry.
2. Reject a parent without a filesystem create callback with ``-EACCES``.
3. Prepare the regular-file mode.
4. Run the LSM creation hook.
5. Break a directory delegation.
6. Invoke the filesystem create callback.
7. Emit ``fsnotify_create()`` only after callback success.

Permission, callback, security, delegation, and filesystem failures return
without notification. The caller retains responsibility for ending the
creation operation and releasing its parent lock.

Focused KUnit
-------------

``CONFIG_NAMEI_CREATE_KUNIT_TEST`` enables
``lib/tests/test_namei_create.c``.

Native, KASAN, and PREEMPT_RT lockdep runs execute six cases:

* Permission-checked, killable, and no-permission creation lookups.
* Existing-name and invalid-name behavior.
* Valid, positive, unhashed, wrong-parent, and dead-directory dentries.
* Successful, existing-name, absent-callback, and callback-failure creation.
* Single-failure injection at all ten creation stages.
* Notification suppression after an injected notification failure.
* Four workers that create independent names concurrently.

Fallback and C-only runs execute the four behavior cases that do not require
native failure injection.

The matrix covers Native, fallback, C-only, generic KASAN, and PREEMPT_RT with
``PROVE_LOCKING`` at SMP1 and SMP4. Each native and diagnostic run passed six
of six cases. Each fallback and C-only run passed four of four cases. The
concurrent case completed 32 creates through four kernel threads.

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

No ``rust_helper_namei_create_*`` symbol and no Rust test entry appears in
``Module.symvers``. Direct object inspection shows no C wrapper or tail-call
adapter for a Rust entry.

Rustfmt, Native and production Clippy, Rustdoc, targeted ``W=1`` builds, full
HTML documentation generation, changed-hunk clang-format, strict checkpatch,
and ``git diff --check`` pass.

Failure handling
----------------

A permission or parent-lock failure returns before child lookup. A child lookup
failure releases the parent lock. A dentry validation failure releases the
parent lock without acquiring a child reference.

``vfs_create()`` does not release the caller's parent lock. Each failure stage
returns before later hooks or callbacks run. A notification injection consumes
the injected action after a successful filesystem callback and leaves the
creation result unchanged.

Risk and reopening conditions
-----------------------------

A wrong lock state can deadlock directory operations or expose an unlocked
dentry. A wrong child reference can return an unhashed or unrelated dentry. A
wrong mode or security order can grant excessive permissions or bypass an LSM
decision. A wrong delegation or callback order can create an object while a
lease transition is unresolved. A wrong notification order can report an
object that was not created.

Reopen this boundary if creation lookup flags, parent lock classes or killable
semantics, dentry validation rules, mode preparation, LSM or lease ordering,
filesystem create signatures, fsnotify ordering, or delegated-inode lifetimes
change.
