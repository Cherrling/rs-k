.. SPDX-License-Identifier: GPL-2.0

Native dcache shrink state
==========================

Scope
-----

This package moves superblock dentry-LRU shrinking, parent-tree shrinking,
unmount teardown, eviction waiting, and invalidation ordering into native Rust.
It is the fifth production package in Stage K of Wave 6.

The package adds ``CONFIG_RUST_DCACHE_SHRINK_STATE`` as a Rust suboption. The
option depends on the native dentry lifecycle package. It defaults to enabled.
The complete C implementation remains available when the option is disabled or
Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``shrink_dcache_sb()``.
* ``shrink_dcache_parent()``.
* ``shrink_dcache_for_umount()``.
* ``d_invalidate()``.

Rust owns the LRU walk loop, unused-dentry selection, persistent-reference
removal, shrink-list creation, victim waiting, unmount root traversal,
secondary-root traversal, mount detachment, and invalidation ordering.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Dentry, superblock, completion, shrink-list, LRU, mount, and inode layouts.
* Dentry and superblock locks, secondary-root locking, and RCU sections.
* LRU count and walk primitives.
* Private shrink-list movement and processing.
* The dentry lifecycle kill primitive.
* Dentry reference acquisition and release.
* Mount detachment and secondary-root removal.
* Dentries-in-use diagnostics.
* The complete C fallback.

The package uses 25 narrow C helpers. Each helper exposes one layout access,
lock operation, list or LRU operation, RCU bridge, callback adapter, wait
operation, reference operation, or diagnostic. A helper must not choose the
next shrinking or invalidation step or forward a production entry to C.

Superblock LRU shrinking
------------------------

``shrink_dcache_sb()`` walks at most 1024 unused dentries into a private
shrink list. It processes that list before it checks the LRU count again. The
loop stops only when the dentry LRU is empty.

Parent-tree shrinking
---------------------

``shrink_dcache_parent()`` first collects dentries whose lockref is dead or
zero. A non-empty collection is processed before another walk starts.

Rust calls ``cond_resched()`` only after the first collection is empty. If that
collection found no candidates, shrinking is complete.

A second walk selects a dead or zero dentry that cannot be moved directly to
the shrink list. Rust holds the dentry lock before it leaves the RCU section.
For a dead lockref, Rust attaches a completion waiter only when the dentry is
not marked killed. It processes the private shrink list and then waits for the
selected victim to become invisible to the tree walk.

For a zero lockref that is not dead, Rust kills the dentry directly. A killed
dentry does not attach a new waiter because its completion point has passed.

Unmount teardown
----------------

``shrink_dcache_for_umount()`` asserts that the superblock write lock is held.
Rust removes the primary root, shrinks its tree, checks remaining children,
detaches the root, unlinks a secondary-root entry, and drops the root
reference.

Rust then checks the secondary-root list under ``s_roots_lock``. It enters an
RCU section before releasing that lock. A live secondary root receives a
reference and follows the primary-root teardown path. A dead secondary root
uses the same lockref-dead and killed-waiter rules as parent shrinking.

Invalidation
------------

``d_invalidate()`` leaves an already unhashed dentry unchanged. Otherwise Rust
drops the dentry from its hash chain and unlocks it.

A dentry with no inode returns after the drop. A positive dentry shrinks its
unused children, finds mountpoints, detaches each mount, releases each
mountpoint reference, and repeats until no submount remains. It repeats the
parent-tree shrink after it detaches at least one submount.

The no-inode test reads ``d_inode``. It does not interpret a whiteout or
fallthrough entry as an ordinary negative dentry.

Failure behavior and concurrency
--------------------------------

The native test controls observe 24 state-machine stages. The failure control
injects one entry failure for a production call and records the reached stage.

Focused tests cover parent collection, a busy child, persistent references,
superblock LRU shrinking, positive and negative invalidation, real unmount
teardown, four concurrent lookup and shrink workers, and failure recovery.

Focused tests
-------------

``CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST`` adds the
``dcache_shrink_state`` suite. The behavior cases run with the native Rust and
C implementations.

Native, KASAN, KCSAN, and PREEMPT_RT with lockdep configurations run nine
cases. Fallback and C-only configurations run eight behavior cases.

The concurrent case starts four workers. Each worker performs 2048 dentry
lookups while the main thread shrinks the same parent tree repeatedly.

ABI behavior
------------

The four production entries retain their original export classes:

* ``shrink_dcache_sb()``, ``shrink_dcache_parent()``, and
  ``d_invalidate()`` remain ordinary exports.
* ``shrink_dcache_for_umount()`` remains unexported.

The 25 helpers, four Rust test controls, C test controls, and KUnit suite
remain unexported. The automatic Rust exporter skips all four production
entries so the retained C export annotations define the exact classes.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The dentry, superblock, completion, shrink-list, LRU, mount, or inode layout
  changes.
* Dentry lock scope, secondary-root lock scope, or an RCU section changes.
* Unused-dentry selection, shrink-list processing, or rescheduling changes.
* The dead-lockref, killed-dentry, or completion-waiter rule changes.
* Primary-root or secondary-root unmount ordering changes.
* Mount discovery, mount detachment, or invalidation ordering changes.
* A production entry changes export class.
* An unexported helper or test symbol becomes exported.
* A helper starts forwarding a production entry to C.

Validation record
-----------------

The package passed the following validation on 2026-12-11.

* Native, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, and
  Production passed ``LLVM=1 W=1`` builds.
* Native, KASAN, KCSAN, and PREEMPT_RT with lockdep passed nine cases on
  SMP1 and nine cases on SMP4.
* Fallback and C-only passed eight behavior cases on SMP1 and eight behavior
  cases on SMP4.
* Adjacent dentry lifecycle passed nine cases on SMP1 and SMP4. Adjacent
  dentry and inode-lock state passed three cases plus one SMP4-only case.
  Adjacent vfsmount lifecycle passed eleven cases, and path lookup passed
  seven cases, on SMP1 and SMP4.
* Production SMP1 and SMP4 loaded the ordinary-export probes for GPL and
  proprietary modules. Both probes imported all three ordinary exports.
* A GPL module that imports ``shrink_dcache_for_umount()`` fails modpost and
  fails module loading with an unknown-symbol error.
* Native ``rust/kernel.o`` defines all four production entries.
  ``fs/dcache.o`` retains the 25 helpers and has no package production body.
* The production image excludes the package test object and test controls.
  None of the 25 helpers or four test controls is exported.
* Reverse disassembly shows that native entries call the narrow helpers and
  do not forward to a same-name C body.
* Rustfmt, Clippy, Rustdoc, changed-line clang-format, Sphinx, and
  ``git diff --check`` pass. Strict checkpatch reports zero errors, warnings,
  and checks. ``MAINTAINERS`` covers the new files.
