.. SPDX-License-Identifier: GPL-2.0

Native futex PI lock and unlock state
=====================================

Status and scope
----------------

``CONFIG_RUST_FUTEX_PI_STATE`` selects native Rust for the production
``futex_lock_pi()`` and ``futex_unlock_pi()`` entries. The native build
excludes both C definitions. The complete C implementations remain available
when this option is disabled.

Rust owns these production decisions:

* PI-state cache preparation and timeout setup.
* Futex key, bucket reference, and queue initialization order.
* Atomic owner acquisition and contention retry.
* Trylock and blocking selection.
* Proxy waiter queueing, wait, cleanup, and owner repair.
* PI queue removal and private-hash reference release.
* Owner validation, top-waiter selection, and stale-waiter removal.
* PI-state reference acquisition for unlock handoff.
* User-value publication, rtmutex handoff, and dependent wake.
* Direct TID-to-zero unlock and user contention return.
* User-fault repair, retry selection, and robust-unlock completion.

C retains futex keys and matching, hash buckets, queue and plist layout,
PI-state and task layout, bucket and rtmutex locks, user access, task and
PI-state references, rtmutex proxy operations, timers, wake callbacks,
private-hash references, and the complete fallback. Forty-three narrow helpers
expose one primitive or diagnostic operation each.

PI lock sequence
----------------

Rust prepares the current task's PI-state cache and fixed timer. It resolves
the futex key, obtains the bucket reference, increments the waiter count, and
locks the bucket with the PI queue.

The atomic owner operation either acquires the futex or prepares a waiter. A
user fault releases the bucket and repairs access before a retry. An exiting
owner waits for exit completion and retries. A ready waiter enters trylock or
blocking selection.

Before a blocking wait, Rust holds the PI wait lock and releases the bucket. It
starts the rtmutex proxy and then starts the timer. A failed wait performs one
paired cleanup. Rust reacquires the queue lock and repairs PI ownership before
it removes the queue entry.

Every terminal lock path removes the PI queue entry, releases the queue lock,
drops the retained private-hash reference, and destroys the timer.

PI unlock sequence
------------------

Rust reads the user value and requires the current task TID. It resolves the
key and locks the hash bucket. A top waiter with no PI state or a foreign
owner is inconsistent user state.

Rust removes a stale PI queue entry when the rtmutex has no matching waiter.
For a stable waiter, Rust takes the PI wait lock and a PI-state reference while
the bucket remains locked.

Rust then releases the bucket and hands the futex to the top waiter. A
successful handoff publishes the new owner, unlocks the proxy mutex, releases
the wait lock, and runs dependent wake work. An owner-bit race retries the
handoff. Invalid user state returns ``-EINVAL``.

Without a kernel waiter, Rust compares the owner TID with zero. A user access
fault repairs the mapping and retries. A changed user value returns
``-EAGAIN``. Robust unlock clears the pending owner only after unlock succeeds.

Fixed waiter storage
--------------------

Bindgen does not expose the complete ``struct rt_mutex_waiter`` layout. Rust
reserves 256 bytes with 16-byte alignment. C static assertions require the
real structure to fit this storage and remain within the same alignment.

Focused KUnit
-------------

``CONFIG_FUTEX_PI_OWNER_KUNIT_TEST`` registers the ``futex_pi_owner`` suite.

The suite covers:

* Uncontended PI lock and unlock.
* Deadlock, missing-owner, kernel-thread, and contended-trylock rejection.
* First-waiter and existing-PI-state handoff.
* Eight repeated PI lock and unlock cycles.
* Owner, exit-race, and atomic-update decisions.
* Native failure injection and handoff decisions.

Native and diagnostic builds run twelve cases. Fallback runs ten cases.
C-only runs the eight real locking cases.

Validation record
-----------------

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

Every focused run completes the configured KUnit shutdown. KASAN produces no
report, KCSAN produces no race report, and PREEMPT_RT lockdep produces no
dependency warning.

The production non-RT image disables ``FUTEX_PI_OWNER_KUNIT_TEST``. SMP4 and
SMP1 complete the unexported-module and vfork probes.

Symbol inspection shows both entries in native ``rust/kernel.o``. Native
``kernel/futex/built-in.a`` defines neither entry and retains undefined
references to both. Fallback and C-only retain the complete C definitions.
The automatic Rust export metadata and ``Module.symvers`` exclude both entries.
Modpost rejects an external module that refers to either entry.

Hard boundaries
---------------

C owns layout, locking, task and PI-state references, rtmutex proxy
operations, user access, timers, private-hash references, and wake callbacks.
Rust owns state selection, retry, owner publication, handoff, and terminal
return.

Reopen this package if a futex key, queue, plist, PI-state, task, rtmutex
waiter, timer, or private-hash layout changes. Reopen it if bucket, wait,
proxy, owner, queue, or wake order changes. Reopen it if either production
entry changes export class.
