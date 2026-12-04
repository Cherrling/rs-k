.. SPDX-License-Identifier: GPL-2.0

Wave 5 wait queue, simple wait queue, and rcuwait state
=======================================================

Scope
-----

This package closes Stage B by moving the remaining wait queue state queries,
default entry construction, and locked insertion selection to native Rust.
It also audits the already native ``rcuwait`` public entry set.

The package adds eight direct production entries and closes the production
entry audit for three related wait mechanisms.

Direct entries
--------------

The package adds these wait queue entries:

* ``init_waitqueue_entry()``.
* ``waitqueue_active()``.
* ``wq_has_single_sleeper()``.
* ``wq_has_sleeper()``.
* ``__add_wait_queue()``.
* ``__add_wait_queue_entry_tail()``.

The package adds these simple wait queue entries:

* ``swait_active()``.
* ``swq_has_sleeper()``.

C callers enter the Rust bodies directly in native builds. The original inline
definitions remain in the headers when the matching native option is off.
The complete C implementation also remains under the existing fallback
conditions.

Rust ownership
--------------

Rust owns these wait state decisions:

* The zero initial flag state of a default wait queue entry.
* The caller task stored as the wait entry's private value.
* The ``default_wake_function()`` callback selection.
* Lockless empty and single-entry classification.
* Full-barrier ordering before sleeper observation.
* The choice between priority-prefix insertion and tail insertion.
* The locked insertion contract asserted before list mutation.

Rust owns these simple wait state decisions:

* Lockless queue activity.
* Full-barrier ordering before simple wait sleeper observation.

The existing wait entry, queue wake, wait preparation, and simple wait
lifecycle state machines remain in Rust. This package adds their remaining
state entry points instead of repeating those state machines in C.

Retained C boundary
-------------------

``rust/kernel/waitqueue_core.rs`` owns the six wait queue entry bodies.
``rust/kernel/swait_core.rs`` owns the two simple wait entry bodies.

C retains these shared-layout and protocol boundaries:

* ``wait_queue_head``, ``wait_queue_entry``, ``swait_queue_head``, and
  ``swait_queue`` layouts.
* Wait queue and simple wait lock acquisition, interrupt restoration, and
  lockdep assertions.
* Intrusive list pointer access, emptiness, singular classification,
  insertion, removal, and careful reinitialization.
* Task state, signal predicates, scheduling, timeouts, and task wakeup.
* Architecture memory barriers and scheduler wake flags.
* Poll keys and callback ABI.
* Ordinary export metadata for the eight newly out-of-line entries.

The C boundary does not choose entry fields, classify queue activity, select
an insertion position, or implement any production function through an
adapter, tail call, or post-processing wrapper. The
``rust_waitqueue_head_is_singular()`` helper returns only the intrusive list
predicate to Rust.

ABI behavior
------------

The eight added entries were formerly inline C functions with no exported
symbol. Native builds now emit one ordinary ``EXPORT_SYMBOL`` record for each
entry. Fallback and C-only builds keep the inline definitions and emit no new
wait or simple wait symbol.

The six wait queue entries increase the ordinary wait queue export set from
15 to 21. The two simple wait entries increase its ordinary export set from
seven to nine. No former unexported entry changes class.

``rcuwait`` keeps its original mixed export class. Initialization, activity,
and publication remain ordinary exports. Completion and wake remain GPL
exports. The generated Rust GPL export header contains none of the eight new
wait or simple wait names.

RCU wait audit
--------------

The package audited all five production ``rcuwait`` entries:

* ``rcuwait_init()``.
* ``rcuwait_active()``.
* ``prepare_to_rcuwait()``.
* ``finish_rcuwait()``.
* ``rcuwait_wake_up()``.

Native objects define every body directly in ``rust/kernel/rcuwait.rs``.
``lib/rcuwait.c``, ``kernel/exit.c``, and ``kernel/rcu/update.c`` retain only
their original export records and other unrelated production code. No C
wrapper forwards these entries to Rust.

State and ordering behavior
---------------------------

``init_waitqueue_entry()`` writes zero to the entry flags, stores the supplied
task pointer in the private field, and installs the default scheduler wake
callback. It does not initialize the intrusive list links.

``waitqueue_active()`` returns the inverse of the shared list emptiness
predicate. ``wq_has_single_sleeper()`` returns the shared list singular
predicate. ``wq_has_sleeper()`` executes a full SMP barrier before it calls
``waitqueue_active()``.

``__add_wait_queue()`` requires the queue lock. It walks the existing priority
prefix and inserts the new entry after that prefix. It does not alter the new
entry flags.

``__add_wait_queue_entry_tail()`` requires the queue lock and appends the entry
to the tail. It does not alter the new entry flags.

``swait_active()`` returns the inverse of the task list emptiness predicate for
an initialized simple wait queue. ``swq_has_sleeper()`` executes a full SMP
barrier before it calls ``swait_active()``.

The query functions are lockless. Their callers must use the existing queue
protocol or the barrier-synchronized query when ordering against insertion is
required.

Failure behavior
----------------

The eight added entries allocate no memory and report no error result. Their
applicable failures are contract violations: an invalid object pointer, an
entry insertion without the queue lock, or a sleeper query used without the
required ordering.

The KUnit state cases cover empty, single-entry, and multiple-entry queues,
default field construction, priority-prefix insertion, and tail insertion.
The existing scheduler-backed wait cases inject timeout, signal, and wake
outcomes at SMP4.

Test lifecycle repair
---------------------

An early Native SMP1 run exposed a race in ``test_wait_bit``. A worker
published its completion and exited before the KUnit thread called
``kthread_stop()``. The task could then be reclaimed before the stop request.

The worker now waits for ``kthread_should_stop()`` after it publishes its
result. This keeps the task alive until KUnit completes the stop handshake.
The repaired test passed every final focused run.

Validation gate
---------------

The package must pass these checks:

* Native, Rust fallback, C-only, KASAN, and PREEMPT_RT with lockdep builds.
* The same five configurations at SMP1 and SMP4.
* Three consecutive Native SMP4 focused runs.
* Wait queue, bit wait, simple wait, and RCU wait KUnit suites.
* Native, KASAN, and PREEMPT_RT adjacent completion, semaphore, and
  decrement-and-lock suites.
* Symbol ownership, export class, unresolved-symbol, and external module ABI
  checks.
* Disassembly checks for entry fields, list predicates, barriers, assertions,
  and locked insertion.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, five targeted ``W=1`` builds,
  changed-line clang-format, strict checkpatch, and ``git diff --check``.

Validation record
-----------------

All five production builds passed with ``LLVM=1``. The focused suites passed
these final SMP1 and SMP4 counts in every configuration:

* ``waitqueue``: 19 of 19.
* ``wait_bit``: 7 of 7.
* ``swait``: 6 of 6.
* ``rcuwait``: 8 of 8.

Native completed 40 cases in each of two focused runs. Fallback and C-only
also selected five ``futex_wait_wake`` cases and completed 50 cases in each
run. KASAN and PREEMPT_RT with lockdep selected eight ``futex_wait_wake``
cases and completed 53 cases in each run.

The ten primary runs completed 492 cases. Two additional Native SMP4 runs
completed 80 cases. The twelve focused runs completed 572 of 572 cases.

Native, KASAN, and PREEMPT_RT SMP4 adjacent runs each passed seven completion
cases, seven semaphore cases, and six decrement-and-lock cases. The nine
adjacent runs completed 60 of 60 cases.

No final focused or adjacent log contains a KASAN report, lockdep complaint,
``BUG``, warning, Oops, RCU stall, or panic.

Five proprietary external modules built. Native, KASAN, and PREEMPT_RT
imported all eight new ordinary entries and the three ordinary ``rcuwait``
entries. Fallback and C-only kept the eight wait entries inline and imported
only the three ordinary ``rcuwait`` entries.

A separate GPL module imported ``finish_rcuwait()`` and
``rcuwait_wake_up()`` in all five configurations. Both remained GPL exports.
No generated Rust GPL header contained a new wait or simple wait name.

Every native ``vmlinux`` had no unresolved new wait or simple wait symbol.
Native and KASAN disassembly checks confirmed default entry stores, the C list
predicate calls, the barrier before each sleeper query, the insertion
assertion, and the locked insertion calls.

Targeted ``W=1`` builds for all five configurations passed. The KASAN build
emits one existing unrelated objtool warning for
``rust_maple_tree_store_complex()``.

Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-line clang-format, strict
checkpatch, and ``git diff --check`` passed. Sphinx reported only the existing
``kernel-docs`` cross-directory warning.

Review conditions
-----------------

Reopen this package boundary if any of these conditions changes:

* A wait queue or simple wait queue layout or initializer changes.
* Default wait entry construction gains another field or callback.
* Lockless activity or sleeper observation requires a different ordering
  contract.
* Priority-prefix or tail insertion rules change.
* A former inline entry changes export class or gains a C wrapper.
* A production ``rcuwait`` entry acquires a C forwarding body.
* Another architecture or debug configuration passes the complete validation
  gate.
