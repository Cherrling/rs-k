.. SPDX-License-Identifier: GPL-2.0

Wave 7 native fsnotify group state
==================================

Scope
-----

This package closes filesystem notification group allocation, queue
shutdown, destruction order, reference ownership, and asynchronous
notification setup.
``CONFIG_RUST_FSNOTIFY_GROUP_STATE`` depends on ``RUST``,
``RUST_FSNOTIFY_EVENT_STATE``, and ``FSNOTIFY``.
It selects direct Rust definitions for six production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these six production entries:

* ``fsnotify_alloc_group()``
* ``fsnotify_group_stop_queueing()``
* ``fsnotify_destroy_group()``
* ``fsnotify_get_group()``
* ``fsnotify_put_group()``
* ``fsnotify_fasync()``

``fsnotify_alloc_group()`` and ``fsnotify_put_group()`` keep their existing
GPL-only exports through C metadata.
The other four entries remain unexported.
The 23 helpers, ten KUnit controls, and KUnit object symbols receive no
module export.

Rust ownership
--------------

Rust owns allocation policy, allocation admission and rollback, initialization
order, reference transitions, final-destroy selection, shutdown publication,
mark and user-wait ordering, event flushing, overflow dispatch, asynchronous
notification result conversion, rollback, and completion.

C retains filesystem notification group, operation, event, file, lock, list,
waitqueue, reference, memory-control, and asynchronous notification layouts.
C also retains allocation, reference, atomic, lock, wait, mark, callback,
memory-control, mutex-destruction, and asynchronous helper primitives.
C retains every original implementation for Fallback, non-direct KASAN, and
C-only configurations.
No C production entry forwards one of the six selected entries to Rust.

Group allocation and initialization
-----------------------------------

``fsnotify_alloc_group()`` selects ``GFP_KERNEL_ACCOUNT`` when
``FSNOTIFY_GROUP_USER`` is present and selects ``GFP_KERNEL`` otherwise.
Rust requests a zeroed retained group object and returns an ``ENOMEM``
error pointer before initialization if allocation fails.

Rust sets the initial reference count to one and resets the user-wait count.
It then initializes the notification spinlock, notification list, and
notification waitqueue before setting the maximum event count to ``UINT_MAX``.
Rust next initializes the mark mutex and mark list, then publishes the
operation table and the caller's flags.

Allocation failure and rollback run before the group is usable.
An injected progress failure after allocation frees the allocated object
before returning the error pointer.
Normal allocation records completion only after every retained initializer
has run.

Shutdown, destruction, and final release
----------------------------------------

``fsnotify_group_stop_queueing()`` takes the retained notification spinlock,
publishes ``shutdown`` as true, and releases the lock.
Rust does not publish shutdown outside that lock.

``fsnotify_destroy_group()`` first stops queueing.
Rust then clears every mark owned by the group, waits for the group's
user-wait count to reach zero, waits for mark destruction to finish, and
flushes all remaining notifications.
A mark may be released by the mark worker while the user wait is still
pending.
Destruction remains blocked until both conditions clear, and flushing runs
only after mark destruction finishes.

Rust reads the retained overflow event after the flush.
If an overflow event exists, Rust asks the earlier event-state boundary to
free that event.
Rust finally drops the lifecycle reference through the same put path used by
ordinary group callers.

``fsnotify_get_group()`` increments the live reference count.
``fsnotify_put_group()`` decrements one owned reference and performs final
destruction only when that decrement reaches zero.
Final destruction calls the optional group-private release callback, releases
the memory-control reference, destroys the mark mutex, and frees the group
storage in that order.

Asynchronous notification setup
-------------------------------

``fsnotify_fasync()`` obtains the group registered through the retained file
private-data boundary and applies the retained asynchronous helper to the
group's asynchronous state.
Rust converts every nonnegative helper result to zero and every negative
result to ``-EIO``.
Failure injection at entry or progress returns ``-EIO`` before the helper
touches the file or group.

Retained C helpers and fallback
-------------------------------

The package adds 23 narrow helpers in ``fs/notify/group.c`` under the
``rust_helper_fsnotify_`` prefix.
The header ``include/linux/fsnotify-group-state-rust.h`` declares the complete
boundary.

Seven helpers retain allocation, reference, and wait state:

* ``alloc()`` and ``free()`` retain zeroed group allocation and release.
* ``refcount_set()``, ``refcount_inc()``, and
  ``refcount_dec_and_test()`` retain the group reference primitive.
* ``user_waits_reset()`` and ``wait_user_waits()`` retain the user-wait
  counter operation and waitqueue wait.

Nine helpers retain initialization and publication primitives:

* ``notification_lock_init()``, ``notification_list_init()``, and
  ``notification_waitq_init()`` initialize retained notification storage.
* ``mark_mutex_init()`` and ``marks_list_init()`` initialize retained mark
  storage.
* ``set_max_events()``, ``set_ops()``, ``set_flags()``, and
  ``set_shutdown()`` publish retained group fields.

Six helpers retain teardown primitives:

* ``clear_marks()`` and ``wait_marks_destroyed()`` retain mark clearing and
  mark-worker completion.
* ``overflow_event()`` retains access to the overflow-event field.
* ``free_priv()``, ``memcg_put()``, and ``mutex_destroy()`` retain the optional
  private-data callback, memory-control release, and mutex destruction.

One helper retains asynchronous state:

* ``fasync()`` obtains the group from the file and applies ``fasync_helper()``.

The package reuses the earlier event-state lock, unlock, notification-flush,
and event-callback interfaces.
Those retained interfaces are outside the 23 package helpers.
No new helper selects an allocation policy, initialization order, reference
decision, shutdown placement, wait order, destruction order, overflow
decision, error conversion, or completion order.
The 23 production helpers are absent from Fallback, non-direct KASAN, and
C-only builds.

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all six entries.
C-only builds no Rust migration object.
The original GPL-only export directives for ``fsnotify_alloc_group()`` and
``fsnotify_put_group()`` remain unchanged.
All production helpers, ten package test controls, and package KUnit symbols
remain unexported.

KUnit, failure, and isolation
-----------------------------

The package adds ten KUnit cases in
``lib/tests/fsnotify_group_state_kunit.c``.
The following seven common cases exercise both the complete C implementation
and the native Rust implementation:

* Allocation initializes empty notification and mark state and selects the
  expected allocation policy.
* Reference acquisition and release retain the group until the final owner
  drops it.
* Stopping the queue publishes shutdown without leaving the notification lock
  held.
* Destruction clears marks, flushes queued events, frees overflow before flush
  release, and invokes final release in order.
* Destruction remains blocked while user waits or mark destruction is pending,
  then completes flush, overflow release, and final destruction.
* Asynchronous setup registers, repeats, and removes the group's fasync entry.
* Four coordinated workers acquire and release references before the final
  release.

The three native-only cases cover:

* Direct observation of all six entries, including entry, progress, and
  completion stages and the retained operation order.
* A complete six-entry by two-stage failure matrix.
  Each entry and progress failure consumes the injection, records rollback,
  suppresses completion, and returns before an unsafe argument dereference or
  live side effect.
* Nonnegative and negative asynchronous helper result conversion together
  with its retained trace.

Failure injection runs only in the native Rust implementation.
Rust adds ten focused KUnit controls with the prefix
``rust_fsnotify_group_test_``.
These controls live outside the 23 production helpers and are absent from
Production, Fallback, and C-only builds.
The KUnit object is ``lib/tests/fsnotify_group_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

The suite uses real anonymous-inode files, inode-attached fsnotify marks,
actual mark clearing and destruction work, kthread references, and retained
waitqueue and asynchronous paths.
It does not claim a live inotify or fanotify backend session.
The matrix covers allocation, initialization, references, queue shutdown,
destruction waits and order, overflow release, asynchronous setup, four-worker
concurrency, failure injection, rollback, operation order, KASAN, KCSAN,
PREEMPT_RT with lockdep, and full startup.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed the 10-case
suite at SMP1 and SMP4.
The eight starts select 80 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
KCSAN runs with ``nohz=off``.
Native also passes six consecutive final-source SMP4 stress starts with 60
selected cases.

Temporary Fallback, C-only, and non-direct KASAN configurations passed the
seven common cases at SMP1 and SMP4.
The six starts select 42 cases.
Every case passes without a failure, skip, or runtime diagnostic.
The final Fallback, C-only, and non-direct KASAN configurations restore KUnit
to disabled.

An adjacent Native tree enables the current package, fsnotify event state,
file lifecycle, fd/file RCU state, dentry lifecycle, dcache shrink, file lock,
inode lifecycle, inode shrink, dentry/inode lock, superblock lifecycle and
synchronization, vfsmount lifecycle, path lookup, open entry, mount namespace,
unmount propagation, VFS I/O, and eventpoll ready-list suites.
Nineteen categorized SMP4 starts cover 19 unique suites and 171 case
instances.
Every selected case passes without a failure, skip, or runtime diagnostic.
The tree has no standalone inotify, fanotify, fasync, or anonymous-inode KUnit
suites; the current suite and the selected event, file, mark-owner, mount, and
VFS suites cover those adjacent paths.

Build, object, and export evidence
----------------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
The selected final build logs report no compiler warning or error.
The final KUnit-enabled build image numbers are Native 51, KASAN Native 36,
KCSAN 37, and PREEMPT_RT 35.
The final Fallback, C-only, non-direct KASAN, and Production image numbers are
31, 30, 28, and 26.
The sixteen KUnit-disabled startup images are Native 47, Fallback 30,
C-only 29, KASAN 26, KASAN Native 32, KCSAN 33, PREEMPT_RT 31, and
Production 24.
Every startup check reached exactly one expected missing-root panic and no
unexpected runtime diagnostic.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all six entries.
Their C ``fs/notify/group.o`` object defines none of the entries and retains
exactly 23 helpers.
Fallback and non-direct KASAN C objects retain all six complete
implementations and define no package helpers.
C-only retains all six complete implementations and no package helpers and
has no Rust migration object.
The final object audit covers eight classes and 48 entry instances.

The final KUnit isolation audit finds the exact ten Rust controls and one
``lib/tests/fsnotify_group_state_kunit.o`` object only in Native, KASAN Native,
KCSAN, and PREEMPT_RT.
Production, Fallback, non-direct KASAN, and C-only contain neither the
controls nor the linked object.

KASAN full-image links use the 4096-byte compatibility override only because
an unrelated existing ``vfs_coredump()`` frame exceeds the normal 2048-byte
limit.
KASAN fallback and KASAN Native separately rebuild package Rust and C objects
under the normal 2048-byte limit.
Every rebuilt object matches its saved final-image object byte for byte.

The eight final ``vmlinux.symvers`` and ``Module.symvers`` sets retain only
the existing GPL-only exports for ``fsnotify_alloc_group()`` and
``fsnotify_put_group()``.
The four unexported entries, 23 helpers, and ten test controls receive no
export.
Four external-module probes run against final Production.
The GPL probe resolves both GPL-only entries and builds.
The non-GPL probe is rejected for using both GPL-only entries.
The unexported-entry probe is rejected for all four non-exported symbols.
The helper probe references all 23 helpers and is rejected by modpost.

Final disassembly contains one non-empty body for each entry in every
configuration class.
The Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production classes contain 651, 168, 178, 448, 1006, 651, 651, and 128
instructions across their six entries.
All 48 entry instances contain at least one instruction.

Static validation evidence
--------------------------

Rustfmt passes the final Rust source.
Changed-hunk ``clang-format`` and direct checks on the new C header and KUnit
source pass.
The eight final C objects and five final Rust objects rebuilt after the last
format-only change are byte for byte identical to their preceding objects.
The four KUnit objects contain new source line references after formatting and
were rebuilt and retested.
``git diff --check`` passes on the complete patch.
Strict full-patch checkpatch reports no errors, warnings, or checks.
Native focused Clippy and complete Production Clippy pass without lint
diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.

Risk: An allocation defect can choose the wrong allocation policy, publish
partially initialized locks or lists, expose an error object after allocation,
or leak storage during rollback. A reference defect can lose an owned
reference, free a live group, or run final release before the last owner
leaves. A shutdown defect can publish after unlock, omit it, or accept new
queue work. A destruction defect can flush before users or mark workers are
gone, free overflow through the wrong path, reverse callback and storage
release, or drop the lifecycle reference twice. An asynchronous defect can
resolve the wrong group, leak or duplicate the fasync entry, or return a raw
helper error. A helper or fallback defect can hide an entry body, duplicate
ownership, leak an export, or move a Rust-owned decision into C.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, retained helper, helper prefix, or export class
  changes.
* The notification group, operation, event, file, lock, list, waitqueue,
  reference, memory-control, or asynchronous layout changes.
* Allocation policy, initialization order, rollback, reference ownership,
  final-destroy selection, shutdown publication, mark and user-wait order,
  flush order, overflow dispatch, or asynchronous result conversion changes.
* A retained event-state lock, flush, callback, or fallback boundary changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object,
  disassembly, static, or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, lock, list,
waitqueue, reference, memory-control, callback, asynchronous, or fallback body
without an opaque projection or unguarded shared access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all six entries, preserve the export classes, keep
the 23 helpers and documented KUnit isolation as the complete new C boundary,
retain complete Fallback, non-direct KASAN, and C-only implementations, and
pass the symbol, disassembly, ABI, focused, adjacent, diagnostic,
documentation, lint, and startup gates.
