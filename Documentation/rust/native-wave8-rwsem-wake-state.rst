.. SPDX-License-Identifier: GPL-2.0

Wave 8 native rwsem wake state
==============================

Scope
-----

This Stage B5 package moves the non-RT read-write-semaphore contention,
waiting, and wake state machine from C into Rust. Rust directly defines the
four internal transitions called by the frozen Wave 7 public rwsem layer.
Rust owns reader stealing, waiter publication and removal, optimistic writer
spinning, reader batching, writer handoff, timeout and RT policy, signal
cancellation, task references, wake-queue ordering, failure rollback, and
final state restoration.

The fixed ``rwsem-wake-state`` candidate remained qualified because the four
internal symbols already form a closed production boundary on the live call
edge after the public rwsem fast paths. Moving those symbols moves the
complete decision state rather than a wrapper. The public ``down_read*()``,
``down_write*()``, ``up_read()``, ``up_write()``, and ``downgrade_write()``
entries, count and owner fast paths, reader-steal and writer-count transitions,
conditional-wake classifier, owner encoding, and ``rust/kernel/rwsem_core.rs``
remain the frozen Wave 7 design and are not reopened.

``CONFIG_RUST_RWSEM_WAKE_STATE`` depends on ``RUST``, ``RUST_RWSEM``, and
``!PREEMPT_RT`` and defaults to enabled. The
``RWSEM_WAKE_STATE_KUNIT_TEST`` option depends on ``KUNIT=y`` and the same
non-RT implementation. Disabling the package restores the complete pre-B5 C
slow, wait, wake, and optimistic-spin bodies and their four C adapter entries.
C-only disables both Rust layers and enters the original C public entries
directly. PREEMPT_RT retains the independent rwbase/rtmutex representation
because this non-RT slow and wake implementation is not built there.

Production entries
------------------

Rust directly defines the following four entries in
``rust/kernel/rwsem_wake_state.rs``:

* ``rust_rwsem_down_read_slowpath()``
* ``rust_rwsem_down_write_slowpath()``
* ``rust_rwsem_wake()``
* ``rust_rwsem_downgrade_wake()``

All four remain ordinary internal global symbols with no export metadata.
Their linked and object definitions are single non-empty ``.text`` functions.
No C definition or tail-call adapter supplies them in Native, KASAN Native,
KCSAN, or Production builds.

The reader transition:

* consumes the frozen Wave 7 reader-steal result and performs the matching
  reader-owner diagnostic and wake of queued readers;
* initializes a stack waiter, acquires the raw wait lock, recognizes an empty
  writer-free queue, or publishes the waiter and its count adjustment;
* preserves the original publish-before-wake order, conditional wake
  classification, lock release, wake-queue drain, contention trace, task
  state, and hung-task blocker ordering;
* sleeps, schedules, rechecks signals under the wait lock, removes a canceled
  waiter, wakes the next eligible waiter, completes contention tracing, and
  restores task state; and
* publishes a safe reader wake through one acquired task reference, release
  of ``waiter->task``, and final queue drain, including complete rollback after
  the focused injected failure point.

The writer transition:

* consumes the frozen Wave 7 optimistic-owner and OSQ entries for bounded
  writer spinning, including owner-state transitions, reader timeout,
  nonspinnable marking, rescheduling, RT/deadline rules, and unqueued
  acquisition;
* initializes and publishes the writer waiter, sets or preserves WAITERS,
  performs conditional reader wake with the original lock-drop and reacquire
  order, and publishes task state, write contention trace, and hung-task
  blocker state;
* consumes the frozen Wave 7 writer-count transition for acquisition,
  timeout/RT handoff, strict first-waiter handoff, and waiter deletion;
* releases the wait lock before signal, owner-spin, and scheduling decisions
  after both an ordinary failed attempt and a handoff request;
* retries without sleeping when handoff detects an empty owner, otherwise
  schedules and restores task state; and
* restores owner, waiter, task-state, contention, and lock-event state on
  acquisition or interruption.

Wake transitions acquire the wait lock with the original IRQ policy, classify
and batch at most 256 readers, choose the head writer, transfer task
references, remove only selected readers, and drain the wake queue after
releasing the lock. ``rust_rwsem_downgrade_wake()`` performs only the retained
reader-owned wake class.

Ownership and ordering
----------------------

Rust owns the closure of the wait and wake protocol. The ordinary order is
``wait_lock``, waiter and first-waiter publication, count and owner
publication, lock release, and then wake-queue delivery. A first waiter may be
published while count adjustment follows, but no other task observes the new
member until ``wait_lock`` is released; the count publication completes
before the waiter can continue to sleep.

Reader wake is a two-pass protocol. Rust first moves the selected reader nodes
to a private list and performs one aggregate count update. It then acquires a
task reference for each selected task, publishes ``waiter->task = NULL`` with
release semantics, and transfers the reference into the safely queued wake
entry before draining the queue. No selected reader can disappear because of
the reference-acquisition order.

A writer remains on the list after wake and is removed only when that task
publishes its own acquisition or cancellation under ``wait_lock``. A
handoff request published through the frozen count transition is visible
before Rust releases the lock and evaluates signal, owner-spin, or scheduling.
Every cancellation reacquires the lock, rechecks the waiter's task pointer,
removes the exact linked waiter, and wakes a newly exposed head when required.

Rust owns the stack waiter from initialization through terminal removal. The
raw wait lock protects its list membership, first-waiter pointer, task pointer,
type, timeout, handoff marker, and owner publication. Count atomics protect
phase changes visible to the frozen fast paths. Preemption remains disabled
across optimistic spinning, OSQ entry, count transitions, waiter publication,
and schedule-with-preemption-disabled calls.

Shared layouts
--------------

C remains authoritative for:

* ``struct rw_semaphore``, including atomic count phase bits, atomic owner and
  flags, raw wait lock, first-waiter pointer, optional OSQ storage, debug
  magic, and optional lockdep map;
* ``struct rwsem_waiter``, including its intrusive list node, task pointer,
  type, timeout, and handoff marker;
* ``struct task_struct``, including task state, rescheduling state, RT and
  deadline class, on-CPU state, signal state, and task references;
* ``struct wake_q_head`` and wake-queue nodes; and
* public rwsem and waiter declarations used by external modules.

Rust projects these representations through the generated bindings and does
not define parallel layouts. Every field offset, size, alignment, owner
encoding, and external-module dependency remains owned by C.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* Raw wait-lock irq and irqsave operations, exact irq unlock and restore, and
  lockdep-held assertions remain C architecture and interrupt-discipline
  primitives. Rust selects each acquisition and release position.
* Count atomic read, fetch-add, add-return, add, OR, and AND-not are compact C
  primitives. Rust owns every count delta and phase transition.
* Owner atomic read and write, current-task encoding, reader-owner
  publication, writer-owner publication, nonspinnable marking, and the
  retained nonspinnable clear remain C layout contracts. Rust selects the
  owner value and publication point.
* Intrusive-list init, tail insertion, movement, extraction, deletion, empty
  and first-entry queries, waiter initialization, waiter task and field
  access, and first-waiter updates remain C mechanical layout operations.
  Rust owns policy, placement, comparison, and removal order.
* Current-state stores, running-state restoration, signal queries, scheduling,
  need-resched, RT/deadline queries, owner-on-CPU observation, barriers, and
  CPU relax remain C scheduler and task-state effects. Rust owns when they
  run and how every outcome is handled.
* Task-reference get, waiter-pointer release and acquire publication, and wake
  queue initialization, emptiness, unsafe and safe add, and drain remain C
  lifetime and scheduler primitives. Rust owns task selection, reference
  count, transfer, and final release.
* Hung-task blocker publication and clearing, contention tracing, lock-event
  updates, reader-owner debug warnings, and lockdep preemption checks remain
  C observability and diagnostic contracts. Rust owns every call site and
  rollback order.
* Frozen Wave 7 reader-steal, fast count, owner, writer-count, conditional
  wake, writer-owner, reader-owner query, and public release decisions are
  reused as independently owned entries. Frozen Wave 8 OSQ and optimistic
  owner primitives are consumed at the same boundaries. The package neither
  duplicates nor rewrites those state machines.
* The complete inverse C body, original C adapter implementations, original
  C-only public API and export metadata remain in C.

No helper decides reader batching, optimistic continuation, handoff, signal
rollback, wake selection, or task-reference release. No C public entry or C
internal tail-call adapter represents the selected transitions in Native
builds.

Retained helpers
----------------

Native and Production C objects retain exactly 55 unexported helpers with the
``rust_helper_rwsem_wake_`` prefix. Their declarations are in
``include/linux/rwsem-wake-rust.h`` and their definitions are in
``kernel/locking/rwsem.c``.

* Twelve help with scheduler predicates, task-state stores, barriers, CPU
  relax, hung-task blockers, and task ownership observation.
* Three encapsulate the retry deadline, jiffies expiry predicate, and
  scheduler clock.
* Five preserve the raw wait-lock IRQ operations and held-lock assertion.
* Five preserve count atomic operations.
* Eight preserve waiter initialization and waiter field publication or
  observation.
* Eight preserve intrusive waiter-list and temporary wake-list operations.
* Eight preserve first-waiter access, task-reference acquisition, and wake
  queue initialization, addition, observation, and drain.
* Six preserve preemption assertions, contention trace calls, lock-event
  updates, and reader-owner diagnostics.

The four ``rust_rwsem_wake_state_test_`` controls observe stages or inject the
single safe failure after waiter publication. They exist only in Native test
configurations and are absent from Production and every inverse build. All 55
helpers and four controls are unexported and absent from module export
tables.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, Production, proxy-test, and adjacent Rust objects
directly define all four transitions and reference exactly the 55 helpers.
Their C objects define the 55 helpers, no selected transition, and no
``rwsem_mark_wake()`` or ``rwsem_spin_on_owner()`` state body.

Fallback and non-direct KASAN keep the frozen public Rust rwsem layer, disable
the package, and compile all four C adapter definitions plus the complete
original slow, wait, wake, and spin state. Focused Fallback and KASAN-test
keep the same complete C path with the shared observable KUnit suite. C-only
disables both Rust layers and compiles the original public C entries and
complete C state directly. The four internal Rust glue entries are therefore
absent from C-only and its record marks ``c_only_required`` false for all
four. The gate still requires the four C definitions in Fallback and checks
that no internal Rust adapter leaks into C-only.

PREEMPT_RT with lockdep records the package and KUnit options disabled. Its
objects contain no B5 entry, helper, control, or KUnit test object. The frozen
RT rwsem and RT-mutex objects remain unchanged from B4.

The package conditionally wraps the original C body without changing its
text. Moving the existing ``rust_rwsem_clear_nonspinnable()`` helper outside
that conditional keeps the frozen Wave 7 primitive available when the C slow
state is disabled. Its operation remains the same predicated atomic
``RWSEM_NONSPINNABLE`` clear. A byte comparison proves that the remaining
1209-line original C body is identical with B4 after relocating that helper.
Normalized object comparison shows no other changed function in Fallback or
KASAN, no changed function in C-only, and a byte-identical RT object.

Focused and adjacent tests
--------------------------

The focused suite is ``rwsem_wake_state`` in
``lib/tests/test_rwsem_wake_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=rwsem_wake_state
   kunit.filter_glob=rwsem_wake_state.rwsem_wake_state_reader_batch
   kunit.filter_glob=rwsem_wake_state.rwsem_wake_state_writer_handoff
   kunit.filter_glob=rwsem_wake_state.rwsem_wake_state_handoff_timeout
   kunit.filter_glob=rwsem_wake_state.rwsem_wake_state_signal_rollback
   kunit.filter_glob=rwsem_wake_state.rwsem_wake_state_injected_failure_rollback
   kunit.filter_glob=rwsem_wake_state.rwsem_wake_state_optimistic_owner_change
   kunit.filter_glob=rwsem_wake_state.rwsem_wake_state_repeated_reuse
   kunit.filter_glob=rwsem_wake_state.rwsem_wake_state_concurrent_four_workers

The eight cases exercise an eight-reader batch, first-writer acquisition and
handoff, timeout handoff marking, interruptible signal rollback, one-shot
failure injection after publication and retry recovery, optimistic owner
change and nonspinnable termination, sixteen rounds of waiter reuse, and four
concurrent reader/writer workers over 200 operations each. In native builds,
binding failure injection to a selected semaphore prevents unrelated traffic
from consuming it. Fallback, C-only, and KASAN-test exercise the same
observable cases without native-only controls.

The focused matrix records 14 boots across Native, KASAN Native, KCSAN,
proxy-test, Fallback-test, C-only-test, and KASAN-test at SMP1 and SMP4. All
112 selected cases pass with zero failures and zero skips. Eight exact
single-case selector boots pass 8/8.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=mutex
   kunit.filter_glob=rwsem
   kunit.filter_glob=semaphore
   kunit.filter_glob=waitqueue

Eight adjacent boots cover 94 cases at SMP1 and SMP4: 22 mutex, 20 rwsem, 14
semaphore, and 38 waitqueue cases. All pass without skips or failures.

The PREEMPT_RT with lockdep adjacent matrix runs semaphore, waitqueue,
qspinlock, and ``rtmutex_pi_chain_state`` at SMP1 and SMP4. Eight boots select
78 cases: 70 pass and eight qspinlock cases skip through the established
hypervisor expectation, one two-case run in each boot. A preliminary matrix
observed the frozen B3 ``rtmutex_pi_chain_state_failure_recovery`` diagnostic
``failure_count=0`` instead of one at SMP4. B3/B4 had recorded the same
run-to-run behavior. The relevant frozen RT-mutex, qspinlock, and test objects
matched B4 byte-for-byte, and the low-concurrency full rerun passed all
non-skipped cases at SMP1 and SMP4. No frozen test was modified.

Validation
----------

Fourteen unchanged-source ``LLVM=1 W=1 bzImage`` builds complete without
diagnostics. The eight formal trees cover Native, Fallback, C-only, KASAN,
KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production. Six auxiliary
trees cover proxy-test, focused Fallback, focused C-only, focused KASAN,
adjacent consumers, and RT adjacent consumers.

All 16 formal startup boots at SMP1 and SMP4 disable KUnit and terminate only
at the expected missing-root panic. These checks include Production at both
SMP sizes.

Strict-frame checks cover 14 trees and 42 target objects. KASAN trees use a
4096-byte frame limit and the other trees use 2048 bytes. Strict and restored
builds have no diagnostics; restoring the original configuration reproduces
every target object byte-for-byte.

Native and Production Clippy pass and restore their ordinary Rust objects
byte-for-byte. The focused Rust source passes rustfmt without formatting the
shared ``rust/kernel/lib.rs``. Changed-hunk clang-format produces no required
conversion patch. Rustdoc, focused Sphinx, ``git diff --check``, strict
checkpatch, and commit-email checkpatch pass after documentation and
MAINTAINERS updates.

Object and helper/adapter audits cover all 14 trees. They establish the exact
55-helper prefix and count, four direct Rust entries in every applicable
object, four complete C adapters in Fallback, complete original public C
entries and export metadata in C-only, unexported visibility, the reuse of 32
frozen Wave 7 C helpers, removal of the two C state-body symbols, and absence
of all B5 symbols in both RT objects.

Linked-layout checks cover Native, KASAN Native, KCSAN, Production, Fallback,
KASAN, and C-only. Every direct entry has one linked global definition, one
non-empty ``.text`` object definition, one disassembly label, and no export.
Fallback retains one global C definition of each adapter. C-only retains
non-empty exported public paths, unexported internal slow functions, and the
complete ``rwsem_mark_wake()`` and ``rwsem_spin_on_owner()`` bodies.

The 48 external-module probes cover Native, Fallback, C-only, and Production
under GPL and Proprietary licenses. References to the four internal entries,
all 55 helpers, and four controls are rejected by modpost. Ordinary rwsem
``down_read()``, ``up_read()``, ``down_write()``, and ``up_write()`` probes
succeed under both license classes, a layout/atomic inline probe succeeds
under both, and the existing ``mutex_lock_io()`` GPL-only control succeeds
only for GPL. Seven negative package gates reject export-class drift, helper
count drift, helper-prefix drift, missing Fallback C definitions, missing
direct Native definitions, injected Fallback Rust definitions, and malformed
record JSON.

Review conditions
-----------------

* Reopen the direct-entry boundary if a C internal entry tail-calls Rust, a C
  helper chooses optimistic spin, reader batching, handoff, wake, rollback,
  or reference-release policy, or a Native object retains a duplicate slow,
  wake, waiter, or optimistic-spin body.
* Reopen the publication boundary if a waiter, first-waiter pointer, count
  phase, owner value, task state, wake queue, or task reference becomes
  visible in a different lock, ordering, or reference sequence.
* Reopen the cancellation boundary if signal, timeout, RT, injected failure,
  or repeated reuse leaves a waiter, count bit, owner value, task state,
  contention record, blocker, or wake reference behind.
* Reopen the lifetime boundary if a selected reader task reference is
  acquired after pointer release, released before wake publication, leaked,
  or released twice, or if a writer waiter is removed by the waker.
* Reopen the inverse boundary if disabling the package changes original C
  policy, C-only loses a public path or export, a helper or control gains
  export metadata, or a B5 symbol appears in RT.

Risk and exit condition
-----------------------

A shared-layout or owner-encoding defect can corrupt waiter membership,
first-waiter linkage, count phase bits, reader ownership, or spin-owner
observation. A raw-lock or ordering defect can publish an incomplete waiter,
block a waker while making a handoff decision, sleep with the wait lock held,
miss a signal, or deadlock against retained lock or wake-queue order.

A reader-batch defect can decrement a grant too early, awaken a task without
a reference, clear a live task pointer too soon, or leave readers queued. A
writer defect can request handoff without visibility, skip a signal check,
wake a non-first writer, remove the wrong waiter, or acquire without
publishing owner state. An inverse or configuration defect can retain a C
adapter, let a helper choose policy, expose an entry, helper, or control,
change an export class, omit a complete C body, or compile a B5 symbol in RT.

The package exits only after the four direct entries, 55 justified helpers,
exact complete C fallback and C-only paths, explicit RT-disabled configuration,
eight formal and six auxiliary builds, focused failure and concurrency
matrices, adjacent and RT regression, startup checks, strict-frame restoration,
linked layout and disassembly ownership, external-module ABI checks, seven
negative gates, lint, documentation, and one signed-off commit published
atomically to the package branch, ``master``, and ``rs`` all pass. No Stage B
gate is created until all six Stage B packages pass.
