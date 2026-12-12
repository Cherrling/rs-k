.. SPDX-License-Identifier: GPL-2.0

Native futex PI lock and unlock state
=====================================

Scope
-----

This package extends the native futex PI state machine from the atomic owner
transition to the complete production lock and unlock entries. It is the third
package in Stage M of Wave 6.

``CONFIG_RUST_FUTEX_PI_STATE`` directly defines the production
``futex_lock_pi()`` and ``futex_unlock_pi()`` entries. The complete C
implementations remain available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``futex_lock_pi()``.
* ``futex_unlock_pi()``.

For locking, Rust owns PI-state cache preparation, timer setup, key and bucket
selection, atomic owner acquisition, blocking and trylock selection, waiter
queueing, proxy-lock startup, proxy wait and cleanup, owner repair, PI unqueue,
private-hash release, fault retry, and terminal return selection.

For unlocking, Rust owns owner validation, top-waiter selection, stale-waiter
removal, rtmutex waiter validation, PI-state reference acquisition, owner
handoff, no-waiter compare-and-exchange, contention retry, page-fault retry,
and robust-unlock completion.

C retains futex keys and matching, hash buckets, queue and plist layout, PI-state
and task layout, bucket and rtmutex locks, user access, task and PI-state
references, rtmutex proxy operations, timers, wake callbacks, private-hash
references, and the complete fallback implementations. Forty-three narrow helpers
expose one key, bucket, queue, lock, timer, rtmutex, user-access, reference,
callback, or error operation each.

PI lock sequence
----------------

Rust prepares the current task's PI-state cache and a fixed timer. It resolves
the futex key, takes the bucket reference, increments the waiter count, and
locks the bucket with the PI queue.

Rust calls the native PI atomic owner entry. An atomic acquisition returns
success without queueing. A user fault releases the bucket and repairs user
access before a private or shared retry. An exiting or changed owner waits for
exit completion, reschedules, and retries. Other errors return unchanged.

A ready-to-block entry is queued before trylock evaluation. A contended trylock
repairs PI ownership and returns ``-EWOULDBLOCK``. A blocking wait takes the PI
wait lock while the bucket is held, releases the bucket, queues the rtmutex proxy
waiter, and starts the timer only after proxy enqueue.

Rust waits on the proxy lock. A failed wait performs one paired cleanup, then
reacquires the queue lock and repairs the PI owner. Every terminal path removes
the PI queue entry, releases the queue lock, drops the private-hash reference
owned by the wake side, and destroys the timer.

PI unlock sequence
------------------

Rust reads the user value and releases only a futex owned by the current task.
It resolves the key and locks the hash bucket. A top waiter with a missing or
foreign PI owner is rejected as inconsistent user state.

If the futex queue has a waiter but the rtmutex has no waiter, the waiter is
leaving. Rust assigns a private-hash reference, removes the stale queue entry,
and retries the same bucket.

For a stable waiter, Rust takes a PI-state reference while holding both the
bucket and PI wait locks. It then releases the bucket and hands ownership to the
top rtmutex waiter. The compare-and-exchange distinguishes success,
waiter-bit contention, and invalid user state. Success publishes the new owner,
unlocks the proxy mutex, releases the PI wait lock, and runs dependent wake
work.

Without a kernel waiter, Rust performs the direct TID-to-zero compare-and-
exchange. A user fault repairs access and retries. The resulting user value
selects success or a terminal contention result. Robust unlock clears the pending
robust-list owner only after the PI unlock succeeds.

Fixed waiter storage
--------------------

The kernel C definition of ``struct rt_mutex_waiter`` is not visible to
bindgen. Rust reserves 256 bytes with 16-byte alignment. C static assertions
require the real structure to fit this storage and require its alignment to remain
at most 16 bytes. A layout change that crosses either boundary stops the build.

Focused tests
-------------

``CONFIG_FUTEX_PI_OWNER_KUNIT_TEST`` adds the ``futex_pi_owner`` suite.

The suite covers:

* Uncontended PI lock and unlock.
* Deadlock, missing-owner, kernel-thread, and contended-trylock rejection.
* First-waiter and existing-PI-state attachment with handoff.
* Eight repeated PI lock and unlock cycles.
* Owner, exit-race, and atomic-update decisions.
* Native owner-state failure injection.
* Native PI-state failure injection and handoff decisions.

Native and diagnostic configurations run twelve cases. The fallback runs ten
cases because the two additional native state-machine checks are disabled.
C-only runs the eight real locking cases.

Validation
----------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust entries
     - 12 of 12
     - 12 of 12
   * - C fallback
     - Rust enabled, C entries
     - 10 of 10
     - 10 of 10
   * - C-only
     - ``CONFIG_RUST=n``
     - 8 of 8
     - 8 of 8
   * - KASAN
     - Rust entries, generic KASAN
     - 12 of 12
     - 12 of 12
   * - KCSAN
     - Rust entries, generic KCSAN
     - 12 of 12
     - 12 of 12
   * - Lockdep
     - PREEMPT_RT, PROVE_LOCKING
     - 12 of 12
     - 12 of 12

All focused runs complete the configured KUnit shutdown. The KASAN runs contain
no KASAN report, the KCSAN runs contain no race report, and the lockdep runs
contain no lock dependency warning.

Both production entries remain unexported. Symbol inspection shows both entries
in native ``rust/kernel.o``. Native ``kernel/futex/built-in.a`` defines neither
entry and retains the helper boundary. Fallback and C-only retain the complete C
implementations. Modpost rejects an external module that references either
entry.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A futex key, queue, plist, PI-state, task, rtmutex waiter, timer, or
  private-hash layout changes.
* A PI bucket, queue, wait, proxy, owner, or wake lock order changes.
* PI-state cache, reference, owner publication, or stale-waiter lifetime
  changes.
* A production entry changes export class.
* A helper starts selecting lock, unlock, retry, or handoff policy or forwards a
  production entry to C.
