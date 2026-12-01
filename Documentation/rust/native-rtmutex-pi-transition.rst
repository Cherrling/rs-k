.. SPDX-License-Identifier: GPL-2.0

Native RT-mutex PI transition
=============================

Status and scope
----------------

``CONFIG_RUST_RTMUTEX_PI_TRANSITION`` selects native Rust for the shared
production ``try_to_take_rt_mutex()`` acquisition and owner transition. The
same entry serves regular RT mutexes, RT rwlocks, RT spinlocks, and wound-wait
mutexes. The native configuration excludes the C transition in every include
context. The complete C implementation remains available when this option is
disabled.

Rust owns these production decisions:

* Marking the lock's waiters bit before acquisition.
* Rejecting a lock that still has an owner.
* Selecting a queued waiter that is the top waiter or may steal the lock.
* Comparing waiter priority and deadline order.
* Selecting a trylock that may pass the queued top waiter.
* Applying same-priority lateral stealing only in the RT spinlock context.
* Removing the selected queued waiter from the lock tree.
* Clearing the task's blocked-waiter pointer under its priority lock.
* Publishing the remaining top waiter in the new owner's PI tree.
* Installing the new lock owner and final acquired or failed result.

C retains the RT-mutex and waiter layout, raw priority locks, rbtree
operations, task and deadline field access, owner-bit atomic exchange, waiter
bit atomic marking, scheduler priority adjustment, lockdep assertions, the
four include contexts, and the complete fallback implementation.

Shared transition
-----------------

Rust starts by setting the waiters bit. If an owner appears, the operation
fails and the caller performs the existing waiter-bit cleanup. With no owner,
a queued waiter proceeds only when it is the top waiter or its effective
priority and deadline compare before the top waiter. A trylock makes the same
comparison with the caller's effective task priority.

RT and deadline waiters cannot use same-priority lateral stealing. The RT
spinlock include context passes an explicit lateral-steal mode. Regular RT
mutex, RT rwlock, and wound-wait contexts disable it.

After waiter selection, Rust removes a queued waiter from the lock tree. The
task priority lock then protects removal of ``pi_blocked_on``. When another
waiter remains, Rust inserts the current top waiter into the new owner's PI
tree before it publishes ownership.

The C macro boundary calls the Rust entry directly in all four include
contexts. No C function wraps or tail-calls the migrated transition.

Focused KUnit
-------------

``CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST`` registers these cases:

* Acquire and release an uncontended RT mutex.
* Reject a contended trylock.
* Block and wake one waiter through owner handoff.
* Build a two-lock PI chain and verify boost propagation to both owners.
* Repeat contended trylocks.
* Drive the production transition directly on an empty lock.
* Verify priority, deadline, and lateral-steal decisions.
* Verify stage counters and failure injection.

Native, KASAN, and lockdep builds run all eight cases. Fallback and C-only
builds run the five real locking cases.

Validation record
-----------------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust transition
     - 8 of 8
     - 8 of 8
   * - C fallback
     - Rust enabled, C transition
     - 5 of 5
     - 5 of 5
   * - C-only
     - ``CONFIG_RUST=n``
     - 5 of 5
     - 5 of 5
   * - KASAN
     - Rust transition
     - 8 of 8
     - 8 of 8
   * - Lockdep
     - PREEMPT_RT, PROVE_LOCKING
     - 8 of 8
     - 8 of 8

Every focused run reached the expected missing-root-filesystem panic. The
KASAN runs produced no KASAN report. The lockdep runs produced no lock
dependency warning.

The production non-RT image disables ``RTMUTEX_PI_TRANSITION_KUNIT_TEST``.
SMP4 and SMP1 startup reached the expected missing-root-filesystem panic with
KUnit disabled and no warning. The production PREEMPT_RT locking and Rust
targets build with ``W=1`` and no warning.

Symbol inspection shows the Rust transition in native ``rust/kernel.o``.
Native locking objects contain no C transition definition. Fallback and
C-only builds retain the C transition. The production linked image contains
one Rust transition and no RT-mutex test symbol. The automatic Rust export
list excludes the production entry and test helpers.

Targeted Rustfmt, Clippy in production and KUnit configurations, Rustdoc,
focused Sphinx, strict checkpatch, changed-hunk clang-format, and
``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong steal comparison can admit a lower-priority task before a waiter.
Wrong lateral-steal selection can regress RT spinlock latency. A missed
waiter dequeue can corrupt both lock and task rbtrees. A missed top-waiter
publication can leave the new owner unboosted. A wrong owner publication can
expose the lock without its PI state.

Reopen this boundary if waiter or task layout, waiter ordering, deadline
comparison, lateral-steal policy, priority locks, owner-bit encoding,
scheduler priority integration, RT spinlock inclusion, wound-wait waiter
ordering, or the atomic acquisition contract changes.
