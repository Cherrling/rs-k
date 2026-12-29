.. SPDX-License-Identifier: GPL-2.0

Wave 8 native RT-mutex PI-chain state
=====================================

Scope
-----

This Stage B3 replacement package moves the shared RT-mutex
priority-inheritance chain transition from C into Rust. Rust owns one closed
state machine: reverse-order wait-lock acquisition and retry, chain stability
checks, waiter requeueing, owner PI publication, priority adjustment,
deadlock detection, ownerless wake delivery, task-reference transfer, and
every terminal rollback path.

The fixed ``rtmutex-proxy-state`` candidate was rejected before code changes.
The proxy-lock entry points delegate the enqueue, PI chain propagation,
blocking, dequeueing, deboost, and rollback decisions to complete shared C
state machines. A Rust wrapper around those machines cannot satisfy the
direct-entry rule. The accepted boundary is instead the internal production
transition ``rt_mutex_adjust_prio_chain()``, which is the shared state machine
that those proxy and normal mutex paths call.

``CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE`` depends on ``RUST`` and
``RT_MUTEXES`` and defaults to enabled. Disabling it restores the complete
original C body in every include context. A C-only build disables Rust and
keeps the same complete C bodies without a Rust migration object.

Production entry
----------------

Rust directly defines ``rt_mutex_adjust_prio_chain()`` in
``rust/kernel/rtmutex_pi_chain_state.rs``. One invocation:

* consumes the caller's current task reference and enforces
  ``max_lock_depth``;
* acquires the blocked task's ``pi_lock`` and captures its current waiter,
  original-lock ownership, expected next lock, top-PI-waiter state, priority,
  deadline, and RT wait-die context;
* stops or switches to detection-only mode when the chain changed, no longer
  has an original owner, reaches the end, loses top-waiter status, or needs no
  priority refresh;
* performs a nonblocking try-lock of the waiter's wait lock while holding
  ``pi_lock``, and otherwise drops ``pi_lock``, enables interrupts, relaxes,
  and retries;
* detects an original-lock return or ownership by the initiating task, with
  the existing PREEMPT_RT wait-die suppression;
* either performs the requeue and owner replacement sequence or follows only
  the lock chain for deadlock detection; and
* drops every lock and consumes exactly one current task reference on all
  success, change, deadlock, ownerless, and retry-to-exit paths.

The function retains internal ordinary linkage with no export metadata. It is
placed in ``.sched.text`` like the C ``__sched`` transition. No production C
body or tail-call adapter defines it in Native, KASAN Native, KCSAN,
PREEMPT_RT, or Production builds.

Ownership and ordering
----------------------

The ordinary RT-mutex lock order is wait lock then ``pi_lock``. The chain walk
intentionally reverses that order when it must leave one owner and follow the
owner's own blocked waiter, so it may only try-lock ``wait_lock`` while holding
``pi_lock``. A failed try-lock releases ``pi_lock`` and interrupts before
relaxing and retrying. No allocation or state publication occurs in that
retry path.

A requeue removes the waiter from the wait lock's tree, refreshes its
scheduling key, and reinserts it under ``wait_lock``. It then drops the
blocked task's ``pi_lock`` and task reference while the wait lock keeps the
waiter live. An ownerless lock ends the walk; if the requeue changed the top
waiter, Rust selects that waiter and its stored wake state for one scheduler
wakeup.

Otherwise Rust takes a reference on the new owner before dropping
``wait_lock``. Under both ``wait_lock`` and the new owner's ``pi_lock`` it
replaces or restores the owner's top PI waiter and scheduling priority only
when required. It snapshots the owner's next blocked lock and current top
waiter before releasing both locks. The final snapshot decisions never
dereference a dropped lock or an unowned task.

Every entry consumes the caller's task reference. Every owner handoff acquires
exactly one new reference. Every local exit drops the currently owned
reference exactly once. Full-chain detection has no requeue path, while
detection-only and requeue chains share the same lock release and reference
balance contract.

Shared layouts
--------------

The authoritative layouts remain in C:

* ``struct rt_mutex_base`` holds the raw wait lock, cached waiter rbtree, and
  encoded owner cookie.
* Private ``struct rt_mutex_waiter`` holds separate lock-tree and PI-tree
  rbtree nodes, priority and deadline keys, task and lock pointers, wake
  state, and ww context.
* ``struct task_struct`` holds ``pi_lock``, PI waiters, blocked waiter,
  effective priority, and deadline state.

Rust projects these representations through generated bindings and never
defines a parallel mutex, waiter, or task layout. The waiter structure remains
private kernel state rather than an external-module ABI. Public ``rt_mutex``
layout and ordinary rtmutex API probes remain unchanged.

The WW_RT compilation context passes ``build_ww_mutex()`` into the Rust entry.
Its sorted insertion retains the ww-context stamp tie break. Other contexts
pass false and use the ordinary waiter insertion without reading an
uninitialized ``ww_ctx`` from a non-ww waiter.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* Shared mutex, waiter, and task layouts and encoded-owner decoding remain C.
* Task-reference acquisition and release remain reference-counting
  primitives. Rust owns every handoff and final drop.
* Raw ``pi_lock`` and wait-lock lock, trylock, unlock, IRQ restoration, and
  architecture relaxation remain C primitives. Rust owns lock order,
  contention retry, and release selection.
* Intrusive wait-tree dequeue and enqueue, PI-tree dequeue and enqueue, waiter
  key refresh, PI-key clone, and owner-priority adjustment remain indivisible
  operations. Rust owns when each is required and the publication order.
* Top-waiter queries, task and waiter priority/deadline reads, wakeup state
  reads, and ``wake_up_state()`` retain layout and scheduler-side-effect
  contracts. Rust selects the owner, waiter, state, and timing.
* ``max_lock_depth`` reads, one-shot ``pr_warn()`` delivery, test stage
  counters, the deterministic KUnit transition bridge, and one-shot failure
  selection remain observability or test-only boundaries. The bridge never
  replaces the production entry and all controls disappear from Production.
* Inverse-configuration complete C bodies, independently buildable C-only
  bodies, unexported visibility, and the rest of the rtmutex API remain C.

No C helper chooses retry, chain exit, deadlock, requeue, priority change,
owner selection, wake selection, or final task release. No public C entry
tail-calls Rust to represent the transition.

Retained helpers
----------------

Native and Production C objects retain exactly 31 unexported helpers with the
``rust_helper_rtmutex_pi_chain_`` prefix, declared in
``include/linux/rtmutex-pi-chain-rust.h`` and defined in
``kernel/locking/rtmutex_api.c``.

* Six helpers retain the two raw locks, IRQ-specific unlocks, wait-lock
  trylock, and nonblocking reverse-order acquisition.
* Eight helpers read blocked-waiter, waiter-lock, ww-context, top-PI-waiter,
  waiter scheduling, task scheduling, owner, and top-waiter values.
* Seven helpers retain indivisible wait-tree and PI-tree operations, key
  refresh, key clone, and owner-priority adjustment.
* Five helpers retain task-reference acquisition/release, waiter task and wake
  state reads, and scheduler wake delivery.
* Three helpers retain CPU relaxation, maximum-depth read, and diagnostic
  delivery.
* The remaining two helpers preserve the exact encoded-owner and top-waiter
  query contracts alongside the layout reads.

No helper selects chain policy. Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production C objects define the exact 31-helper set. Fallback, non-direct
KASAN, C-only, and fallback test objects define no package helper and retain
the complete C transition. Four Rust KUnit control symbols exist only in
Native test configurations.

Compilation contexts
--------------------

``kernel/locking/rtmutex.c`` is included into the following production
objects:

* ``kernel/locking/rtmutex_api.o`` on non-RT and RT kernels;
* ``kernel/locking/rwsem.o`` under PREEMPT_RT;
* ``kernel/locking/spinlock_rt.o`` under PREEMPT_RT; and
* ``kernel/locking/ww_rt_mutex.o`` under PREEMPT_RT.

Non-RT ``rwsem.o`` does not include ``rtmutex.c``. Native builds remove every
applicable static C copy and make the three production call sites invoke the
one direct Rust definition. The PREEMPT_RT object audit checks all four
contexts separately. Fallback and C-only restore the complete static body in
each applicable object.

Validation
----------

The focused suite is ``rtmutex_pi_chain_state`` in
``lib/tests/test_rtmutex_pi_chain_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=rtmutex_pi_chain_state
   kunit.filter_glob=rtmutex_pi_chain_state.rtmutex_pi_chain_state_priority_chain
   kunit.filter_glob=rtmutex_pi_chain_state.rtmutex_pi_chain_state_failure_recovery
   kunit.filter_glob=rtmutex_pi_chain_state.rtmutex_pi_chain_state_chain_exit
   kunit.filter_glob=rtmutex_pi_chain_state.rtmutex_pi_chain_state_ownerless_requeue
   kunit.filter_glob=rtmutex_pi_chain_state.rtmutex_pi_chain_state_deadlock_cleanup
   kunit.filter_glob=rtmutex_pi_chain_state.rtmutex_pi_chain_state_repeated_reuse
   kunit.filter_glob=rtmutex_pi_chain_state.rtmutex_pi_chain_state_concurrent_four_workers

The seven cases cover a real two-lock PI priority chain, an injected safe
early exit followed by clean retry, deterministic unchanged-chain and
chain-change exits, ownerless requeue and priority refresh, full-chain
deadlock detection with repeated reference/tree cleanup, repeated chain reuse,
and four concurrent workers. Native-only assertions observe transition stage
counters. Fallback, C-only, and KASAN-test run the same behavioral cases
without Native-only controls.

The deadlock fixture models an independent original lock and blocked lock. The
current task owns the original-lock waiter represented in its PI tree and is
recorded as blocked on the second lock. The walk reaches the expected
``-EDEADLK`` terminal even when ``DEBUG_RT_MUTEXES`` requires a non-null
original waiter, and every fixture tree, task reference, and lock owner is
cleaned for the next iteration.

The final focused matrix records 14 boots across Native, KASAN Native, KCSAN,
PREEMPT_RT, fallback-test, C-only-test, and KASAN-test at SMP1 and SMP4. All
98 selected cases pass with no failure or skip.

The adjacent matrix checks five selectors:

.. code-block:: text

   kunit.filter_glob=rtmutex_pi_transition
   kunit.filter_glob=mutex
   kunit.filter_glob=rwsem
   kunit.filter_glob=futex_pi_owner
   kunit.filter_glob=futex_requeue

The frozen ``rtmutex_pi_transition`` suite runs at SMP4 and passes 8/8. Its
unchanged ``rtmutex_test_block_wake`` case stalls in an SMP1 boot; this is a
Wave 4 harness CPU-count limitation rather than a B3 production regression.
The package does not rewrite that frozen test. ``mutex``, ``rwsem``,
``futex_pi_owner``, and ``futex_requeue`` each run at SMP1 and SMP4. The
result is nine boots with 102 cases, all passing.

Eight formal and four auxiliary unchanged-source ``LLVM=1 W=1 bzImage``
builds complete with zero diagnostics. The 16 formal startup boots at SMP1
and SMP4 disable KUnit and accept only the expected missing-root panic.
Strict-frame checks cover 12 trees and 37 target objects, using 4096 bytes
for KASAN trees and 2048 bytes otherwise, then restore every configuration
and object byte-for-byte.

Object and linked-layout audits prove that Native, KASAN Native, KCSAN,
PREEMPT_RT, Production, and adjacent Rust objects globally define the one
entry, while their applicable C objects retain all 31 helpers and no C copy.
Fallback, non-direct KASAN, and C-only objects define the exact baseline C
body and no Rust entry; C-only has no Rust migration object. The linked direct
images contain one non-empty Rust definition in ``.sched.text`` and fallback
images contain one non-empty static C definition, all unexported.

The 48 external-module probes cover Native, Fallback, C-only, and Production
under GPL and Proprietary licenses. Direct entry references, all 31 helper
references and four control references are rejected by modpost. An ordinary
rtmutex API probe succeeds for both license classes, a public GPL-only
rtmutex API succeeds only for GPL, and public-layout/inline probes succeed
under both classes. Seven negative package gates reject export-class drift,
helper-count drift, helper-prefix drift, missing Fallback C, missing Native
Rust, injected Fallback Rust definitions, and malformed record JSON.

The package passes scoped Rustfmt without formatting shared
``rust/kernel/lib.rs``, Native and Production Clippy with byte-identical object
restoration, Rustdoc, focused Sphinx, whole-new-file and changed-hunk
formatting, strict checkpatch, ``git diff --check``, and commit-email
checkpatch.

Review conditions
-----------------

* Reopen the direct-entry boundary if a C production entry or wrapper defines
  or tail-calls the chain transition, or if a helper chooses retry, exit,
  deadlock, requeue, owner, wake, priority, or release policy.
* Reopen the lock-order boundary if the reverse-order walk can block while
  holding ``pi_lock``, drop interrupts in the wrong order, or publish state on
  a failed wait-lock try.
* Reopen the publication boundary if Rust mutates either tree under the wrong
  lock, publishes priority before the owner PI tree is stable, wakes a stale
  waiter, or does not carry the exact ww-context ordering into WW_RT.
* Reopen the lifetime boundary if any exit drops a task reference twice or
  not at all, dereferences a dropped lock, or leaves a fixture/production
  waiter in either tree after rollback.
* Reopen the visibility boundary if the transition, a helper, or a KUnit
  control becomes externally linkable, a public C tail-call adapter appears,
  an applicable RT context retains a duplicate C body, or Native and the
  exact C fallback diverge.

Risk and exit condition
-----------------------

A layout or owner-decoding defect can follow the wrong lock or wake a stale
waiter. A lock-order defect can sleep while holding ``pi_lock``, retain
IRQs disabled, or deadlock in reverse lock order. A requeue defect can corrupt
the wait tree or owner PI tree, publish priority before the owner snapshot is
stable, or stop deboosting too early. A lifetime defect can free a task while
another chain step borrows it or leak a reference on a terminal path.

The package exits only after the direct transition, 31 justified helpers,
exact complete C fallback and C-only bodies, all applicable compilation
contexts, eight formal and four auxiliary builds, focused failure and
concurrency matrices, adjacent regression, startup checks, strict-frame
restoration, linked object/disassembly ownership, external-module ABI checks,
seven negative gates, lint, documentation, and one signed-off commit
published atomically to the package branch, ``master``, and ``rs`` all pass.
No Stage B gate is created until all six Stage B packages pass.
