.. SPDX-License-Identifier: GPL-2.0

Native fsnotify notification-queue state
========================================

Scope
-----

This package moves fsnotify cookie allocation, event destruction, queue
insertion, overflow selection, merge dispatch, shutdown admission, removal,
peeking, and group flushing into native Rust. It is the fourth production
package in Stage K of Wave 6.

The package adds ``CONFIG_RUST_FSNOTIFY_EVENT_STATE`` as a Rust suboption.
The option depends on the native splice package. It defaults to enabled.
The complete C implementation remains available when the option is disabled
or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``fsnotify_get_cookie()``.
* ``fsnotify_destroy_event()``.
* ``fsnotify_insert_event()``.
* ``fsnotify_remove_queued_event()``.
* ``fsnotify_peek_first_event()``.
* ``fsnotify_remove_first_event()``.
* ``fsnotify_flush_notify()``.

Rust owns cookie increment, shutdown admission, overflow replacement and
deduplication, merge selection, queue length transitions, tail publication,
insert callback order, waitqueue wake order, SIGIO delivery order, event
destruction, removal diagnostics, and flush ownership transfer.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Fsnotify group, event, backend operations, waitqueue, and fasync layouts.
* The notification spinlock and locked-state assertion.
* Queue length and maximum-event access.
* Notification list emptiness, tail insertion, first-entry selection, and
  initialized removal.
* Overflow-event identity and queued-event tests.
* Merge, insert, and backend free callback invocation.
* Waitqueue wakeup, fasync delivery, and SIGIO selection.
* The complete C fallback.

The package uses 20 narrow C helpers. Each helper exposes one layout access,
lock operation, list operation, callback invocation, wait operation, or
signal operation. A helper must not select the next production
state-machine step or forward a production entry to C.

Cookie and insertion state machine
----------------------------------
``fsnotify_get_cookie()`` increments a Rust atomic counter and returns the
wrapped result. The entry remains GPL-only.

``fsnotify_insert_event()`` acquires the notification lock before it checks
shutdown. A shut-down group unlocks and returns ``2``.

For a live group, Rust selects the overflow path when the input is the
overflow event or the queue has reached its maximum. The overflow event is
queued only once. A second overflow insertion unlocks and returns ``2``.

A non-overflow event uses the merge callback only when the queue is not
empty and a callback exists. A non-zero merge result unlocks and returns that
result. A zero result transfers the event into the queue.

Rust increments the queue length, publishes the event at the tail, calls the
insert callback, and unlocks the group in that order. It wakes the waitqueue
before it sends SIGIO.

Removal and teardown
--------------------

``fsnotify_remove_queued_event()`` and ``fsnotify_peek_first_event()``
assert that the notification lock is held. Removal initializes the event list
node and decrements the queue length.

``fsnotify_remove_first_event()`` returns a null pointer for an empty queue.
Otherwise it removes and returns the first event while it holds the
notification lock.

``fsnotify_destroy_event()`` ignores null and overflow events. If an event
still appears queued, Rust acquires the notification lock, reports the
invariant violation, unlocks, and then transfers the event to the backend
free callback.

``fsnotify_flush_notify()`` removes one event, unlocks, destroys the event,
and reacquires the lock for each queue entry. This preserves the C rule that
backend destruction never runs under the notification lock.

Failure behavior and concurrency
--------------------------------

The native test controls observe 25 state-machine stages. Each stage can
simulate an ``ENOMEM`` failure and record whether the production path reached
it.

Focused tests cover cookie ordering, empty queue removal, insertion order,
merge rejection, overflow deduplication, shutdown admission, a real
waitqueue wake, flush ordering, four concurrent workers, and injected failure
recovery.

Focused tests
-------------

``CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST`` adds the
``fsnotify_event_state`` suite. The behavior cases run with the native Rust
and C implementations.

Native, KASAN, KCSAN, and PREEMPT_RT with lockdep configurations run ten
cases. Fallback and C-only configurations run nine behavior cases.

The source tree has no focused upstream fsnotify, inotify, or fanotify KUnit
suite at this revision. Adjacent validation therefore uses a static
userspace probe. The probe creates a tmpfs, receives an inotify event through
the real syscall path, and receives a fanotify event through the real
mount-mark path.

ABI behavior
------------

The seven production entries keep their original export classes:

* ``fsnotify_get_cookie()`` remains GPL-only.
* The other six entries remain unexported.

The 20 helpers, five Rust test controls, C test controls, and KUnit suite
remain unexported. The automatic Rust GPL exporter skips all seven
production entries so the retained C export annotation defines the exact
class.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The fsnotify group, event, backend operations, waitqueue, or fasync layout
  changes.
* Notification lock scope, queue length transition, tail publication, or
  first-event selection changes.
* Cookie ordering, shutdown admission, overflow replacement, or overflow
  deduplication changes.
* Merge callback selection, insert callback order, wake order, or SIGIO order
  changes.
* Event destruction, queued-event diagnostics, or flush ownership transfer
  changes.
* A production entry changes export class.
* An unexported helper or test symbol becomes exported.
* A helper starts forwarding a production entry to C.

Validation record
-----------------

The package passed the following validation on 2026-12-11.

* Native, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, adjacent,
  and Production passed ``LLVM=1 W=1`` builds.
* Native, KASAN, KCSAN, and PREEMPT_RT with lockdep passed ten cases on SMP1
  and ten cases on SMP4.
* Fallback and C-only passed nine behavior cases on SMP1 and nine behavior
  cases on SMP4.
* The real inotify and fanotify syscall probe passed on SMP1 and SMP4.
* Production SMP1 and SMP4 loaded the GPL ABI module and completed the vfork
  probe.
* A GPL module imports ``fsnotify_get_cookie()``. Modpost rejects a
  proprietary use of that GPL-only entry.
* A GPL module that references all six unexported entries fails modpost and
  fails module loading with six unknown-symbol errors.
* Native ``rust/kernel.o`` defines all seven production entries.
  ``fs/notify/notification.o`` retains the 20 helpers and has no package
  production body.
* The production image excludes the package test object and test controls.
* Reverse disassembly shows that native entries call the narrow helpers and
  do not forward to a same-name C body.
* Rustfmt, Clippy, Rustdoc, changed-line clang-format, Sphinx, and
  ``git diff --check`` pass. Strict checkpatch reports zero errors, warnings,
  and checks. ``MAINTAINERS`` covers the new files.
