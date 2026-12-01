.. SPDX-License-Identifier: GPL-2.0

Native futex PI owner state
===========================

Status and scope
----------------

``CONFIG_RUST_FUTEX_PI_OWNER`` selects native Rust for the production
``futex_lock_pi_atomic()`` state machine. The native build excludes the C
definition. The complete C implementation remains available when this option
is disabled.

The entry starts with a readable target value and an existing hash bucket.
It ends by acquiring the futex atomically, preparing a waiter to block,
reusing an existing PI-state, or returning a validation, owner-lifecycle, or
user-access error.

Rust owns these production decisions:

* User-value read and configured failure selection.
* Self-owner deadlock rejection.
* Existing top-waiter detection and PI-state reuse.
* User-value stability and PI-state owner validation.
* Owner-died, waiter-bit, and owner-TID state selection.
* Task lookup and kernel-thread rejection.
* Owner lifecycle state checks for live, exiting, and dead tasks.
* Exit-race revalidation and retry selection.
* Private-futex cross-address-space rejection.
* New PI-state owner initialization and publication.
* Uncontended takeover and forced waiter-bit selection.
* Known-owner PI-state attachment.
* First-waiter attachment and terminal return selection.

C retains futex keys, hash buckets, task and PI-state layout, task references,
priority and rtmutex locks, user access, PI-state cache allocation and
references, rtmutex initialization, futex lifecycle flags, and the complete
fallback.

Atomic owner sequence
---------------------

Rust reads the futex value while the caller holds the hash bucket lock. A
configured fault returns ``-EFAULT``. A matching task TID returns ``-EDEADLK``.
A second configured fault keeps the deadlock error path deterministic.

An existing top waiter selects PI-state reuse. Rust revalidates the user value
under the PI wait lock, classifies the owner-died and TID state, and takes a
PI-state reference only when the user and kernel state agree.

Without a top waiter, a zero TID selects takeover. Rust writes the task TID,
preserves the owner-died bit, and optionally sets the waiter bit. Forced waiter
attachment publishes a new PI-state for the known task before returning an
atomic acquisition.

A nonzero TID selects the first waiter. Rust sets the waiter bit and resolves
the user-visible owner. A missing task enters exit-race validation. A kernel
thread is rejected. Rust then locks the owner priority lock and classifies its
futex lifecycle state.

An exiting owner returns ``-EBUSY`` with a retained task reference for the
caller. A dead owner rechecks the user value to distinguish ``-EAGAIN`` from
``-ESRCH``. A live private-futex owner must share the waiter address space.

After validation, Rust builds the PI-state proxy mutex, records the futex key,
links the state into the owner list, and returns readiness to block. User
space is written before kernel owner state changes, so a page fault cannot
publish a partially updated owner.

Focused KUnit
-------------

``CONFIG_FUTEX_PI_OWNER_KUNIT_TEST`` registers these cases:

* Lock and unlock an uncontended PI futex.
* Reject a self-owned TID as a deadlock.
* Reject a missing owner with ``-ESRCH``.
* Reject a kernel-thread owner.
* Reject a contended trylock.
* Attach the first waiter to a user-mode owner and complete unlock handoff.
* Attach a second waiter to an existing PI-state and complete both handoffs.
* Repeat eight lock and unlock cycles.
* Verify owner, exit-race, and atomic-update decisions.
* Verify stage counters and failure injection.

Native and diagnostic builds run all ten cases. Fallback and C-only builds run
the eight real locking cases.

Validation record
-----------------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust entry
     - 10 of 10
     - 10 of 10
   * - C fallback
     - Rust enabled, C entry
     - 8 of 8
     - 8 of 8
   * - C-only
     - ``CONFIG_RUST=n``
     - 8 of 8
     - 8 of 8
   * - KASAN
     - Rust entry, generic KASAN
     - 10 of 10
     - 10 of 10
   * - Lockdep
     - PREEMPT_RT, PROVE_LOCKING
     - 10 of 10
     - 10 of 10

Every focused run reached the expected missing-root-filesystem panic. The
KASAN runs produced no KASAN report. The lockdep runs produced no lock
dependency warning.

The production non-RT image disables ``FUTEX_PI_OWNER_KUNIT_TEST``. SMP4 and
SMP1 startup reached the expected missing-root-filesystem panic. The
production PREEMPT_RT futex and Rust targets build with ``W=1`` and no
warning.

Symbol inspection shows ``futex_lock_pi_atomic`` in native
``rust/kernel.o``. Native ``kernel/futex/built-in.a`` contains an undefined
reference and the C helper boundary. Fallback and C-only builds contain their
C definitions and no Rust production definition. The production linked image
contains one definition and no PI-owner test symbol. The automatic Rust export
list excludes the production entry and test helpers.

Targeted Rustfmt, Clippy in production and KUnit configurations, rustdoc,
focused Sphinx, strict checkpatch, changed-hunk clang-format, and
``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong owner lookup can attach PI-state to the wrong task. A missed lifecycle
state check can race task exit or exec. A wrong private key check can retain a
reference to a freed address space.

A wrong user-value update can bypass PI unlock. A wrong PI-state publication
can lose an owner reference or leave the rtmutex unlocked. Reopen this
boundary if task or PI-state layout, task lookup, futex lifecycle state,
private keys, user access, PI-state allocation, rtmutex initialization, or the
PI atomic result contract changes.
