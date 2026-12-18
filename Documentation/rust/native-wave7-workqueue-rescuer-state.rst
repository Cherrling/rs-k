.. SPDX-License-Identifier: GPL-2.0

Wave 7 native workqueue rescuer state
=====================================

Scope
-----

This package closes the rescuer creation, mayday delivery, pool scanning,
work selection, kthread progression, affinity rebind, stop, and release
boundary.
``CONFIG_RUST_WORKQUEUE_RESCUER_STATE`` depends on ``RUST``.
It selects direct Rust definitions for the seven production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these seven production entries:

* ``init_rescuer()``
* ``release_rescuer()``
* ``rescuer_rebind()``
* ``send_mayday()``
* ``pool_mayday_timeout()``
* ``assign_rescuer_work()``
* ``rescuer_thread()``

These entries remain internal kernel symbols without module exports.

Rust ownership
--------------

``rust/kernel/workqueue_rescuer_state.rs`` defines the production entries
with their original signatures.
Rust owns rescuer admission, allocation rollback, kthread creation, error
handling, publication order, initial affinity, and first wakeup.
It also owns mayday deduplication, pool timer scanning, cursor traversal,
batch policy, kthread attach and execution, final stop and release, and
affinity rebind.
The destruction path calls ``release_rescuer()`` directly.
The housekeeping update path calls ``rescuer_rebind()`` directly.
Neither extracted entry uses a public C tail-call adapter.

C retains workqueue, worker, pool, and pool-workqueue layouts, lists, hash
lookups, allocation, raw locks, timers, kthread and CPU mask primitives,
worker attachment, work execution, diagnostics, and complete fallback
implementations.

Retained C boundary
-------------------

The C boundary contains 62 helpers in
``include/linux/workqueue-rescuer-state-rust.h``.
The helper prefix is ``rust_helper_workqueue_rescuer_``.
Every helper is enabled only with ``CONFIG_RUST_WORKQUEUE_RESCUER_STATE``.
Each helper provides one layout access, retained primitive, lock transition,
worker attachment operation, work execution operation, diagnostic operation,
or test observation operation.

Eight additional C controls start with
``workqueue_rescuer_state_test_``.
They are enabled only with ``CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST``.
They remain outside the 62-helper production prefix.
Rust adds seven test observation functions under
``rust_workqueue_rescuer_state_test_``.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Workqueue, worker, pool, and pool-workqueue layouts
     - C embedded worker and pool relations, mayday lists, work cursors,
       work-list links, references, active counts, and statistics storage
     - Retained layouts preserve the crate boundary. Rust reads the stable
       relations and owns publication, cleanup, cursor, reference, and
       statistics transitions over those fields.
     - lifecycle, mayday, timer, rebind and release, failure matrix, rollback,
       four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Rescuer allocation, kthread, affinity, and diagnostics
     - C worker allocation, kthread creation, worker identity, task and
       workqueue links, CPU masks, affine task binding, wakeup, and log
       operations
     - Retained allocation, task, and topology primitives establish the task
       and CPU mask. Rust owns admission, rollback, publication order, mask
       choice, bind order, and the first wakeup.
     - lifecycle, entry and progress failures, rollback, four workers, and
       disassembly.
   * - Mayday lists, references, cursor movement, and work selection
     - C list, reference, work-list, cursor, sentinel, eligibility, and
       statistics operations
     - Retained containers store queue membership. Rust owns deduplication,
       wake policy, cursor selection, traversal bounds, work eligibility,
       assignment order, statistics, and requeue decisions.
     - mayday, timer, failure matrix, rollback, four workers, KASAN Native,
       KCSAN, and PREEMPT_RT lockdep.
   * - Locks, timer, kthread state, attachment, execution, and release
     - C raw locks, timer rearm, task state, worker flags, scheduler, attach
       and detach, scheduled-work execution, pool kick, and pool reference
       release
     - Retained primitives preserve IRQ and scheduler contracts. Rust owns
       every lock order, wake and stop order, task state, worker flag, attach
       and detach order, execution loop, batch exit, and final reference
       release.
     - lifecycle, timer, rebind and release, failure matrix, rollback, four
       workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Rescuer entry and lifecycle state machines
     - Rust direct entries over retained layouts, allocation, kthread,
       affinity, lock, list, cursor, reference, timer, and execution
       primitives
     - Rust owns all seven entry state machines, error paths, rollback paths,
       publication ordering, final clearing, and KUnit-visible observation.
     - all entries, failure matrix, rollback, four workers, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - Direct symbols, configuration, helpers, and KUnit controls
     - Rust entry module, C declarations, metadata, complete fallback bodies,
       eight C KUnit controls, seven Rust observers, and KUnit object
     - Rust directly defines all seven entries. C retains complete fallback
       and C-only implementations, exactly 62 helpers, and eight KUnit
       controls. All seven entries remain unexported.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, and KUnit isolation.

Risk
----

A creation defect can use the wrong NUMA node, leak a worker or task, publish
before the task setup completes, or choose an unsafe initial affinity.
It can also free a live task or wake an unpublished rescuer.

A mayday defect can enqueue a duplicate reference, omit a wakeup, record the
wrong statistic, or release a reference owned by another path.
A timer defect can reverse pool and mayday lock order, traverse a stale work
list, omit a PWQ, or fail to rearm the pool timer.

A selection defect can restart from the wrong cursor, skip a sentinel check,
assign another workqueue's work, or exceed the batch threshold.
A kthread defect can set the wrong task state or worker flag, attach without
the pool reference, drain before detaching, clear the cursor early, or release
the pool under the wrong lock order.

A rebind defect can unbind a rescuer while it is attached.
A release defect can free the rescuer before its kthread drains maydays, clear
the published pointer too early, or stop an already-exited task.
A test-control defect can observe unrelated callers, leave an injected
failure armed, park an unstoppable task, or expose production test symbols.

Exit condition
--------------

Remove a row when Rust can own the named layout or primitive without an opaque
projection or unguarded shared access.
This package exits only when Native and Production directly define all seven
entries.
C must retain exactly 62 helpers and eight KUnit controls as the complete new
boundary.
All seven entries must remain unexported.
No public C tail-call adapter may remain for this boundary.
Fallback and C-only must retain complete implementations.
The focused, adjacent, diagnostic, symbol, disassembly, ABI, boot,
documentation, and formatting gates must pass.

Ordering and invariants
-----------------------

1. ``destroy_workqueue()`` calls the Rust-defined ``release_rescuer()``
   directly, and the unbound housekeeping update calls
   ``rescuer_rebind()`` directly.
2. ``init_rescuer()`` asserts ``wq_pool_mutex`` before it reads the
   workqueue state.
3. A workqueue without ``WQ_MEM_RECLAIM`` completes initialization without
   allocating a rescuer.
4. The normal path allocates one worker with ``NUMA_NO_NODE`` and records an
   allocation failure as ``-ENOMEM``.
5. Task creation receives the formatted rescuer identity and the retained
   ``rescuer_thread`` callback.
6. A task-creation error logs through retained diagnostics, frees the private
   worker, and returns the task error.
7. A progress failure after task creation stops the unstarted task and frees
   the private worker before it returns an error.
8. The normal path stores the task in the worker, publishes the rescuer, then
   selects the initial mask from the unbound and active masks.
9. The initial mask falls back to the possible mask, binds the task, and wakes
   it only after publication and bind completion.
10. ``release_rescuer()`` returns immediately when no rescuer is published.
11. The release path stops the kthread, waits for the mayday drain, frees the
    worker, and clears the published pointer last.
12. ``rescuer_rebind()`` returns for an absent or already attached rescuer.
    It unbinds only a detached rescuer under the attach serialization.
13. ``send_mayday()`` asserts the mayday lock and returns when no rescuer is
    published.
14. An empty PWQ mayday entry acquires one reference, enters the mayday list,
    wakes the rescuer, and records the mayday statistic once.
15. A nonempty PWQ mayday entry returns without a duplicate reference,
    wakeup, or statistic update.
16. The pool timer takes the pool IRQ lock before the mayday lock.
    It scans only when the pool needs another worker.
17. The scan visits every live pool work item through its sentinel and sends
    mayday for the owning PWQ of each item.
18. The timer releases the mayday lock, releases the pool IRQ lock, and rearms
    the timer in that order.
19. ``assign_rescuer_work()`` checks the active count before it applies the
    worker-demand and mayday-list policy.
20. It resumes from a live cursor or starts at the pool work-list head.
    It advances past only the selected PWQ and stops at the pool sentinel.
21. A successful assignment records one rescue, moves the cursor to the next
    item returned by the retained assignment primitive, and returns true.
22. ``rescuer_thread()`` sets the retained nice value and worker flag before
    it enters the drain loop.
23. Each drain pass sets the idle task state before it reads the stop request
    and takes the mayday IRQ lock.
24. For one queued PWQ, the thread marks itself running, dequeues the mayday
    reference, releases the mayday lock, attaches to the pool, and takes the
    pool IRQ lock before it processes work.
25. The thread processes assigned work until assignment returns false or the
    batch policy requests a requeue.
26. A batch exit takes the mayday lock, enqueues the same PWQ, releases the
    mayday lock, and leaves the pool lock order intact.
27. After a drain, the thread clears only an orphaned cursor and no pending
    mayday. It then kicks the pool, releases the pool lock, detaches, releases
    the PWQ reference, and reacquires the mayday IRQ lock.
28. After the mayday list is empty, a stop request sets the running task state,
    clears the worker flag, and returns zero.
29. A normal idle return checks the retained running-mask diagnostic and
    schedules until another wakeup.
30. Injected kthread failures park the task until ``release_rescuer()``
    stops it, so no released kthread exits outside ``kthread_stop()``.

Testing
-------

``CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST`` depends on ``KUNIT``.
It registers the ``workqueue-rescuer-state`` suite.
The Native configuration contains eight cases:

1. Real creation, work execution through the rescuer workqueue, flush,
   destroy, release, and completion observation.
2. Mayday delivery, repeated delivery deduplication, reference release,
   assignment, cursor drain, and destroy.
3. Repeated pool-timer execution, lock cleanup, rearm, and completion
   observation.
4. Detached affinity rebind, explicit rescuer release, publication clearing,
   and final destroy.
5. Four worker threads, each with four create, queue, execute, flush, destroy,
   and release iterations.
6. Entry-stage injection and successful retry for all seven native entries.
7. Progress-stage injection, rollback, reference restoration, and successful
   retry for all seven native entries.
8. Complete observation of all seven entries in one lifecycle.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4.
The eight starts select 64 cases.
All 64 pass with no failure, skip, or diagnostic report.

Temporary KUnit configurations for Fallback and C-only run the five common
cases at SMP1 and SMP4.
The four starts select 20 cases.
All 20 pass.
The common cases verify lifecycle, mayday, timer, rebind and release, and four
worker concurrency through the complete C paths.
The final Fallback and C-only images disable KUnit again.

The temporary adjacent Native configuration selects fifteen built suites at
SMP4.
The suites cover completion, waitqueues, software wait, bit wait, RCU wait,
per-CPU references, worker-pool lifecycle, work-item lifecycle, RCU callback
lifecycle, D1 RCU grace-period state, D2 SRCU grace-period state, D3 Tasks RCU
state, D4 per-CPU rwsem state, D5 stop-machine state, and D6 rescuer state.
The fifteen starts select 110 cases.
All 110 pass with no failure, skip, or diagnostic report.
The adjacent configuration is restored to the final Native configuration
before the final focused rerun.

Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
starts at SMP1 and SMP4 reach only the expected missing-root-filesystem panic.
KUnit stays disabled in those final images.
The focused, adjacent, diagnostic, and startup logs contain no unexpected
``BUG``, warning, Oops, KASAN report, KCSAN report, lock dependency complaint,
or call trace.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production pass ``LLVM=1 W=1`` builds.
KUnit builds are Native, KASAN Native, KCSAN, and PREEMPT_RT.
Production, Fallback, C-only, and KASAN keep KUnit disabled.
The final build class images are Native ``#170``, Fallback ``#91``, C-only
``#85``, KASAN ``#76``, KASAN Native ``#84``, KCSAN ``#84``, PREEMPT_RT
``#83``, and Production ``#90``.

The object audit reports all seven production entries only in Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain 62 matching helpers and zero production-entry
definitions.
The C objects reference the Rust entries and do not define them.
Fallback, KASAN, and C-only C objects retain all seven C production
definitions, zero package helpers, and no Rust production entry.
C-only has no Rust object and retains all seven C entries.

All eight images preserve the original internal entry classes.
No production entry appears in ``vmlinux.symvers`` for any build class.
Rust generates no automatic module export for an entry, helper, or KUnit
observer.

KUnit builds expose seven Rust test symbols under
``rust_workqueue_rescuer_state_test_`` plus eight C test controls.
Production, Fallback, C-only, and KASAN expose none.
The ``lib/tests/workqueue_rescuer_state_kunit.o`` object is present only in
Native, KASAN Native, KCSAN, and PREEMPT_RT.

An external module references all seven production entries and compiles
against Native, Fallback, and Production.
Modpost reports all seven symbols as undefined on all three builds because
none has a module export.
The temporary probe sources and objects are removed after the evidence logs
are written.

Disassembly is nonempty for every entry.
Native instruction counts for the seven entries in entry-list order are 144,
75, 72, 85, 101, 145, and 210.
Native counts include KUnit failure-injection hooks.
Production counts are 81, 26, 15, 36, 42, 88, and 126.
Fallback counts are 99, 13, 7, 34, 69, 89, and 254.

Scoped Rustfmt, Native and Production Clippy, explicit Rustdoc, focused
Sphinx, changed-hunk clang-format, strict checkpatch, and ``git diff --check``
pass.

Review conditions
-----------------

* Reopen when a direct caller needs a primitive outside the current 62-helper
  boundary.
  Update the record and rerun export, symbol, and ABI checks.
* Reopen when workqueue, worker, pool, pool-workqueue, mayday, cursor,
  allocation, kthread, affinity, timer, attachment, execution, or release
  state changes.
  Rerun all eight builds and the focused, adjacent, and KUnit-isolation checks.
* Reopen when ``RUST``, ``KUNIT``, or the package test dependency changes.
  Prove that fallback, C-only, unexported entry classes, and helper ownership
  remain unchanged.
