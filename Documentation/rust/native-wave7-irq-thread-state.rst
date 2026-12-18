.. SPDX-License-Identifier: GPL-2.0

Wave 7 native threaded IRQ state
================================

Scope
-----

This package closes threaded-IRQ creation, readiness, wake selection, wait,
forced setup, normal and forced execution, secondary dispatch, oneshot
completion, abnormal exit cleanup, and final stop.
``CONFIG_RUST_IRQ_THREAD_STATE`` depends on ``RUST``, ``SMP``, and
``IRQ_DOMAIN``.
It selects direct Rust definitions for the fifteen production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these fifteen production entries:

* ``irq_wake_thread()``
* ``irq_thread()``
* ``irq_wait_for_interrupt()``
* ``irq_thread_check_affinity()``
* ``irq_thread_fn()``
* ``irq_forced_thread_fn()``
* ``irq_finalize_oneshot()``
* ``irq_wake_secondary()``
* ``irq_thread_set_ready()``
* ``wake_threads_waitq()``
* ``wake_up_and_wait_for_irq_thread_ready()``
* ``irq_setup_forced_threading()``
* ``setup_irq_thread()``
* ``irq_thread_dtor()``
* ``irq_stop_thread()``

Only ``irq_wake_thread()`` preserves its GPL export class.
The other fourteen entries remain internal without module exports.

Rust ownership
--------------

``rust/kernel/irq_thread_state.rs`` holds the direct implementations with
their original signatures.
Rust owns action selection and dispatch, forced-threading policy, secondary
action creation and publication, thread creation result handling, task
reference publication, thread binding order, deferred affinity reconciliation,
readiness publication, wake and stop draining, run-loop ordering, forced
execution context bracketing, callback dispatch, handled-count recording,
oneshot completion, active-count release, abnormal exit recovery, and final
stop synchronization.
No C public entry uses a tail call into Rust.

The public wake path returns without action when the descriptor is missing.
It rejects per-CPU device identifiers with the retained diagnostic.
It holds the saved descriptor lock across action matching and wake selection.
The selected action wakes only when it owns a thread.
The wake path stops scanning at the first matching device identifier.

The thread run loop publishes readiness before dispatch.
It selects the secondary scheduling policy only for the forced secondary
primary handler.
It snapshots the forcing policy once for the loop.
It cancels regular exit task work before it clears the exit-work bit.

The wait path performs deferred affinity reconciliation before it tests stop.
When stop and a pending run coincide, it runs one final action.
Every return to the handler or exit restores the current task to runnable.

The oneshot completion path retries after an in-progress hard handler.
It retries with the chip bus lock and descriptor lock released.
It preserves a pending action run bit.
It unmasks a threaded IRQ only when the final oneshot mask is empty, the IRQ
is enabled, and the IRQ remains masked.

The abnormal-exit path reports an active thread, releases an outstanding run,
finalizes stale oneshot state, and clears exit-work completion last.
The stop path stops and releases the owned task reference before it waits for
that exit-work bit.

C retains descriptor, IRQ data, action, thread, waitqueue, thread mask,
task-work, and callback layouts.
C also retains descriptor lookup, list reads, flags and field accessors,
raw locks, waitqueues, thread masks, active and handled counters, kthread
creation, task references, CPU binding, scheduler policy, task work, current
task state, context switching, local bottom-half and interrupt control,
oneshot unmask callbacks, diagnostics, and complete fallback bodies.

Retained C boundary
-------------------

The C boundary contains 77 helpers in
``include/linux/irq-thread-state-rust.h``.
The helper prefix is ``rust_helper_irq_thread_state_``.
Every helper is enabled only with ``CONFIG_RUST_IRQ_THREAD_STATE``.
Each helper provides one layout read or write, retained primitive, lock
transition, callback operation, scheduler operation, diagnostic, or task-work
operation.
The direct internal wake primitive ``__irq_wake_thread()`` is declared by the
same package header and is not part of the helper count.

Four additional C controls start with
``irq_thread_state_test_``.
They are enabled only with ``CONFIG_IRQ_THREAD_STATE_KUNIT_TEST``.
They remain outside the 77-helper production prefix.
Rust adds seven test observation functions under
``rust_irq_thread_state_test_``.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - IRQ descriptor, IRQ data, action, thread, waitqueue, thread-mask, and
       task-work layouts
     - C embedded state fields, list links, callback pointers, waitqueues,
       thread masks, task references, and embedded task-work storage
     - Retained layouts preserve the crate and callback boundary. Rust reads
       reviewed state and owns selection, publication, ordering, completion,
       recovery, and release decisions.
     - oneshot, forced, concurrency, all-entry observation, entry and progress
       failures, four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Action flags, handlers, device identifiers, and descriptor state
     - C action flag tests and updates, callback presence and role queries,
       device identifiers, descriptor relation, state queries, and counter
       operations
     - Retained accessors project reviewed fields. Rust owns every transition
       condition, role decision, callback choice, result conversion, and
       rollback path.
     - oneshot, forced setup, public wake, secondary dispatch, all-entry
       observation, failure matrices, and object audits.
   * - Thread creation, references, binding, scheduling, and stop
     - C kthread creation, task-reference acquisition and release, CPU binding,
       FIFO policy selection, task wake, stop-and-put, and exit-work wait
     - Retained operations preserve the task lifetime and scheduler contract.
       Rust owns creation ordering, error propagation, reference publication,
       binding order, deferred retry, and final wait.
     - thread setup, readiness, stop, abnormal exit, concurrency, four workers,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Descriptor locks, chip bus locks, oneshot masks, and active counters
     - C raw descriptor lock variants, chip bus lock and synchronization,
       oneshot mask reads and writes, active and handled counters, progress,
       disabled and masked queries, wake, and unmask
     - Retained primitives enforce lock order and mask ownership. Rust owns
       retry, preservation, decrement-and-wake, final unmask, and completion
       order.
     - oneshot completion, abnormal exit, public wake, active release,
       progress failures, concurrency, four workers, and diagnostic configs.
   * - Callback invocation, task work, current context, and diagnostics
     - C thread callback invocation, bottom-half and local-IRQ control,
       kthread stop query, current-state transitions, scheduling, current
       task flags, task-work operations, affinity reconciliation, and report
       callbacks
     - Retained primitives preserve callback and task context contracts. Rust
       owns invocation order, context brackets, task-work lifetime, exit
       recovery, and diagnostic decisions.
     - forced execution, abnormal exit, task-work observation, public wake,
       entry and progress failures, concurrency, and diagnostic configurations.
   * - Direct symbols, configuration, 77 helpers, and KUnit controls
     - Rust entry module, C declarations, export metadata, complete fallback
       definitions, four C test controls, seven Rust observers, and the KUnit
       object
     - Rust directly defines all fifteen entries. C retains complete fallback
       and C-only implementations, exactly 77 helpers, and four controls.
       One entry preserves GPL export and fourteen remain internal.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, adjacent tests, and KUnit
       isolation.

Risk
----

A wake-selection defect can skip a matching action, wake the wrong action,
scan past the first match, or wake a thread after the final active decrement.
A setup defect can allocate a secondary action after partial publication,
lose an owned task reference, bind in the wrong order, or clear a deferred
affinity retry.
A wait defect can lose a final stop-time run, return in the wrong task state,
or fail to release an active count.
A oneshot defect can clear another action's mask, retry while a hard handler
is in progress, or unmask an IRQ with a live mask or disabled state.
A forced-execution defect can return without the original bottom-half and
interrupt context, or leave a secondary wake outside the descriptor lock.
An abnormal-exit defect can suppress the active-thread diagnostic, retain an
active count, leave a stale oneshot mask, or clear exit-work before cleanup.
A stop defect can put the wrong task reference or return before abnormal exit
cleanup has finished.
A lock-order defect can hold the descriptor lock across scheduling, callback,
oneshot, or task-work work.
A test-control defect can observe unrelated callers, retain an injected
failure, or expose production test symbols.

Exit condition
--------------

Remove a row when Rust can own the named layout or primitive without an
opaque projection or unsafe shared access.
This package exits only when Native and Production directly define all fifteen
entries.
C must retain exactly 77 helpers and four KUnit controls as the complete new
boundary.
One entry must preserve its GPL export class and fourteen entries must remain
internal.
No public C tail-call adapter may remain for this boundary.
Fallback and C-only must retain complete implementations.
The focused, adjacent, diagnostic, symbol, disassembly, ABI, boot,
documentation, and formatting gates must pass.

Review conditions
-----------------

* Reopen the boundary when Rust can own lock, waitqueue, kthread, task-work,
  scheduler, signal-mask, or callback layout without a C projection or
  coupling.
* Reopen the boundary when the C helper count, helper prefix, direct wake
  primitive, export metadata, or fallback ownership changes.

Ordering and invariants
-----------------------

1. ``irq_wake_thread()`` returns without action when the IRQ has no
   descriptor.
2. A per-CPU device identifier rejects the public wake and emits the retained
   diagnostic.
3. Public wake holds the descriptor lock with saved IRQ state while it scans
   the action list.
4. Public wake stops at the first device-identifier match.
5. Public wake invokes ``__irq_wake_thread()`` only for a matching action that
   owns a thread.
6. ``irq_thread()`` publishes readiness before it selects a scheduling policy
   or enters the run loop.
7. A forced secondary primary handler selects its secondary FIFO policy.
   Other interrupt threads select the primary FIFO policy.
8. The run loop snapshots forced-threading state once after readiness.
9. The run loop records exit-work, initializes task work, and registers task
   work before the first wait.
10. ``irq_wait_for_interrupt()`` reconciles deferred affinity before it tests
    for stop.
11. A stop request with a pending run bit consumes that final run.
12. A stop request without a pending run bit returns a nonzero stop result.
13. A normal run bit consumes one run and returns a zero run result.
14. Every handler or exit return restores the task to runnable state.
15. The run loop exits only after a nonzero wait result.
16. The regular exit path cancels this thread's task work before it clears
    exit-work.
17. ``irq_thread_fn()`` invokes the action thread callback once, increments
    handled state only for ``IRQ_HANDLED``, and finalizes oneshot afterward.
18. ``irq_forced_thread_fn()`` disables bottom halves before non-RT local
    interrupts.
19. The forced path restores non-RT local interrupts before it restores bottom
    halves on success and progress rollback.
20. ``wake_threads_waitq()`` decrements the active count once and wakes
    descriptor waiters only at zero.
21. A missing secondary action emits the retained warning without taking the
    descriptor lock.
22. Secondary wake holds the descriptor IRQ lock across
    ``__irq_wake_thread()`` and releases it before return.
23. Deferred affinity reconciliation clears its retry bit only when that bit
    is set.
24. Progress rollback restores interruptible state and re-arms deferred
    affinity retry.
25. A failed affinity scratch-mask allocation re-arms deferred affinity retry.
26. Oneshot completion skips interrupts without oneshot state and skips the
    forced secondary primary handler.
27. Oneshot completion acquires the chip bus lock before the descriptor lock.
28. An in-progress hard handler releases both locks before the completion path
    relaxes and retries.
29. A pending run bit preserves the action's oneshot mask and releases both
    locks.
30. Oneshot completion clears only the current action's mask.
31. The completion path unmasks only when all oneshot masks are empty, the IRQ
    is enabled, and the IRQ remains masked.
32. Readiness sets the ready bit and wakes descriptor waiters after that bit.
33. Wait-for-ready ignores a null action or thread.
34. Wait-for-ready wakes the action thread before it waits for the ready bit.
35. Forced setup makes no change when forcing is disabled, a no-force flag is
    set, or the default primary handler is already present.
36. Forced setup adds oneshot state before secondary allocation.
37. Forced setup allocates a secondary action only when both callbacks exist.
38. Forced setup returns ``-ENOMEM`` when that allocation fails.
39. Success publishes the secondary action before the primary action becomes a
    forced-thread action.
40. Success moves the original primary handler to the thread callback and
    installs the default primary handler last.
41. Thread setup creates the primary or secondary kthread before it publishes
    a task reference.
42. A creation failure returns the captured error and publishes no task
    reference.
43. Success acquires the task reference, stores it in the action, binds the
    task, and re-arms deferred affinity reconciliation.
44. Abnormal-exit cleanup rejects a task without the exiting flag.
45. An unexpected destructor reports the retained warning and clears
    exit-work.
46. A valid destructor reports the active action before it releases state.
47. A pending run bit releases one active count and wakes waiters during
    abnormal exit.
48. Abnormal-exit cleanup finalizes oneshot state before it clears exit-work.
49. Final stop stops and puts the owned task reference before it waits for
    exit-work completion.
50. Test observation applies only to descriptors, actions, and IRQ numbers
    owned by the KUnit configuration.
51. A failure injection clears itself before return and never leaves a pending
    failure armed.

Testing
-------

``CONFIG_IRQ_THREAD_STATE_KUNIT_TEST`` depends on ``KUNIT``, ``SMP``,
``IRQ_DOMAIN``, and ``SPARSE_IRQ``.
It registers the ``irq-thread-state`` suite.
The failure dispatch uses ``noinline_for_stack`` helpers so KASAN keeps each
test frame within the 2048-byte limit.
The RT-safe wait helpers poll active state instead of sleeping while they hold
an IRQ thread.
The Native configuration contains six cases:

1. Oneshot wake, completion, final unmask, forced secondary rejection, and
   readiness observation.
2. Forced setup, secondary publication, forced context, normal callback result,
   handled counting, and callback order.
3. Four worker threads with four iterations across wake selection, wait,
   readiness, callback dispatch, active release, and stop.
4. Complete observation of all fifteen native entries in one lifecycle.
5. Entry-stage injection, rollback, retry, and successful completion for all
   fifteen native entries.
6. Progress-stage injection, context restoration, rollback, and successful
   completion for all fifteen native entries.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4.
The eight starts select 48 cases.
All 48 pass with no failure, skip, or runtime diagnostic.

Temporary Fallback and C-only configurations run the three common oneshot,
forced, and concurrent cases at SMP1 and SMP4.
The four starts select 12 cases through the complete C paths.
All 12 pass.
The final Fallback and C-only images disable KUnit again.

The adjacent Native configuration selects eighteen built suites at SMP4.
The suites cover completion, waitqueues, software wait, bit wait, RCU wait,
per-CPU references, worker-pool lifecycle, work-item lifecycle, RCU callback
lifecycle, D1 RCU grace-period state, D2 SRCU grace-period state, D3 Tasks
RCU state, D4 per-CPU rwsem state, D5 stop-machine state, D6 rescuer state,
E1 IRQ domain state, E2 IRQ affinity state, and E3 threaded IRQ state.
The eighteen starts select 132 cases.
All 132 pass with no failure, skip, or diagnostic report.

Production, Fallback, C-only, and KASAN final startup checks at SMP1 and SMP4
reach only the expected missing-root-filesystem panic.
KUnit stays disabled in all final startup images.
All eight starts pass with only the normal panic trace and no unexpected
``BUG``, warning, Oops, KASAN report, KCSAN report, or lock dependency
complaint.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production package objects pass their final ``LLVM=1 W=1`` builds.
KUnit builds are Native, KASAN Native, KCSAN, and PREEMPT_RT.
Production, Fallback, C-only, and KASAN keep KUnit disabled.
The final image numbers are Native ``#203``, Fallback ``#104``, C-only
``#98``, KASAN ``#84``, KASAN Native ``#99``, KCSAN ``#101``,
PREEMPT_RT ``#101``, and Production ``#100``.

Full KASAN builds with the normal 2048-byte frame warning limit encounter
two existing unrelated failures.
``fs/coredump.c`` reports 2072 bytes for ``vfs_coredump`` in both KASAN
classes.
KASAN Native also reports 2200 bytes for
``wq_resc_test_failure_matrix()`` in
``lib/tests/workqueue_rescuer_state_kunit.c``.
This package does not change either file.
Final full KASAN images use ``-Wframe-larger-than=4096``.
The package C, Rust, and KUnit objects pass separate strict ``W=1`` builds
with the normal 2048-byte limit.

The object audit reports all fifteen production entries only in Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain exactly 77 helpers and zero production-entry
definitions.
The C objects reference the Rust entries and do not define them.
Fallback, KASAN, and C-only C objects retain all fifteen C production
definitions, zero package helpers, and no Rust production entry.
C-only has no Rust object and retains all fifteen C entries.

All builds preserve one GPL export and fourteen unexported entries.
The exported entry appears in ``vmlinux.symvers`` as
``EXPORT_SYMBOL_GPL``.
Rust generates no automatic module export for an entry, helper, or KUnit
observer.

KUnit builds expose seven Rust test symbols under
``rust_irq_thread_state_test_`` plus four C test controls.
Production, Fallback, C-only, and KASAN expose none.
The ``lib/tests/irq_thread_state_kunit.o`` object is present only in Native,
KASAN Native, KCSAN, and PREEMPT_RT.

An external GPL probe references only ``irq_wake_thread()`` and compiles
against Native, Fallback, and Production.
Modpost resolves that GPL symbol on all three builds.
A second external probe references all fourteen internal entries.
Modpost rejects every internal reference as undefined on Native, Fallback,
and Production.
