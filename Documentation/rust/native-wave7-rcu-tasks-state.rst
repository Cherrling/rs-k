.. SPDX-License-Identifier: GPL-2.0

Wave 7 native classic Tasks RCU state
=====================================

Scope
-----

This package closes the classic Tasks RCU callback, synchronize, callback
barrier, diagnostic, query, and process-exit boundary.
``CONFIG_RUST_RCU_TASKS_STATE`` depends on ``RUST``, ``TASKS_RCU``, and
``!TASKS_RUDE_RCU``. It selects direct Rust definitions for classic Tasks RCU.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.
Trace Tasks RCU keeps its existing implementation.
Rude Tasks RCU keeps the complete C path.

Rust directly defines these nine production entries:

* ``call_rcu_tasks()``
* ``synchronize_rcu_tasks()``
* ``rcu_barrier_tasks()``
* ``show_rcu_tasks_classic_gp_kthread()``
* ``rcu_tasks_torture_stats_print()``
* ``get_rcu_tasks_gp_kthread()``
* ``rcu_tasks_get_gp_data()``
* ``exit_tasks_rcu_start()``
* ``exit_tasks_rcu_finish()``

Rust ownership
--------------

``rust/kernel/rcu_tasks_state.rs`` defines the production entries with their
original signatures.
Rust owns callback enqueue and wake policy, lazy timer scheduling, kthread
setup and sleep policy, grace-period scheduling and retry order, task and
holdout scans, callback fanout and invocation, barrier state, process-exit
list transitions, rollback, and final results.
Rust also implements the kthread, lazy-timer, and work-item lifecycle entries.

C retains the classic Tasks RCU instance, per-CPU layout, locks and IRQ state,
RCU read-side guards, callback and timer ABI, workqueue, rcuwait, task lists,
holdout and exit lists, sequence arithmetic, and diagnostics.
C retains complete fallback and C-only implementations.

Retained C boundary
-------------------

The C boundary contains 147 helpers in
``include/linux/rcu-tasks-state-rust.h``.
The helper prefix is ``rust_helper_rcu_tasks_``.
Every helper is enabled only with ``CONFIG_RUST_RCU_TASKS_STATE``.
Each helper provides one layout access, primitive operation, callback ABI, or
diagnostic operation.

Three C lifecycle call sites enter Rust through
``rust_rcu_tasks_kthread_entry()``,
``rust_rcu_tasks_timer_entry()``, and
``rust_rcu_tasks_work_entry()``.
Because ``kernel/rcu/update.c`` includes ``kernel/rcu/tasks.h``, the C boundary
object is ``kernel/rcu/update.o``.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Classic instance, state values, scheduler gate, clock rate, and
       diagnostic buffers
     - C ``rcu_tasks`` and per-CPU layout, state classification, scheduler
       state, clock constants, and diagnostic formatters
     - The retained layout and clocks supply state and timing inputs. Rust
       owns state order, scheduler-inactive completion, retry intervals, and
       diagnostic selection.
     - policy, failure matrix, rollback, PREEMPT_RT lockdep, and
       disassembly.
   * - Callback queue, per-CPU lock, lazy timer, IRQ work, and callback fields
     - C per-CPU callback lists, lock and IRQ state, timer, IRQ work item,
       callback field initialization, and wake callback identity
     - Retained layouts and operations preserve callback and timer ABI. Rust
       owns queue selection, contention policy, wake thresholds, timer rearm
       decisions, callback publication order, and unlock order.
     - all entries, failure matrix, rollback, four-worker concurrency,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Task walk, holdout membership, exit-list iterator, and current-task
       guard
     - C task and thread lists, holdout flags and list nodes, exit-list
       iterator, per-CPU exit lists, preemption guard, and task diagnostics
     - Retained task layouts and list primitives supply the scan boundary.
       Rust owns which tasks to pin, scan order, removal decisions, stall
       reporting, iterator pause selection, and list lifetime order.
     - tasks and holdouts case, failure matrix, rollback, four-worker
       concurrency, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Grace-period mutex, sequence arithmetic, callback segments, workqueue,
       and wait state
     - C grace-period mutex, sequence operations, callback-segment lists and
       arithmetic, workqueue, rcuwait, and scheduling primitives
     - Retained locks, sequences, queues, and waits supply concurrency
       ownership. Rust owns grace-period serialization, callback-demand
       policy, queue-limit collapse, callback extraction, fanout, invocation,
       and final release.
     - synchronize entry, failure matrix, rollback, four-worker concurrency,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Barrier sequence, completion, count, per-CPU marker list, and mutex
     - C barrier sequence, completion, atomic count, per-CPU callback lists,
       barrier marker callback, and barrier mutex
     - Retained sequence, completion, count, and marker ABI preserve barrier
       accounting. Rust owns snapshot order, completed-cookie handling, marker
       placement, initial count release, wait order, sequence end, and mutex
       release.
     - barrier entry, failure matrix, rollback, four-worker concurrency,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Direct symbols, configuration, helper declarations, lifecycle hooks,
       and KUnit controls
     - Rust entry module with C declarations, metadata, fallback bodies, three
       lifecycle call sites, and KUnit controls
     - Rust directly defines all nine production entries. C keeps complete
       fallback and C-only implementations, 147 helpers, and two KUnit-only
       controls. All original export classes remain unchanged.
     - eight builds, object and helper audits, three disassemblies, export
       checks, external-module probes, and KUnit process isolation.

Two KUnit-only C controls, ``rust_rcu_tasks_state_test_active()`` and
``rust_rcu_tasks_state_test_flush()``, use the test prefix but stay outside
the production helper prefix.
The active selector requires true task context and recognizes only
``kunit_try_catch`` and ``rcu-tasks-test-`` worker names.

Risk
----

An enqueue defect can select the wrong CPU, release guards in the wrong
order, publish a callback without initialized fields, or miss a required wake.
A lazy-timer defect can rearm an empty queue, set the wrong urgent state, or
wake after an incorrect interval.

A grace-period defect can omit the retained RCU synchronization, scan the
wrong task lists, lose a holdout pin, pause an exit iterator unsafely, or
release the grace-period mutex with state outstanding.
A callback defect can extract a batch under the wrong lock, queue excess work,
invoke callbacks with accounting inconsistent, or lose a pending wake.

A barrier defect can use a stale sequence, omit a CPU marker, release the
initial count twice, or return before all callbacks run.
An exit-list defect can add or remove the current task in the wrong order, or
restore preemption before the list transition.
A test-control defect can observe unrelated task callers and corrupt failure
injection.

Exit condition
--------------

Remove a row when Rust can own the named layout or primitive without an opaque
projection or unguarded shared access.
This package exits only when Native and Production directly define all nine
entries.
C must retain exactly 147 helpers and two KUnit controls as the complete new
boundary.
The seven GPL exports and two internal entries must keep their original
export classes.
Fallback and C-only must retain complete implementations.
The symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation,
and Production-boot gates must pass.

Ordering and invariants
-----------------------

1. An entry failure returns before retained Tasks RCU state, queues, timers,
   locks, or callback lists are read.
2. ``call_rcu_tasks()`` saves IRQ state, enters an RCU read-side guard,
   selects a per-CPU queue, and acquires or contends for its lock.
3. A queue progress failure releases the queue lock, read-side guard, and
   saved IRQ state, then records one rollback.
4. The enqueue path initializes the callback list when required and evaluates
   kthread, wake-callback, lazy-limit, and timer policy under the lock.
5. A wake decision sets the retained urgent state to three before callback
   publication and queue insertion.
6. After queue unlock, Rust may switch queued CPU limits under the global lock
   and then releases the read-side guard and IRQ state.
7. The public callback path requests IRQ work only when wake policy selected
   it and the acquire-published kthread is present.
8. The kthread initializes each lazy timer and initial urgent policy, publishes
   housekeeping affinity, and release-publishes its pointer.
9. Each kthread cycle prepares the retained wait owner, observes callback and
   grace-period demand, and sleeps only with no demand.
10. The callback-demand scan advances and accelerates locked segments, adjusts
    queue limits, and selects grace-period or callback work.
11. A grace period sets its start time and sequence, runs retained pre-RCU
    synchronization, and scans the RCU-protected task and thread lists.
12. The holdout phase pins eligible tasks, scans exit lists under per-CPU
    locks, waits with backoff, removes cleared holdouts, and ends with retained
    post-RCU synchronization.
13. The callback phase extracts ready batches under a lock, invokes them
    outside the lock, and restores locked segment accounting before final
    unlock.
14. Callback fanout queues at most two adjacent eligible work candidates
    through the retained per-CPU workqueue.
15. ``synchronize_rcu_tasks()`` warns before scheduler activation, queues a
    wake callback when a kthread exists, and otherwise owns one serialized
    mid-boot grace period.
16. The lazy timer sets urgent policy only for a nonempty list, rearms only
    with a nonzero lazy interval, and wakes the retained wait owner.
17. ``rcu_barrier_tasks()`` snapshots the barrier sequence, handles completed
    cookies under the mutex, and otherwise queues one marker per eligible CPU.
18. The barrier start count, marker callbacks, wait, sequence end, and mutex
    release complete in one serialized transition.
19. ``exit_tasks_rcu_start()`` and ``exit_tasks_rcu_finish()`` preserve
    duplicate and missing-entry warnings and list lifetime order.
20. Diagnostics and queries complete only after their failure checks and
    return the retained result or callback output.
21. Four workers can enqueue, synchronize, and run barriers at the same time
    without corrupting controlled counts.

Testing
-------

``CONFIG_RCU_TASKS_STATE_KUNIT_TEST`` registers the ``rcu-tasks-state`` suite.
The native Rust build contains five cases:

1. Grace-period kthread and query policy.
2. All nine native entries and controlled entry observation.
3. One entry failure for every production entry, with zero completion count
   and no retained failure selection.
4. One progress failure and rollback for every production entry, followed by
   a successful retry through the same entry.
5. Four concurrent workers, four iterations per worker, and exact callback,
   synchronize, and barrier counts.

Task-name and true-task checks isolate controlled calls from unrelated task
contexts.
The focused Rust matrix selects this suite on Native, KASAN Native, KCSAN,
and PREEMPT_RT with lockdep at SMP1 and SMP4.
The eight starts select 40 cases.
All 40 pass with no failure, skip, or diagnostic report.

The temporary KUnit configurations for Fallback and C-only each run the three
applicable cases at SMP1 and SMP4.
All 12 cases pass.
The suite verifies the retained C entry set, policy, and four-worker
concurrency on both C paths.
The final Fallback and C-only images disable KUnit again.

The Native SMP4 adjacent matrix selects eight built suites covering RCU
callbacks, RCU wait, file-descriptor RCU state, per-CPU reference counts,
closures, worker-pool lifecycle, work-item lifecycle, and completions.
The eight starts select 60 cases.
All 60 pass with no failure, skip, or diagnostic report.

Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
SMP4 starts reach only the expected missing-root-filesystem panic.
KUnit stays disabled in those final images.
The focused, adjacent, and diagnostic final logs contain no unexpected
``BUG``, warning, Oops, KASAN report, KCSAN report, lock dependency complaint,
or call trace.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production pass ``LLVM=1 W=1`` builds.
The final build class images are Native ``#146``, Fallback ``#80``, C-only
``#75``, KASAN ``#70``, KASAN Native ``#74``, KCSAN ``#74``, PREEMPT_RT
``#73``, and Production ``#80``.

The object audit reports all nine production entries only in Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain 147 matching helpers and zero production-entry
definitions.
Fallback, KASAN, and C-only objects retain all nine C production definitions,
zero package helpers, and no Rust production entry.
C-only has no Rust object.

All eight images preserve the original export classes.
``call_rcu_tasks()``, ``synchronize_rcu_tasks()``, ``rcu_barrier_tasks()``,
``show_rcu_tasks_classic_gp_kthread()``,
``rcu_tasks_torture_stats_print()``, ``get_rcu_tasks_gp_kthread()``, and
``rcu_tasks_get_gp_data()`` remain GPL exports.
``exit_tasks_rcu_start()`` and ``exit_tasks_rcu_finish()`` remain internal
symbols with no module export.
Rust generates no automatic export for an entry, helper, lifecycle hook, or
KUnit control.

KUnit builds expose eight Rust test symbols under
``rust_rcu_tasks_state_test_`` plus two C test controls.
Production and the other KUnit-disabled builds expose none.
The KUnit object is present only in Native, KASAN Native, KCSAN, and
PREEMPT_RT.

An external GPL module references all seven exported production entries and
builds successfully against Native, Fallback, and Production.
Modpost resolves all seven symbols through their GPL exports.
The temporary probe directory is removed after the evidence logs are written.

Disassembly is nonempty for every entry.
Native instruction counts for the nine entries in entry-list order are 195,
82, 99, 51, 59, 59, 59, 71, and 64.
Native counts include KUnit failure-injection hooks.
Production counts are 143, 42, 53, 6, 14, 6, 14, 26, and 20.
Fallback counts are 164, 71, 103, 121, 113, 3, 5, 57, and 35.

Scoped Rustfmt, Native and Production Clippy, Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, and ``git diff --check`` pass.

Review conditions
-----------------

* Reopen when a direct caller needs a primitive outside the current 147-helper
  boundary. Update the record and rerun export, symbol, and ABI checks.
* Reopen when Tasks RCU task lists, callback ABI, per-CPU scheduling, lazy
  timers, holdout lists, exit lists, sequences, or waits change. Rerun all
  eight builds and the full KUnit matrices.
* Reopen when Trace Tasks RCU, Rude Tasks RCU, or Kconfig dependencies change.
  Prove that fallback, C-only, and export classes remain unchanged.
