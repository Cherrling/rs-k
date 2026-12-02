.. SPDX-License-Identifier: GPL-2.0

Native truncate and metadata commit
===================================

Introduction
------------

``CONFIG_RUST_TRUNCATE_METADATA`` selects native Rust for truncate and
metadata commit. Rust directly defines ``do_truncate()`` and
``notify_change()``.

The native build excludes the corresponding C production implementations.
C fallback and C-only configurations retain the complete C implementations.

Ownership boundary
------------------

Rust owns these decisions:

* Negative truncate length rejection.
* Truncate attribute construction and attached-file selection.
* Suid, sgid, and file-capability privilege removal.
* Killable inode lock acquisition and release order.
* Metadata permission validation.
* Symbolic-link mode rejection.
* Security-flag invalidation for set-id mode changes.
* Current-time selection and timestamp normalization.
* Required privilege-removal callback ordering.
* Set-id cleanup and no-op attribute detection.
* User and group mapping validation.
* Security setattr and delegation-break ordering.
* Filesystem setattr callback selection.
* Filesystem notification and post-setattr ordering.
* Every validation, rejection, callback, and rollback path.

C retains these primitives:

* Inode, dentry, idmap, attribute, file, and delegated-inode layouts.
* Inode locking and lock-state diagnostics.
* Permission, capability, timestamp, and idmapping helpers.
* Security, delegation, filesystem, and notification callbacks.
* Simple-filesystem setattr behavior.
* Ordinary export metadata for ``notify_change()``.
* The complete fallback implementations.

The helper ABI is in ``include/linux/truncate-metadata-rust.h``.

Truncate sequence
-----------------

``do_truncate()`` preserves this sequence:

1. Reject a negative requested length.
2. Build an ``ATTR_SIZE`` request with caller-supplied time attributes.
3. Attach the optional file and its ``ATTR_FILE`` marker.
4. Query required suid, sgid, and privilege removal.
5. Add the kill mask and ``ATTR_FORCE`` to the request.
6. Acquire the inode write lock with a killable wait.
7. Commit the request through ``notify_change()``.
8. Release the inode write lock on every return path.

The lock guard is dropped after a successful or failed metadata commit.
Failure injection after a successful commit still releases the lock before
returning the injected error.

Metadata sequence
-----------------

``notify_change()`` requires the caller to hold the affected inode write lock.
It preserves this sequence:

1. Warn if the inode write lock is absent.
2. Run generic attribute permission checks.
3. Reject symbolic-link mode changes.
4. Clear ``S_NOSEC`` when a set-id mode could be installed.
5. Read one current timestamp for the complete request.
6. Normalize supplied atime, ctime, and mtime values.
7. Run the security privilege-removal check.
8. Remove an unneeded ``ATTR_KILL_PRIV`` request.
9. Preserve the original set-id and explicit-mode conflict check.
10. Convert kill-suid and kill-sgid requests into mode updates.
11. Return immediately when only harmless kill markers remain.
12. Validate target user and group mappings.
13. Reject existing inode user or group values that cannot be mapped.
14. Run the inode setattr security hook.
15. Break a conflicting delegation unless ``ATTR_DELEG`` is set.
16. Dispatch to the filesystem setattr callback or ``simple_setattr()``.
17. Send filesystem change notifications after a successful callback.
18. Run the post-setattr security hook after notification.

The timestamp order follows the original implementation. The current time is
computed once before per-field normalization. Supplied timestamps are
truncated to the filesystem granularity. Unspecified timestamps use the same
computed value.

Set-id handling
---------------

The original mode is sampled before any requested mode update. A kill-suid or
kill-sgid request tests that original mode, then converts the request into an
explicit mode update only when the corresponding bit is set.

A request that contains only kill markers with no matching set-id bit returns
success without a security or filesystem callback. The original
set-id-plus-explicit-mode conflict remains a fatal kernel invariant.

Focused KUnit
-------------

``CONFIG_TRUNCATE_METADATA_KUNIT_TEST`` enables
``lib/tests/test_truncate_metadata.c``.

Native, KASAN, and PREEMPT_RT lockdep runs execute seven cases:

* File growth and shrink with an attached file.
* Negative-length rejection and unchanged size.
* Mode commit and harmless kill-marker no-op handling.
* Suid and sgid cleanup.
* Supplied atime and mtime normalization.
* Failure injection at all 28 decision and callback-failure stages.
* Four workers that each complete four concurrent truncate cycles.

Fallback and C-only runs execute the six behavior cases that do not require
native failure injection.

Validation
----------

Native focused KUnit passed 7 of 7 cases at SMP1 and SMP4. Fallback and C-only
configurations passed 6 of 6 behavior cases at both CPU counts. Native KASAN
and PREEMPT_RT with ``PROVE_LOCKING`` passed all seven cases at SMP1 and SMP4.

Native, fallback, and C-only production boots used ``kunit.enable=0``. Every
SMP1 and SMP4 image reached the expected missing-root-filesystem panic without
an unexpected warning, BUG, Oops, KASAN report, or lockdep report.

Targeted Clippy, Rustdoc, ``W=1``, Rustfmt, clang-format, Sphinx, and
``git diff --check`` passed. Strict checkpatch reports zero errors. It reports
one ``AVOID_BUG`` warning for the helper that preserves the original internal
``BUG()`` contract. This check is retained because replacing the already
unreachable invariant failure with recovery code would change behavior. The
focused boots reported no failed case.

Symbol ownership
----------------

Native ``rust/kernel.o`` defines ``do_truncate()`` and ``notify_change()``.
Native ``fs/open.o`` leaves ``do_truncate()`` undefined. Native
``fs/attr.o`` leaves ``notify_change()`` undefined and retains only its
ordinary export metadata.

Fallback and C-only objects define both functions in C. ``do_truncate()`` is
not exported. ``notify_change()`` retains an ordinary ``EXPORT_SYMBOL()``
entry. No ``rust_helper_truncate_*`` or Rust test symbol appears in
``vmlinux.symvers``.

Failure handling
----------------

Truncate refuses negative sizes before building an attribute request. A
privilege query failure returns before the inode lock is acquired. A lock
failure returns without an unlock. Once locked, the Rust guard releases the
inode on every metadata path.

Metadata commit returns before the filesystem callback when permission,
mapping, security, or delegation validation fails. Filesystem notification
and the post-setattr hook run only after a successful callback. A callback
failure does not emit a successful metadata notification.

Risk and reopening conditions
-----------------------------

This boundary changes file size and persistent metadata. A wrong timestamp
order can expose stale timestamps. A wrong set-id transition can retain
privilege bits. A wrong mapping check can write invalid owners. A wrong
delegation or callback order can permit stale cached attributes.

Reopen this boundary if attribute flags, timestamp granularity, set-id
semantics, idmapping, delegation, security hooks, filesystem setattr
callbacks, notification policy, or inode locking changes.
