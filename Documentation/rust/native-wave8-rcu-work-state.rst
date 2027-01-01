.. SPDX-License-Identifier: GPL-2.0

Wave 8 native RCU work state
============================

Scope
-----

This package owns the closed handoff from a queued ``struct rcu_work`` through
one RCU grace period and the frozen workqueue execution layer, plus the
pending and idle completion observed by the public flush operation. It starts
at admission of one PENDING token, publishes the target workqueue before the
RCU callback, transfers the inner work into the workqueue only after the grace
period, and ends after both the RCU half and the work half are idle.

Rust directly defines three production entries in
``rust/kernel/rcu_work_state.rs`` and owns admission, duplicate rejection,
disabled-inner-work rejection, target publication, callback publication,
post-grace queue publication, pending/idle flush selection, three injected
failure points, rollback, and final publication.

The fixed ``delayed-work-state`` candidate was rejected before code changes.
Delayed-work expiration, ordinary work cancellation, disabling, synchronous
draining, and re-enable operations share the same ``work_struct`` state word
and workqueue execution core. Migrating only the delayed-work alias would
leave the governing C ``__cancel_work()``, disable, drain, and enable state
machine in place. Expanding the package to own those operations would absorb
the general workqueue lifecycle that remains frozen below it.

The replacement is ``rcu-work-state``. It owns the closed protocol between
the RCU grace-period subsystem and the already frozen workqueue and RCU
callback layers. It does not own timer expiry, delayed-work aliases, general
work cancellation or disabling, worker pools, idle-worker management,
rescuer state, RCU callback storage rules, grace-period accounting, or RCU
tasks.

``CONFIG_RUST_RCU_WORK_STATE`` depends on ``RUST`` and defaults to enabled.
``CONFIG_RCU_WORK_STATE_KUNIT_TEST`` depends on ``KUNIT`` and defaults to
``KUNIT_ALL_TESTS``. The public lifecycle case runs with either the complete
C implementation or the native Rust implementation; the remaining cases
require native Rust.

Production entries
------------------

Rust directly defines these three production entries:

* ``rcu_work_rcufn()`` -- direct RCU callback that transfers a published inner
  work item into its target workqueue; unexported.
* ``queue_rcu_work()`` -- PENDING admission, target publication, and RCU
  callback publication; ordinary export.
* ``flush_rcu_work()`` -- grace-period barrier followed by work flush for a
  pending item, or direct work flush for an idle item; ordinary export.

No selected C entry remains as a tail-call shell. The complete original C
callback, queue, and flush bodies remain guarded in ``kernel/workqueue.c``.
The public ``queue_rcu_work`` and ``flush_rcu_work`` export records remain
outside the selected implementation branches.

``queue_rcu_work`` and ``flush_rcu_work`` retain their ordinary export class
in Native, Fallback, C-only, and Production. ``rcu_work_rcufn`` remains
unexported in every role. The package adds no public export category.

State transitions
-----------------

``queue_rcu_work()`` rejects an injected failure at entry without changing
the inner work. It projects the embedded ``work_struct``, snapshots its atomic
state word, and uniquely claims PENDING. Duplicate admission returns false.
A disabled inner work is rejected through the retained
``clear_pending_if_disabled()`` warning contract, which releases the claimed
bit and returns false. An injected failure after the claim restores the saved
word before any RCU or target publication, returns false, and makes the same
object immediately reusable. The successful path stores the target workqueue
before ``call_rcu_hurry()`` publishes the direct Rust callback, then returns
true.

``rcu_work_rcufn()`` derives the containing ``rcu_work`` from the callback
head, disables local interrupts, reads the target workqueue and embedded work
that were published before the callback became visible, enters the frozen
workqueue queueing operation, and restores local interrupts. The callback
does not allocate, acquire a new lock, or republish target state.

``flush_rcu_work()`` projects the inner work and reads the retained PENDING bit.
For a pending item it waits through ``rcu_barrier()`` and then flushes the
inner work, returning true. For an idle item it performs only the retained
work flush and returns its result. An injected failure before the pending
barrier or idle flush returns false without clearing the real pending or
queued state. The caller retains the established no-concurrent-new-queue
contract when interpreting the idle result.

Three Native failure points occur at:

1. admission, before PENDING is claimed;
2. after PENDING is uniquely claimed and the saved state word is captured,
   before the target or RCU callback is published;
3. flush entry, before either the pending barrier or the idle work flush.

Rust restores the saved PENDING word at point 2 and leaves genuine workqueue
state intact at point 3, so a clean retry completes. No injected failure
occurs after target publication, RCU callback publication, or workqueue
execution. Production paths contain no artificial failures.

Ownership and concurrency
-------------------------

C retains the ``struct work_struct``, ``struct rcu_work``, ``struct rcu_head``,
and opaque ``struct workqueue_struct`` layouts; the atomic work-state word and
PENDING bit storage; IRQ-state primitives; RCU callback ABI and
``call_rcu_hurry()``; ``rcu_barrier()``; the frozen workqueue queue and flush
implementations; the retained disabled-work warning; workqueue and outer
object lifetime; callback context; and the complete original C state machine.

Rust adds no field, lock, timer, or callback registration state. PENDING is
the single per-object admission token shared through the retained atomic work
word. Target publication happens before the callback is made visible, and the
callback cannot run until a grace period after that publication. The outer
object must remain live through the callback and subsequent work execution.
The target workqueue remains the lifetime authority used by the frozen
workqueue layer.

Independent ``rcu_work`` objects can progress concurrently through the shared
RCU grace period and workqueues because their PENDING tokens and outer
contexts are disjoint. The RCU subsystem retains global grace-period
serialization and the workqueue retains global execution and flushing order.
Rust introduces no ordering across distinct objects.

Retained helpers
----------------

C retains exactly 15 helpers with the prefix ``rust_helper_rcu_work_``.
Declarations are in ``include/linux/workqueue-rcu-work-rust.h`` and
definitions are in ``kernel/workqueue.c``:

* work-state claim, read, restore, disabled-rejection, and pending projection;
* embedded-work, target-workqueue set/get, and RCU-head container projection;
* RCU callback publication and grace-period barrier primitives;
* local-IRQ manipulation;
* frozen workqueue queue and flush primitives.

Each helper has one owner boundary, is unexported, is nonempty where it
performs executable work, and has no tail call to a selected entry. The four
Native test controls use the distinct prefix ``rust_rcu_work_test_`` and are
not helpers.

Failure injection compiles out in Production, formal PREEMPT_RT, fallback,
and C-only roles. Those direct non-test Rust objects reference 14 helpers and
omit the rollback-only save/restore helper. Native, KASAN Native, KCSAN,
Native adjacent, and RT adjacent roles retain all 15 helpers and all four
controls for failure injection and rollback recovery.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, Native
adjacent, and RT adjacent Rust objects directly define the callback, queue,
and flush entries. Native, KASAN Native, KCSAN, Native adjacent, and RT
adjacent KUnit roles register the focused fixture and contain all four test
controls.

With the direct Rust config disabled, all three original C bodies remain
complete in ``kernel/workqueue.c``. C-only disables ``CONFIG_RUST`` and builds
those bodies independently. Fallback and C-only objects contain no direct
Rust definition, helper, or control leakage. Fallback-test, C-only-test, and
KASAN-test execute the public real-``rcu_work`` case through the complete C
implementation.

Focused and adjacent tests
--------------------------

The focused suite is ``rcu-work-state`` in
``lib/tests/test_rcu_work_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=rcu-work-state
   kunit.filter_glob=rcu-work-state.rcu_work_test_public_lifecycle
   kunit.filter_glob=rcu-work-state.rcu_work_test_duplicate_pending_state
   kunit.filter_glob=rcu-work-state.rcu_work_test_pending_flush_state
   kunit.filter_glob=rcu-work-state.rcu_work_test_failure_rollback
   kunit.filter_glob=rcu-work-state.rcu_work_test_reuse_cycle_state
   kunit.filter_glob=rcu-work-state.rcu_work_test_concurrent_four_workers

Direct roles run all six cases. Inverse roles run only the public lifecycle
case. The public case uses a real initialized ``rcu_work``, the default
unbound workqueue, the actual RCU grace period, and the frozen workqueue
execution and flush paths. The focused cases cover duplicate admission,
pending flush behind a blocked workqueue item, idle flush, all three injected
failures with rollback and retry, eight reuse cycles, and four isolated
workers performing eight cycles each at SMP4 with 32 total completed items.
SMP1 skips only the four-worker case.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=rcu_callback_lifecycle
   kunit.filter_glob=workqueue_work_lifecycle
   kunit.filter_glob=workqueue_pool_lifecycle
   kunit.filter_glob=workqueue-rescuer-state
   kunit.filter_glob=rcu-tasks-state

They verify the frozen RCU callback lifecycle, ordinary work lifecycle,
worker-pool lifecycle, rescuer state, and RCU tasks state across direct,
inverse, KASAN, and real PREEMPT_RT roles.

Verification evidence
---------------------

The final build matrix passes 13 ``LLVM=1 W=1`` roles with zero package
diagnostics. Direct and adjacent roles were rebuilt after the final KUnit
worker-lifecycle correction. The inverse non-test roles exclude that
test-only correction through their preprocessor configuration and were
checked against byte-equivalent archived objects.

The focused KUnit matrix starts 14 kernels, selects 54 cases, passes 50,
skips the four expected SMP1 concurrency cases, and fails none. Thirteen
exact-selector starts pass all 18 selected suite/case results.

The adjacent matrix starts 50 kernels over five roles. It selects 298 cases,
passes all 298, and has no skips or failures. The final sequential startup
matrix accepts all ten SMP1/SMP4 frames; every frame contains only the
expected missing-root panic and no KUnit activity or extra fatal pattern.

Ownership and helper/adapter checks cover 13 roles, three direct entries, 15
helpers, and four controls. Disassembly covers the seven direct Rust roles,
including helper reachability, state branches, and callback, queue, and flush
ordering. Strict-frame restoration passes ten roles and 24 objects with
identical configuration bytes, strict ``FRAME_WARN`` builds, and restored
object hashes.

All 48 external-module probes pass, and all seven negative gates reject their
intended mutations. Native and Production Clippy and rustdoc are clean;
restoring the ordinary Rust objects after Clippy produces bytes identical to
the formatted builds. Focused Sphinx, strict checkpatch, commit-email format,
diff, Rustfmt, Clippy, Rustdoc, and changed-hunk formatting checks pass.

External-module ABI
-------------------

GPL and proprietary modules compile the unchanged ``work_struct``,
``rcu_work``, and ``rcu_head`` layouts. Both license classes link ordinary
``queue_rcu_work()``, ``flush_rcu_work()``, and retained ``queue_work_on()``
and reject GPL-only ``flush_work()`` without the GPL license. Both classes
reject the
unexported ``rcu_work_rcufn()`` entry, all 15 helpers, and all four Native
test controls. Native, Fallback, C-only, and Production publish the identical
selected export table.

Risk: A PENDING, publication, ordering, flush, or rollback defect can admit
one work item twice, publish a callback before its target, run work before
the grace period, lose PENDING after an injected failure, wait for the wrong
half, or return an idle/pending result inconsistent with the real queue
state. A configuration defect can retain a C tail-call adapter, leak a helper
or control, compile artificial failures into Production, omit a direct role,
lose C-only or Fallback support, or change an ordinary export category.

Exit condition: Remove a retained boundary only when Rust can own its named
work or RCU layout, atomic PENDING storage, IRQ-state rule, RCU callback ABI,
grace-period barrier, frozen workqueue entry, disabled-work warning, lifetime
contract, or export metadata without changing callback order, publication,
flush result, rollback, concurrency, or external-module ABI. The package exits
only after all three direct definitions, the complete 15-helper boundary, full
Fallback and C-only implementations, and every required build, focused,
failure, concurrency, adjacent, startup, frame, ownership, disassembly, ABI,
negative-gate, lint, documentation, and package check pass.
