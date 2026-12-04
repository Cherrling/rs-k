.. SPDX-License-Identifier: GPL-2.0

Native Rust Counting Semaphore Migration
========================================

Status and scope
----------------

The ``CONFIG_RUST_SEMAPHORE`` option selects a native Rust implementation of
the counting semaphore APIs in ``kernel/locking/semaphore.c``. Rust directly
defines the public acquisition, trylock, timeout, release, and initialization
symbols, and the internal last-holder accessor. The migration keeps the
existing ``struct semaphore`` layout and public API.

The Rust code owns these production decisions:

* Positive-count fast acquisition and count decrement.
* Non-blocking trylock success and failure.
* FIFO waiter insertion and removal.
* Interruptible, killable, and uninterruptible contended waits.
* Timeout result selection.
* Direct count transfer to the first waiter on release.
* Current holder updates and contended acquisition loops.
* Wake queue population and release handoff decisions.
* Initial count, first-waiter, and conditional last-holder construction.
* Whether the last-holder query reads the optional holder field or returns
  zero.

Raw locking, task state stores, signal predicates, scheduling, intrusive list
primitives, wake queue initialization, hung-task accounting, tracepoint
delivery, the ``might_sleep()`` assertion, raw-spinlock and lockdep map
construction, atomic holder reads, and ordinary export metadata remain in C.

Entry points and ownership
--------------------------

Rust directly defines ``down()``, ``down_interruptible()``,
``down_killable()``, ``down_trylock()``, ``down_timeout()``, and ``up()``.
Rust also defines ``sema_init()`` and ``sem_last_holder()``. The signatures
remain in ``include/linux/semaphore.h``. The seven public symbols retain their
ordinary ``EXPORT_SYMBOL`` class through metadata in
``kernel/locking/semaphore.c``. ``sem_last_holder()`` remains unexported. The
native C file provides only narrow primitive bodies and export metadata.

Scheduler-backed entries retain the ``.sched.text`` placement. The sleepable
acquisition entries call the C ``might_sleep()`` assertion before entering the
Rust state machine. ``up()`` allocates and initializes the wake queue through
the C wake queue boundary before Rust selects an increment or direct handoff.
The Rust initializer sets the count, clears the first waiter, clears the
optional last holder, and calls the C raw-spinlock and lockdep helper.

Retained C boundary
-------------------

The following operations stay in C because they directly use locking,
scheduler, tracing, or wait queue internals:

* Raw spinlock acquisition, release, and interrupt-state restoration.
* Current task lookup and scheduler state stores.
* Current task signal predicate evaluation.
* ``schedule_timeout()``.
* Intrusive list initialization, insertion, removal, and emptiness checks.
* Wake queue initialization, insertion, emptiness checks, and deferred task
  wakeups.
* Hung-task blocker and last-holder accounting.
* Contention tracepoint begin, end, and contended-release delivery.
* Sleep-context assertions and ordinary export metadata.
* Raw-spinlock and lockdep map construction for initialization.
* Atomic last-holder reads.

These helpers do not select the fast or contended path, update the semaphore
count, choose a waiter, decide timeout or signal results, mark a direct
handoff, or decide when a blocked acquisition succeeds.

Important invariants
--------------------

The semaphore spinlock protects the count, first waiter, and waiter list.
Interrupts are disabled for every semaphore lock acquisition because trylock
and release are valid in interrupt context.

The first waiter's list node is the waiter list head. Later waiters are added
at its tail, and removing the first waiter advances ``first_waiter`` to the
next list node.

A positive count is consumed directly. A zero count enters the contended path,
where Rust adds the current task to the FIFO list and repeats the signal,
timeout, task-state, unlock, schedule, and relock sequence.

Release increments the count when no waiter is queued. Otherwise it removes
the first waiter, marks a direct handoff, and queues that task for wakeup
after the semaphore lock is released.

The waiter observes the direct handoff after reacquiring the semaphore lock.
It then becomes the holder without decrementing the count again.

Timeout and signal removal are serialized by the semaphore lock. The first
event observed after relocking determines whether removal or a successful
handoff wins.

Validation gate
---------------

The migration unit must pass these checks before integration:

* Native Rust, Rust fallback, and C-only x86_64 builds.
* Native Rust, Rust fallback, and C-only KUnit runs on one and four vCPUs.
* Rust-enabled generic inline KASAN, lockdep, and PREEMPT_RT builds and runs.
* Count, trylock, fast acquisition, and holder tracking.
* Interruptible, killable, and timeout slow-path results.
* Blocking handoff and timed handoff.
* FIFO ordering across multiple waiters.
* Concurrent ownership exclusion and operation accounting.
* Symbol ownership, export class, duplicate-export, and unresolved-symbol
  checks.
* Module builds and an external module ABI test.
* Rustfmt, Clippy, Rustdoc, focused Sphinx generation, strict checkpatch, and
  ``git diff --check``.

Validation evidence
-------------------

The state ownership follow-up passed ten x86_64 focused KUnit boots on
2026-12-04:

* Native Rust, Rust fallback, and C-only configurations on one and four
  vCPUs.
* KASAN with hung-task blocker accounting and PREEMPT_RT with lockdep on one
  and four vCPUs.

Every boot reported seven passed tests and no failures, skips, kernel
warnings, sanitizer reports, lockdep reports, or panic. The ten boots passed
70 of 70 cases. Native SMP4 passed three consecutive runs.

The native four-vCPU adjacent suites passed 73 of 73 cases. KASAN passed 81
of 81 cases. PREEMPT_RT with lockdep passed 65 of 65 applicable cases. The RT
``rw*`` filter produced an empty KTAP set because queued-lock KUnit depends
on non-RT locking.

Native, KASAN, and PREEMPT_RT Rust objects define ``sema_init()`` and
``sem_last_holder()``. Their C semaphore objects define neither entry.
Fallback and C-only C objects define ``sem_last_holder()`` and retain the
inline initializer. The six acquisition entries remain in Rust
``.sched.text``.

Native, KASAN, and PREEMPT_RT ``Module.symvers`` files contain exactly seven
ordinary state exports and no ``sem_last_holder()`` record. Fallback and
C-only files contain neither Rust state export. Every kernel image has no
unresolved semaphore entry.

Five proprietary external modules built. Native, KASAN, and PREEMPT_RT
imported ``sema_init()``. Fallback and C-only compiled without a native state
entry and retained their inline paths in the focused KUnit runs.

The KASAN run initialized generic KASAN. The lockdep run initialized the lock
dependency validator. The RT kernel reported ``SMP PREEMPT_RT``.

Rustfmt, Clippy, Rustdoc, ``W=1``, changed-line clang-format, strict
checkpatch, focused Sphinx, and ``git diff --check`` pass. The KASAN build
emits one existing unrelated objtool warning for
``rust_maple_tree_store_complex()``.

Review conditions
-----------------

Reopen the C boundary decision if any of these conditions changes:

* Kernel Rust gains stable abstractions for raw spinlocks, wake queues,
  scheduler state, or intrusive list operations.
* The semaphore waiter representation or FIFO handoff contract changes.
* Semaphore counts move from a locked scalar to an atomic protocol.
* Signal or timeout ordering changes relative to direct handoff.
* Hung-task or contention tracepoint semantics require Rust ownership.
* Benchmarks show that the out-of-line ABI and boundary helpers are too costly
  for common semaphore users.
