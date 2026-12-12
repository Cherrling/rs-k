.. SPDX-License-Identifier: GPL-2.0

Native futex wait, wake, and atomic wake
========================================

Scope
-----

This package extends the existing native futex wait and wake state machine
with the paired-address atomic wake operation. It is the first package in
Stage M of Wave 6.

``CONFIG_RUST_FUTEX_WAIT_WAKE`` directly defines the production
``futex_wake()``, ``futex_wake_op()``, ``__futex_wait()``, and
``futex_wait()`` entries. The complete C implementations remain available
when the option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``futex_wake()``.
* ``futex_wake_op()``.
* ``__futex_wait()``.
* ``futex_wait()``.

Rust owns zero-bitset rejection, key and robust-unlock order, bucket-pending
selection, waiter matching, priority-inheritance rejection, wake limits, wake
queue flushing, wait setup retry, timeout and signal selection, timer
lifecycle, and restart selection.

For the atomic wake entry, Rust also owns paired key lookup, two-bucket lock
order, the user atomic operation decision, private and shared fault retries,
first-address wake traversal, conditional second-address wake traversal,
priority-inheritance rejection, and terminal wake count publication.

C retains futex keys, private-hash references, hash buckets, queue layout,
bucket locks, plist traversal, atomic user access, fault fixup, wake
callbacks, wake queues, timers, task state, and the complete fallback
implementations.

Atomic wake sequence
--------------------

The entry resolves the first key for reads and the second key for writes.
Rust then acquires both hash buckets in address order. The C helper performs
the encoded atomic operation and comparison while the second bucket lock is
held.

An ``-EFAULT`` or ``-EAGAIN`` result releases both buckets. Rust repairs a
writable fault, yields once, and retries. A private futex reuses the existing
keys. A shared futex resolves both keys again.

After a successful atomic operation, Rust traverses the first bucket and wakes
matching non-PI waiters up to the first wake limit. When the comparison
succeeded, it traverses the second bucket and applies the second wake limit.
A matching PI waiter rejects the complete operation.

Rust releases both bucket locks before it flushes the wake queue. The wake
count and rejection result are published only after the queue has been
flushed.

Focused tests
-------------

``CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST`` adds the ``futex_wait_wake`` suite.

The suite covers:

* One real waiter on each address of an atomic wake operation.
* The encoded atomic update and comparison on the second address.
* One wake limit for each address.
* Real timeout, signal, restart, and repeated wait and wake cases.
* Four concurrent waiters with a bounded wake count.
* Native decision, stage-count, and failure-injection checks.
* Native atomic-wake failure observation.

Native configurations run ten cases. Fallback and C-only configurations run
six behavior cases.

Validation
----------

Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass ten cases on SMP1 and
SMP4. Fallback and C-only pass six behavior cases on both CPU counts.
The adjacent native requeue, PI-owner, and robust-list suites also pass 41
cases on both CPU counts.

Native ``rust/kernel.o`` defines all four production entries. Native
``kernel/futex/built-in.a`` defines none of them and retains the 32 C helpers.
Fallback and C-only retain the complete C implementation.

All four entries remain unexported. Modpost rejects an external module that
references ``futex_wake_op()``. Production SMP1 and SMP4 complete the vfork
probe without KUnit state or test controls.

Review conditions
-----------------

Reopen the package if any of these conditions changes:

* A futex key, bucket, queue, wake callback, timer, restart, or task layout
  changes.
* Atomic decode, comparison, user fault repair, or private and shared retry
  selection changes.
* Two-bucket lock order, PI rejection, first and second traversal, wake
  limits, or unlock and flush order changes.
* A production entry changes export class.
* A helper starts selecting wake policy or forwards a production entry to C.
