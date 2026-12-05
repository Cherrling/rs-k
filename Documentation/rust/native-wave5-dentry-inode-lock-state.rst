.. SPDX-License-Identifier: GPL-2.0

Wave 5 dentry and inode-lock state
==================================

Scope
-----

This package moves dentry inode accessors, dentry type tests, and exclusive
inode-lock wrappers into native Rust. It is the seventh production package in
Stage E of Wave 5.

The package adds ``CONFIG_RUST_DENTRY_INODE_LOCK_STATE`` as a Rust suboption.
The option depends on ``CONFIG_RUST`` and defaults to enabled. The original C
inline definitions remain complete when the option is disabled or Rust is
unavailable.

Direct entries
--------------

The package moves these production entries:

* ``d_inode()``.
* ``d_inode_rcu()``.
* ``d_is_negative()``.
* ``d_is_positive()``.
* ``inode_lock()``.
* ``inode_unlock()``.
* ``inode_trylock()``.
* ``inode_is_locked()``.

Built-in callers enter the Rust bodies directly when the option is enabled.
Fallback and C-only configurations retain the original C inline definitions.

Module ABI
----------

These entries were static inline functions and had no symbol ABI. Built-in
callers select external Rust definitions when the option is enabled.

Loadable modules select the original inline C definitions. This keeps existing
and newly built modules free of new symbol imports. A proprietary module that
calls all eight entries builds against native, fallback, C-only, KASAN,
PREEMPT_RT, and production configurations. It imports none of the eight entry
symbols.

Rust ownership
--------------

Rust owns these production decisions:

* Normal dentry inode pointer selection.
* Read-once dentry inode pointer selection.
* Dentry entry-type mask comparison.
* Negative classification for the miss entry type.
* Positive classification for every non-miss entry type.
* Exclusive inode-lock acquisition.
* Exclusive inode-lock release.
* Trylock result propagation.
* Shared or exclusive lock-held inspection.
* Test-only trylock failure injection.

The dentry accessors and type tests have Rust function bodies. The inode-lock
entries are wrappers around retained `i_rwsem` primitives and contain the
production selection and trylock failure decision.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Dentry and inode layouts.
* Dentry flag and RCU inode field access.
* Inode `i_rwsem` implementation.
* Exclusive write lock, unlock, trylock, and lock-held inspection primitives.
* Filesystem callbacks and all unrelated VFS state.
* Export metadata and the complete inline fallback.

The helpers read one field, apply one retained read primitive, or invoke one
rwsem operation. They do not choose a public entry result or forward an entry
to an obsolete C body.

Dentry state
------------

``d_inode()`` returns the inode stored in the dentry's inode field.
``d_inode_rcu()`` uses the retained read-once access for the same field.

``d_is_negative()`` masks ``d_flags`` with ``DCACHE_ENTRY_TYPE`` and compares
the result with ``DCACHE_MISS_TYPE``. ``d_is_positive()`` returns true for
every non-miss entry type.

The positive test intentionally treats whiteouts as positive because the
original helper only excludes the miss type. The focused tests cover miss,
regular, and whiteout entries to preserve that behavior.

Inode locks
-----------

``inode_lock()`` acquires the exclusive write side of ``i_rwsem``.
``inode_unlock()`` releases the exclusive write side.
``inode_trylock()`` returns the retained trylock result. ``inode_is_locked()``
reports whether either a shared or exclusive lock is held.

The wrapper leaves lock ordering, wait behavior, reader preference, PREEMPT_RT
handling, and lockdep state to the retained rwsem implementation.

Failure behavior
----------------

A focused test checkpoint can force ``inode_trylock()`` to return zero before
the retained primitive runs. The inode remains unlocked and a later normal
trylock succeeds.

The injection is task-scoped and compiled only for the KUnit configuration.
Production objects contain no selector and no failure branch.

Focused tests
-------------

``CONFIG_DENTRY_INODE_LOCK_STATE_KUNIT_TEST`` adds the
``dentry_inode_lock_state`` suite. Common cases cover dentry miss, regular,
and whiteout state, normal and read-once inode access, exclusive lock and
unlock, trylock contention, lock-held inspection, and four-worker contention.

Native cases also verify forced trylock failure and recovery. SMP1 runs skip
only the concurrency case.

Adjacent tests
--------------

The adjacent SMP4 matrix runs ``dentry_*``, ``inode_*``, ``namei_*``, and
``vfsmount_*`` suites. It covers dentry and inode lifecycle, inode allocation
and eviction, namei create, link, remove, and rename, and vfsmount lifecycle.

Validation record
-----------------

Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep use Clang and
LLD 21.1.8. All Rust builds use Rust 1.97.1. QEMU 11.1.3 runs the focused,
adjacent, and production boots.

The focused results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 3 pass, 1 skip
     - 4 pass
   * - Fallback
     - 2 pass, 1 skip
     - 3 pass
   * - C-only
     - 2 pass, 1 skip
     - 3 pass
   * - KASAN
     - 3 pass, 1 skip
     - 4 pass
   * - PREEMPT_RT with lockdep
     - 3 pass, 1 skip
     - 4 pass

The ten focused boots pass 31 cases with five expected SMP1 concurrency
skips. No focused case fails. KASAN logs contain no sanitizer report. The
PREEMPT_RT lockdep logs contain no lock dependency complaint. No focused log
contains a BUG, Oops, RCU stall, panic, or unexpected lock warning.

The twenty adjacent SMP4 boots pass 132 cases with no skips. Every selected
dentry, inode, namei, and vfsmount suite passes in every configuration.

The production image disables
``CONFIG_DENTRY_INODE_LOCK_STATE_KUNIT_TEST``. It contains no state test
object or selector. ``rust/kernel.o`` defines all eight production entries.
The proprietary header ABI module imports none of them, loads successfully,
and returns status zero.

No new production entry or helper is exported. Fallback and C-only retain the
inline definitions. The module ABI retains the original inline behavior.

Reverse disassembly shows the dentry field load, read-once helper call, entry
type mask comparisons, direct exclusive lock primitive calls, and production
trylock primitive call without a test selector.

Targeted ``W=1`` builds for the changed dcache, inode, test, and Rust objects
pass in all five configurations. The changed Rust file passes rustfmt, Clippy,
and Rustdoc. Focused Sphinx, changed-line clang-format, the Kconfig symbol
scan, and ``git diff --check`` pass.

Strict checkpatch reports no errors. It reports the expected path-change
warning because the patch adds files and lists them in ``MAINTAINERS``. It
also reports expected function-call layout checks selected by clang-format.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* Dentry, inode, or `i_rwsem` layout changes.
* The dentry entry-type mask or miss value changes.
* Negative or positive classification semantics change.
* Normal or RCU inode access changes from a field read.
* Lock acquisition, release, trylock, or lock-held primitive changes.
* Loadable modules stop using the inline fallback.
* A production entry becomes exported.
* A helper starts forwarding a production entry to C.
* Rust stops defining one of the built-in entries.
* A fallback or C-only built-in caller starts to use a native helper.
