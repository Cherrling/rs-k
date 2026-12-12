.. SPDX-License-Identifier: GPL-2.0

Native futex requeue and fixed PI wait
======================================

Status and scope
----------------

``CONFIG_RUST_FUTEX_REQUEUE`` selects native Rust for the production
``futex_requeue()`` and ``futex_wait_requeue_pi()`` entries. The native build
excludes the C definitions. The complete C implementations remain available
when this option is disabled.

Requeue starts after a caller supplies a source futex, a target futex, wake
and move limits, an optional compare value, and the PI mode. It ends with a
validation error, key error, compare failure, PI proxy failure, traversal
failure, or the number of woken and moved tasks.

Rust owns these production decisions:

* Negative wake and move limit rejection.
* PI capability, distinct-address, and wake-limit checks.
* PI-state cache preparation and failure selection.
* Source and target key resolution order.
* Source and target key equality rejection for PI requeue.
* Hash bucket reference, waiter increment, and double-lock order.
* Source compare-value check and error return.
* Private in-place retry and shared key retry selection.
* PI target value access and configured-failure check.
* Top-waiter kind and target-key validation.
* PI proxy prepare, atomic lock, completion, and rollback.
* Owner-exit wait, reschedule, and PI fault retry selection.
* Wake and move budgets for plain futexes.
* Waiter traversal and entry kind checks.
* PI proxy queueing, atomic wake, movement, and rollback.
* PI-state reference retention and release.
* Terminal task count and wake queue flush order.
* PI-requeue wait validation, timer setup, and target-key resolution.
* Fixed waiter initialization and target-key attachment.
* Wait setup, sleep, and synchronized requeue-state selection.
* Early-wake unqueue and timeout, signal, or spurious-wakeup selection.
* Atomic-lock owner repair and PI-state release.
* Requeued rtmutex wait, cleanup, owner repair, unqueue, and terminal return.

C retains futex key lookup and matching, private-hash references, hash
buckets, queue and plist layout, bucket and rtmutex locks, waiter counters,
iterator access, user access, PI-state allocation and references, rtmutex
proxy operations, fixed-wait storage, rtmutex waiters, timers, wake callbacks,
wake queues, and the complete fallback. Sixty-three narrow helpers expose one
key, bucket, queue, lock, timer, rtmutex, user-access, callback, or error
operation each.

Requeue sequence
----------------

Rust validates the numeric limits before it accesses a futex address. PI mode
also requires futex PI support, two distinct user addresses, a wake limit of
one, and a prepared PI-state cache.

Rust resolves the source key for read access. It resolves the target key for
write access in PI mode and for read access in plain mode. PI mode rejects
equal source and target keys after resolution.

Rust gets both hash bucket references, increments the target bucket waiter
count, and locks both buckets in the common order. An optional compare value
is read while both locks are held.

A compare-read fault releases both locks and decrements the target waiter
count. Rust then reads the source value with normal user access. A private
futex retries with the existing keys. A shared futex retries from key
resolution. An unequal compare value returns ``-EAGAIN`` after unlock and
wake queue flush.

PI proxy sequence
-----------------

Rust reads the target value while both buckets are locked. A fault or a
configured futex failure returns through the writable-fault repair path.

Rust finds the source top waiter. It rejects a non-PI waiter or a waiter with
the wrong target key. It marks the top waiter as in progress. If an early
wake already made the waiter leave, Rust removes the top waiter from the
source bucket and returns through the retry path.

Rust then tries to acquire the target PI futex for the top waiter. A user
space acquisition uses the PI wake operation and increments the task count.
A proxy acquisition continues into the traversal loop. A failed proxy
transaction rewinds the waiter state.

A target access fault unlocks both buckets and repairs the target mapping
before a shared retry. An exiting owner, busy transaction, or changed value
unlocks both buckets, waits for owner exit when needed, reschedules, and
retries from key resolution.

Traversal and budgets
---------------------

Rust iterates the source bucket with a stable next-entry snapshot. It skips
entries for other keys. A plain requeue rejects a PI entry. A PI requeue
rejects a plain entry.

For plain requeue, Rust increments the task count. It wakes entries up to the
wake limit and moves later entries to the target bucket. Reaching the wake and
move budget stops traversal.

For PI requeue, Rust checks the expected target key. It takes a PI-state
reference for each prepared waiter. A waiter that already left drops the
reference and is skipped.

Rust starts an rtmutex proxy lock for each prepared waiter. An atomic success
updates the target key and wakes the waiter. A queued proxy move updates both
buckets. A deadlock or state error clears the waiter PI-state pointer, drops
the reference, completes rollback, and stops traversal.

Rust drops the initial proxy PI-state reference and releases both bucket locks
before it flushes the wake queue. The final return value is the first error or
the number of woken and moved tasks.

PI-requeue wait sequence
------------------------

Rust rejects an unavailable PI futex, equal source and target addresses, and
an empty bitset before it starts the timer. It initializes fixed queue and
rtmutex waiter storage, resolves the target key for write access, and stores
the target key in the fixed waiter.

Rust enters the ordinary wait setup. A setup error destroys the timer and
returns the setup result. A successful setup queues the waiter, drops the
bucket lock, and sleeps until a wake, timeout, or signal.

After wakeup, Rust synchronizes with any in-progress requeue. An early-wake
state keeps the waiter on the source key. Rust locks the source bucket,
unqueues the waiter if it is still linked, and selects timeout, signal, or
spurious-wakeup return.

An atomic-lock state repairs the PI owner when requeue transferred ownership.
Rust holds the waiter lock pointer, runs owner repair, drops the initial
PI-state reference, and unlocks.

A completed requeue state waits for the target rtmutex. Rust cleans up a
failed proxy wait, repairs the owner, removes the PI queue entry, releases the
lock pointer, and maps an interrupted wait to ``-EWOULDBLOCK``. Every terminal
branch releases any private-hash reference retained by the wake side and
destroys the timer.

Focused KUnit
-------------

``CONFIG_FUTEX_REQUEUE_KUNIT_TEST`` registers these cases:

* Validate negative limits, same-address PI rejection, and empty requeue.
* Reject an unequal compare value and accept an equal value.
* Move four concurrent plain waiters.
* Wake one plain waiter and move two more.
* Verify a zero wake and move budget.
* Repeat eight plain waiter, requeue, and wake cycles.
* Acquire an uncontended PI futex for a real waiter.
* Move a waiter onto a PI futex owned by a user-mode task.
* Reject a PI target-key mismatch and recover with the correct target.
* Reject a plain waiter in PI mode and recover with a plain wake.
* Repeat eight PI acquire, unlock, and teardown cycles.
* Verify wake, move, limit, and PI proxy decisions.
* Verify stage counters, direct wait validation, and failure injection.

Native builds run all fourteen cases. Fallback and C-only builds run the
eleven real plain and PI cases.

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

Every focused run completed the configured KUnit shutdown. The KASAN runs
produced no KASAN report, the KCSAN runs produced no race report, and the
lockdep runs produced no lock dependency warning.

The production non-RT image disables ``FUTEX_REQUEUE_KUNIT_TEST``. SMP4 and
SMP1 complete the unexported-module and vfork probes. The production
PREEMPT_RT futex and Rust targets build with ``W=1`` and no warning.

Symbol inspection shows ``futex_requeue`` and ``futex_wait_requeue_pi`` in
native ``rust/kernel.o``. Native ``kernel/futex/built-in.a`` contains undefined
references and the C helper boundary. Fallback and C-only builds contain their
C definitions and no Rust production definitions. The production linked image
contains no requeue test symbol. The automatic Rust export list excludes both
production entries and test helpers. C helper symbols remain global but have
no export entry.

Disassembly shows PI capability and PI-state preparation before key lookup.
It shows key matching, target waiter increment, double lock, compare retry,
PI proxy preparation and rollback, plain and PI traversal, task count updates,
bucket release, PI-state release, and wake queue flush.

The wait disassembly shows validation and timer setup before target-key
resolution, fixed queue and rtmutex waiter configuration, wait setup and
sleep, synchronized state selection, early-wake unqueue, owner repair,
rtmutex wait and cleanup, private-hash release, and timer destruction.

Targeted Rustfmt, Clippy in production and KUnit configurations, rustdoc,
focused Sphinx, strict checkpatch, changed-hunk clang-format, and
``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong key or target check can move a waiter to an unrelated queue. A missed
compare race can move waiters after the source value changed. A wrong bucket
lock or waiter count can corrupt shared queue state.

A wrong PI proxy result can lose an owner reference, corrupt the waiter state,
or deadlock the target futex. A wrong rollback can leave a task linked after
its stack queue entry is gone. A wrong fixed-wait size, timer lifetime, or
requeue-state selection can corrupt the stack, lose a timeout, or return before
the requeue owns the waiter.

Reopen this boundary if futex key layout, private-hash references,
``futex_q`` layout, plist traversal, bucket locking, user access, PI-state
layout or references, rtmutex proxy operations, wake callbacks, wake queue
layout, fixed-wait timer or waiter storage, or the futex requeue and
PI-requeue wait return-value contracts change.
