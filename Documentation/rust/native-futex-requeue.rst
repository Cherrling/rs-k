.. SPDX-License-Identifier: GPL-2.0

Native futex requeue
====================

Status and scope
----------------

``CONFIG_RUST_FUTEX_REQUEUE`` selects native Rust for the production
``futex_requeue()`` entry. The native build excludes the C definition. The
complete C implementation remains available when this option is disabled.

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

C retains futex key lookup and matching, private-hash references, hash
buckets, queue and plist layout, bucket and rtmutex locks, waiter counters,
iterator access, user access, PI-state allocation and references, rtmutex
proxy operations, wake callbacks, wake queues, and the complete fallback.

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
* Verify stage counters and failure injection.

Native builds run all thirteen cases. Fallback and C-only builds run the
eleven real plain and PI cases.

Validation record
-----------------

================  ==============================  ========  ========
Configuration     Features                        SMP4      SMP1
================  ==============================  ========  ========
Native            Rust entry                      13 of 13  13 of 13
C fallback        Rust enabled, C entry           11 of 11  11 of 11
C-only            ``CONFIG_RUST=n``               11 of 11  11 of 11
KASAN             Rust entry, generic KASAN       13 of 13  13 of 13
Lockdep           PREEMPT_RT, PROVE_LOCKING       13 of 13  13 of 13
================  ==============================  ========  ========

Every focused run reached the expected missing-root-filesystem panic. The
KASAN runs produced no KASAN report. The lockdep runs produced no lock
dependency warning.

The production non-RT image disables ``FUTEX_REQUEUE_KUNIT_TEST``. SMP4 and
SMP1 startup both reached the expected missing-root-filesystem panic. The
production PREEMPT_RT futex and Rust targets build with ``W=1`` and no
warning.

Symbol inspection shows ``futex_requeue`` in native ``rust/kernel.o``. Native
``kernel/futex/built-in.a`` contains an undefined reference and the C helper
boundary. Fallback and C-only builds contain their C definitions and no Rust
production definition. The production linked image contains one definition
and no requeue test symbol. The automatic Rust export list excludes the
production entry and test helpers. C helper symbols remain global but have no
export entry.

Disassembly shows PI capability and PI-state preparation before key lookup.
It shows key matching, target waiter increment, double lock, compare retry,
PI proxy preparation and rollback, plain and PI traversal, task count updates,
bucket release, PI-state release, and wake queue flush.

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
its stack queue entry is gone.

Reopen this boundary if futex key layout, private-hash references,
``futex_q`` layout, plist traversal, bucket locking, user access, PI-state
layout or references, rtmutex proxy operations, wake callbacks, wake queue
layout, or the futex requeue return-value contract changes.
