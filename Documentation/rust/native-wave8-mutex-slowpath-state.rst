.. SPDX-License-Identifier: GPL-2.0

Wave 8 native mutex slow-path state
===================================

Scope
-----

This Stage B4 package moves the non-RT mutex contention and slow-unlock state
machine from C into Rust. Rust owns one closed protocol: optimistic owner
waiting, wait-list publication and removal, blocked-on and task-state
ordering, signal and wound/wait cancellation, schedule and retry decisions,
proxy-donor selection, direct handoff, wake delivery, and final task-reference
release.

The fixed ``mutex-slowpath-state`` candidate remained qualified because the
two internal production transitions already form the live call edge from the
frozen Wave 7 public Rust wrappers. Moving those transitions moves the
complete decisions after the public wrapper prelude. The public
``mutex_lock()``, ``mutex_unlock()``, and wound/wait entries remain the direct
Wave 7 definitions and are not reopened.

``CONFIG_RUST_MUTEX_SLOWPATH_STATE`` depends on ``RUST``, ``RUST_MUTEX``, and
``!PREEMPT_RT`` and defaults to enabled. The corresponding
``MUTEX_SLOWPATH_STATE_KUNIT_TEST`` option depends on ``KUNIT=y`` and the same
non-RT mutex implementation. Disabling the package restores the complete
pre-B4 C wrappers and slow bodies. C-only disables both Rust layers and enters
the complete C implementation directly. PREEMPT_RT retains the real-time
mutex representation because this non-RT slow path is not part of it.

Production entries
------------------

Rust directly defines ``rust_mutex_lock_slow()`` and
``rust_mutex_unlock_slow()`` in
``rust/kernel/mutex_slowpath_state.rs``. Both remain ordinary internal global
symbols in ``.sched.text`` with no export metadata.

The acquisition transition:

* validates the wound/wait context selected by the frozen public wrapper;
* performs bounded optimistic owner waiting and decides whether the owner,
  rescheduling, wound/wait ordering, or first-waiter state ends spinning;
* acquires ``wait_lock``, handles a concurrent-success retry, initializes the
  waiter, and publishes its task and wound/wait context before list insertion;
* selects wound/wait ordering and executes the retained wound or kill policy
  at the required publication points;
* publishes the intrusive waiter and first-waiter pointer, sets the owner
  WAITERS flag, sets ``current->blocked_on`` under ``blocked_lock``, records
  the waiter state, and publishes current task state in the original order;
* selects interruptible, killable, timeout-free, or wound/wait terminal
  results, removes the waiter, clears blocked-on and owner flags, completes
  contention trace and lockdep records, propagates mtrace, and returns or
  retries with exactly the required lock and preemption discipline; and
* drops every waiter, task-state, blocked-on, and owner publication on every
  acquired, canceled, injected-error, and retry exit.

The slow-unlock transition:

* disables preemption and derives the return address used by the frozen Wave
  7 release protocol;
* snapshots the proxy donor or first waiter while holding the retained raw
  locks, selects a direct handoff target, and acquires exactly one task
  reference for a handed-off waiter;
* clears the selected task's blocked-on relation, publishes the owner
  HANDOFF, PICKUP, and WAITERS state in the retained order, releases the raw
  locks, and wakes the selected task;
* performs the retained debug, locked-with-waiters, release-trace, and
  contended-release observations at their original positions; and
* drops the handed-off task reference exactly once after wake publication and
  restores preemption on every return.

No C definition or tail-call adapter supplies either transition in Native,
KASAN Native, KCSAN, or Production builds. Fallback and C-only retain complete
C implementations of both transitions.

Ownership and ordering
----------------------

Rust owns state selection and publication order. C exposes only individually
bounded layout reads, raw-lock operations, task-state and blocked-on
primitives, scheduler effects, reference operations, intrusive list
operations, trace and lockdep calls, debug checks, and the separate
immune/retained wound/wait policy primitives.

The ordinary acquisition order is ``wait_lock`` then ``blocked_lock`` when the
current task publishes its waiter and blocked-on relation. Optimistic waiting
and scheduling paths drop both raw locks before spinning or sleeping. Rust
must reacquire and republish the relation before continuing the loop after an
optimistic attempt.

Wait-list publication completes before the owner WAITERS bit and visible
waiting state are published. A wounding action occurs only after its waiter
and owner state are visible. A canceled waiter is removed under ``wait_lock``
before owner state is cleared and before the loop retries. Contention trace
completion and lockdep release follow the retained order after the waiter is
removed.

Slow unlock holds preemption disabled while it acquires and releases the raw
locks. The owner is converted to a waiting state and the selected handoff
target is published before lock release and wake delivery. Rust drops the
task reference only after the wake that can make the target runnable. Every
non-handoff exit drops no reference.

The passage of a waiter through insertion, spin, schedule, cancellation,
removal, and reuse has one owner at each step. The wait lock protects list,
first-waiter, and owner handoff state. ``blocked_lock`` protects task blocked-on
state. Task-reference ownership starts only when a waiter is selected for
handoff and ends exactly once after wake publication.

Shared layouts
--------------

The authoritative layouts remain in C:

* ``struct mutex`` contains the encoded atomic owner, raw wait lock, optional
  optimistic-spin storage, first-waiter pointer, debug magic, and optional
  lockdep map.
* ``struct mutex_waiter`` contains its intrusive list node, task pointer,
  optional wound/wait context pointer, and debug magic.
* ``struct task_struct`` contains blocked-on state, its raw lock, the blocked
  donor, task state, rescheduling state, and scheduler links used by wake and
  proxy-execution paths.
* ``struct wake_q_head`` and wake-queue nodes retain the scheduler wake-queue
  layout and acquisition/release contract.
* ``struct ww_mutex``, ``struct ww_acquire_ctx``, and ``struct ww_class``
  retain the wound/wait transaction ABI.

Rust projects these representations through bindings and does not define
parallel mutex, waiter, task, owner, or wake-queue layouts. C remains the
layout owner and keeps every existing field offset, size, alignment, and
external-module layout contract.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* Raw wait and blocked locks, IRQ-save/restore state, nested blocked-lock
  acquisition, and wake-aware raw unlock remain C architecture and lockdep
  primitives. Rust selects when each runs and owns their order.
* Current task-state stores, state barriers, rescheduling queries, signal
  queries, proxy-execution queries, owner-on-CPU checks, nonblocking
  scheduling, and process wake delivery remain C scheduler and task-state
  contracts. Rust selects the state value and terminal action.
* Blocked-on set, get, clear, lock-asserted clear, donor access, and warning
  checks remain C task-layout and lock-order primitives. Rust owns whether to
  publish, compare, clear, retry, or warn at each loop position.
* Task get and put operations remain C reference-counting primitives. Rust
  owns the single handoff reference and its final release position.
* Waiter list initialization, ordered insertion, removal, empty/next reads,
  first-waiter queries, and wound/wait context reads remain C intrusive-list
  and layout primitives. Rust owns placement, publication, cancellation, and
  FIFO or wound-order selection.
* Owner WAITERS and HANDOFF state helpers, contended-lock and mutex-release
  annotations, contention tracing, and contended-release tracing remain C
  owner-week encoding and observability contracts. Rust owns their sequence
  and which branch records them.
* Mutex debug validation, waiter debug add/remove/free/wake checks,
  unlock-with-waiters magic validation, and hung-task blocker bookkeeping
  remain C debug and diagnostics. Rust owns every call position and rollback.
* Wake-queue initialization remains C layout and scheduler-state
  initialization. The drain primitive is the retained wake-aware raw unlock;
  Rust owns when the queue is populated and when wake delivery occurs.
* Wound/wait position search, owner wounding, kill checking, waiter
  checking, and acquired-transaction updates remain the separate retained
  wound/wait policy. Rust owns the ordinary mutex loop and selects when this
  policy is consulted, but does not redefine its transaction ordering.
* Frozen Wave 7 optimistic-spin and owner protocol operations, including OSQ
  entry and owner trylock, preparation, handoff, and observation primitives,
  remain independently owned. Rust B4 selects when to enter them and consumes
  their documented results.
* Inverse-configuration fallback bodies, independently buildable C-only
  bodies, existing C public entries, export metadata, and unselected mutex
  APIs remain C.

No helper chooses optimistic continuation, cancellation, retry, schedule,
direct handoff, wake, or final task-reference release. No public C entry
tail-calls Rust to represent these transitions.

Retained helpers
----------------

Native and Production C objects retain exactly 50 unexported helpers with the
``rust_helper_mutex_slowpath_`` prefix, declared in
``include/linux/mutex-slowpath-rust.h`` and defined in
``kernel/locking/mutex.c``.

* Eleven helpers preserve scheduler predicates, task-state stores and
  barriers, proxy-execution checks, owner-on-CPU checks, scheduling and wake
  effects, and task-reference get and put.
* Six helpers preserve wait-lock IRQ operations, wake-aware unlock, blocked
  lock and nested acquisition, and blocked unlock.
* Five helpers preserve blocked-on set, get, both clear forms, and warning
  checks.
* Seven helpers preserve waiter-list initialization, insertion, removal,
  empty and next reads, first-waiter reads, and wound/wait context reads.
* Seven helpers preserve owner flag updates and lockdep, trace, contention,
  and contended-release annotations.
* Eight helpers preserve debug validation, waiter debug lifecycle, unlock
  validation, and hung-task blocker bookkeeping.
* One helper initializes the wake queue.
* Five helpers preserve wound/wait position search, wounding, kill checks,
  waiter checks, and acquired-transaction state.

The frozen Wave 7 ``rust_mutex_contention_end()`` helper is reused by the
package, so the 50-helper count excludes and does not duplicate it. The four
``rust_mutex_slowpath_state_test_`` controls exist only in Native test
configurations. All helpers and controls are unexported and absent from
module export tables; helpers occur only in applicable Native-family and
Production C objects.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, and Production Rust objects directly define both
slow transitions. Their C objects define neither transition and retain
exactly the 50 helpers. Fallback and non-direct KASAN keep the frozen public
Rust layer and compile complete original C slow bodies under the shared
internal names, with no package helper, control, or Rust slow definition.
C-only disables Rust and retains complete C public and slow bodies with no
Rust migration object.

In Fallback, ``CONFIG_RUST_MUTEX=y`` keeps the frozen Rust public layer and
calls the complete C slow bodies, so C defines both internal transition
symbols without helpers. In C-only, ``CONFIG_RUST_MUTEX=n`` removes that
entire Rust caller layer: the original C public entries own and execute the
complete state directly, so the two internal glue symbols are accurately
absent. The record declares ``c_only_required`` false for both entries; the
gate requires their absence from C-only objects while still requiring their
complete C definitions in Fallback.

PREEMPT_RT with lockdep records both package Kconfig symbols as disabled. Its
``kernel/locking/mutex.o`` remains part of the established real-time mutex
implementation, and no slowpath helper, control, Rust entry, or KUnit object
is expected. The generic package gate preserves its required Rust build-class
expectation while honoring the accurately recorded package and KUnit
expectations for builds where Kconfig explicitly disables the feature. A
reporter regression test covers both configuration matching and KUnit-object
absence; missing Native KUnit objects still fail.

Focused and adjacent tests
--------------------------

The focused suite is ``mutex_slowpath_state`` in
``lib/tests/test_mutex_slowpath_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=mutex_slowpath_state
   kunit.filter_glob=mutex_slowpath_state.mutex_slowpath_state_fifo_handoff
   kunit.filter_glob=mutex_slowpath_state.mutex_slowpath_state_signal_rollback
   kunit.filter_glob=mutex_slowpath_state.mutex_slowpath_state_injected_failure_rollback
   kunit.filter_glob=mutex_slowpath_state.mutex_slowpath_state_optimistic_handoff
   kunit.filter_glob=mutex_slowpath_state.mutex_slowpath_state_ww_kill_rollback
   kunit.filter_glob=mutex_slowpath_state.mutex_slowpath_state_proxy_donor_handoff
   kunit.filter_glob=mutex_slowpath_state.mutex_slowpath_state_repeated_reuse
   kunit.filter_glob=mutex_slowpath_state.mutex_slowpath_state_concurrent_four_workers

The eight cases cover FIFO publication and handoff, injected signal rollback,
one-shot failure after waiter publication followed by complete cleanup,
optimistic acquisition and handoff, wound/wait kill ordering and recovery,
proxy-donor selection and task-reference release, repeated waiter reuse, and
four concurrent workers at SMP4. Failure injection binds to a selected mutex
address so unrelated mutex traffic cannot consume it. Native-only controls
observe stage counts and inject a safe failure point; fallback, C-only, and
KASAN test builds exercise the same behavioral state without those controls.

The focused matrix records 14 starts across Native, KASAN Native, KCSAN,
proxy-execution, fallback-test, C-only-test, and KASAN-test at SMP1 and SMP4.
All 112 selected cases pass with zero failures and zero skips. Eight exact
single-case selectors each run one case and pass 8/8.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=mutex
   kunit.filter_glob=rwsem
   kunit.filter_glob=semaphore
   kunit.filter_glob=waitqueue

They run at SMP1 and SMP4. The matrix records eight boots and 94 cases; all
pass with no failures or skips. The separate PREEMPT_RT with lockdep adjacent
tree records six formal boots for semaphore, waitqueue, and
``rtmutex_pi_chain_state`` with 66 of 66 cases passing. Two auxiliary
qspinlock boots each pass two cases and skip four with explicit virtualization
reasons. The new RT ``mutex.o`` and frozen RT-mutex test object remain
byte-identical to B3.

One preliminary RT ``rtmutex_pi_chain_state_failure_recovery`` run observed
``failure_count=0`` instead of the test's expected one. The same frozen B3
test had the same run-to-run diagnostic before this package. A full rerun
passed 7/7 at SMP1 and SMP4, and byte identity showed that this package did
not change either the RT mutex object or the frozen test.

Validation
----------

Eight formal and six auxiliary unchanged-source ``LLVM=1 W=1 bzImage`` builds
complete with zero diagnostics. The formal set covers Native, Fallback,
C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production.
The auxiliary set covers proxy-execution, focused Fallback, focused C-only,
focused KASAN, cross-consumer adjacent, and RT adjacent configurations.

All 16 formal startup boots at SMP1 and SMP4 disable KUnit and reach only the
expected missing-root panic. A preliminary RT SMP1 log ended after the
identical root-device failure before the panic text appeared, with no other
fatal pattern; the full low-concurrency rerun passed all 16 boots.

Strict-frame checks cover 14 trees and 41 target objects. KASAN trees use
4096 bytes and ordinary trees use 2048 bytes. Every tree produces no
diagnostics and restores its original configuration and object bytes exactly.

Native and Production Clippy pass with byte-identical ordinary object
restoration. The focused Rust source passes rustfmt without formatting the
shared ``rust/kernel/lib.rs``. Changed-hunk clang-format produces no conversion
patch. Strict checkpatch, Rustdoc, focused Sphinx, ``git diff --check``, and
commit-email checkpatch complete without diagnostics after documentation and
MAINTAINERS updates.

Object and helper/adapter audits cover 13 build trees. Native, KASAN Native,
KCSAN, Production, proxy-test, and adjacent Rust objects globally define both
slow transitions and reference exactly the 50 helpers; their C objects define
exactly 50 helpers and neither transition. Fallback, KASAN, C-only, focused
Fallback, focused C-only, focused KASAN, and RT objects retain no native
helper or Rust transition. Baseline function-instruction comparison against
B3 shows no changed, missing, or extra function in Fallback, KASAN, C-only, or
RT ``mutex.o`` objects.

Linked-layout and disassembly checks find exactly one non-empty definition of
each transition in Native, KASAN Native, KCSAN, and Production images, all in
``.sched.text``, with no export metadata. Fallback images retain one static C
definition of each transition. C-only public and slow C bodies remain
non-empty and retain their original export classes.

The 48 external-module probes cover Native, Fallback, C-only, and Production
under GPL and Proprietary licenses. References to either slow entry, all 50
helpers, and four controls are rejected by modpost. Ordinary mutex API probes
succeed under both license classes, a representative GPL-only API succeeds
only for GPL, inline and layout compatibility succeeds under both classes,
and public symbols retain their frozen export categories. Seven negative
package gates reject export-class drift, helper-count drift, helper-prefix
drift, missing Fallback C definitions, missing direct Native definitions,
injected Fallback Rust definitions, and malformed record JSON.

Review conditions
-----------------

* Reopen the direct-entry boundary if a C public or internal entry tail-calls
  Rust, a C helper selects retry, cancellation, optimistic, handoff, wake, or
  release policy, or Native retains a duplicate C slow body.
* Reopen the publication boundary if a waiter, owner state, blocked-on value,
  task state, handoff target, or wake reference becomes visible in a
  different lock or reference order.
* Reopen the cancellation boundary if wound/wait ordering, signal rollback,
  injected failure cleanup, or repeated reuse leaves a waiter, owner flag,
  blocked-on value, lockdep record, or task state behind.
* Reopen the lifetime boundary if a handoff reference is acquired without a
  selected target, released before wake publication, released twice, or
  omitted on a terminal path.
* Reopen the configuration or gate boundary if RT stops recording the
  ``!PREEMPT_RT`` Kconfig state accurately, a production or test symbol leaks
  into the wrong class, a helper or control gains export metadata, or
  Fallback/C-only loses a complete original body.

Risk and exit condition
-----------------------

A layout or owner-decoding defect can corrupt a waiter, first-waiter pointer,
owner flag, or public mutex state. A lock or publication defect can sleep
while holding a raw lock, expose an incomplete waiter or blocked-on relation,
run wounding before the waiter is visible, miss a wake, or deadlock against
the ordinary wait-lock/blocked-lock order.

A cancellation or retry defect can leave a stale task state or blocked-on
relation, remove the wrong waiter, fail an injected rollback, or break FIFO
publication. A handoff defect can wake without publishing ownership, admit or
leak task references, or release a target before it can run. A boundary defect
can retain a public C adapter, let a helper select policy, change an export
class, expose a helper or control, omit the complete inverse body, or make
Native and C-only behavior diverge.

The package exits only after both direct transitions, 50 justified helpers,
exact complete C fallback and C-only bodies, the explicit RT-disabled
configuration, eight formal and six auxiliary builds, focused failure and
concurrency matrices, adjacent and RT regression, startup checks,
strict-frame restoration, linked object and disassembly ownership,
external-module ABI checks, seven negative gates, lint, documentation, and one
signed-off commit published atomically to the package branch, ``master``, and
``rs`` all pass. No Stage B gate is created until all six Stage B packages
pass.
