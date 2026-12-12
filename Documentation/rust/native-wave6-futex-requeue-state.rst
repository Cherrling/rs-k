.. SPDX-License-Identifier: GPL-2.0

Native futex requeue state
==========================

Scope
-----

This package extends the native futex requeue state with the fixed waiter
that waits on a non-PI futex and completes acquisition of a PI futex. It is
the second package in Stage M of Wave 6.

``CONFIG_RUST_FUTEX_REQUEUE`` directly defines the production
``futex_requeue()`` and ``futex_wait_requeue_pi()`` entries. The complete C
implementations remain available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``futex_requeue()``.
* ``futex_wait_requeue_pi()``.

Rust owns numeric validation, compare-value selection, PI capability and
address checks, key resolution order, PI-state preparation, source and target
waiter checks, proxy-lock preparation and rollback, wake and move budgets,
waiter traversal, and terminal result selection.

For the wait entry, Rust also owns timer setup, fixed waiter configuration,
wait setup and sleep, requeue-state synchronization, early-wake recovery,
atomic-lock owner repair, rtmutex proxy wait and cleanup, PI queue removal,
private-hash release, and timer destruction.

C retains futex keys and matching, private-hash references, hash buckets,
queue and plist layout, bucket and rtmutex locks, waiter counters, iterator
access, user access, PI-state allocation and references, rtmutex proxy
operations, fixed-wait storage, timer storage, wake callbacks, wake queues,
and the complete fallbacks. Sixty-three narrow helpers expose one key,
bucket, queue, lock, timer, rtmutex, user-access, callback, or error
operation each.

Wait sequence
-------------

Rust rejects an unavailable PI futex, equal source and target addresses, and
an empty bitset before it starts a timer. It initializes a fixed futex queue
entry and rtmutex waiter, resolves the target key for write access, and stores
the target key in the fixed waiter.

Rust calls the ordinary wait setup. A setup error destroys the timer and
returns the setup result. A successful setup queues the waiter and sleeps
until wake, timeout, or signal.

The wake path synchronizes with an in-progress requeue. An early wake keeps
the waiter on the source key. Rust locks the source bucket, conditionally
unlinks the waiter, and selects timeout, signal, or spurious-wakeup return.

An atomic-lock result repairs the PI owner when requeue transferred
ownership. Rust holds the waiter lock pointer, runs owner repair, drops the
initial PI-state reference, and unlocks.

A completed requeue result waits on the target rtmutex. Rust cleans up a
failed proxy wait, repairs the owner when needed, removes the PI queue entry,
and maps an interrupted wait to ``-EWOULDBLOCK``. Every terminal branch
releases any private-hash reference retained by the wake side and destroys the
timer.

Fixed waiter storage
--------------------

The kernel C definition of ``struct rt_mutex_waiter`` is not visible to
bindgen. Rust therefore reserves 256 bytes with 16-byte alignment. C static
assertions require the real structure to fit this storage and require its
alignment to remain at most 16 bytes. A layout change that crosses either
boundary stops the build.

Focused tests
-------------

``CONFIG_FUTEX_REQUEUE_KUNIT_TEST`` adds the ``futex_requeue`` suite.

The suite covers:

* Validation, compare-value, wake, move, and zero-budget cases.
* Four concurrent plain waiters and eight repeat cycles.
* An uncontended PI acquisition by a fixed waiter.
* A contended PI proxy move and recovery after owner release.
* PI target-key and plain-waiter rejection with recovery.
* Eight PI acquire, unlock, and teardown cycles.
* Decision tables, stage bounds, direct wait validation, and failure
  injection.

Native and diagnostic configurations run fourteen cases. Fallback and C-only
configurations run eleven behavior cases.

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
     - 14 of 14
     - 14 of 14
   * - C fallback
     - Rust enabled, C entries
     - 11 of 11
     - 11 of 11
   * - C-only
     - ``CONFIG_RUST=n``
     - 11 of 11
     - 11 of 11
   * - KASAN
     - Rust entries, generic KASAN
     - 14 of 14
     - 14 of 14
   * - KCSAN
     - Rust entries, generic KCSAN
     - 14 of 14
     - 14 of 14
   * - Lockdep
     - PREEMPT_RT, PROVE_LOCKING
     - 14 of 14
     - 14 of 14

Native ``rust/kernel.o`` defines both production entries. Native
``kernel/futex/built-in.a`` defines neither entry and retains the helper
boundary. Fallback and C-only retain the complete C implementations.

Both entries remain unexported. Modpost rejects an external module that
references either entry. Production SMP1 and SMP4 complete the vfork probe
without KUnit state or test controls.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A futex key, queue, plist, PI-state, rtmutex waiter, timer, or private-hash
  layout changes.
* Fixed-wait storage size, alignment, initialization, or lifetime changes.
* Requeue-state synchronization, early-wake, owner repair, proxy wait, or
  cleanup order changes.
* A production entry changes export class.
* A helper starts selecting requeue or wait policy or forwards a production
  entry to C.
