.. SPDX-License-Identifier: GPL-2.0

Wave 7 native scheduler deadline bandwidth state
================================================

Scope
-----

This package closes deadline bandwidth validation, publication, admission,
allocation, cpuset and CPU-hotplug checks, CBS replenishment, constrained
throttling, deferred-server state, task contention transitions, deadline tree
enqueue and dequeue state, execution accounting, and scheduler tick handling.
``CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE`` depends on ``RUST`` and ``SMP``.
It selects direct Rust definitions for 29 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 29 production entries:

* ``dl_bw_visited()``
* ``init_dl_bw()``
* ``sched_dl_global_validate()``
* ``init_dl_rq_bw_ratio()``
* ``sched_dl_do_global()``
* ``dl_cpuset_cpumask_can_shrink()``
* ``dl_bw_manage()``
* ``dl_bw_deactivate()``
* ``dl_bw_alloc()``
* ``dl_bw_free()``
* ``replenish_dl_new_period()``
* ``setup_new_dl_entity()``
* ``dl_entity_overflow()``
* ``replenish_dl_entity()``
* ``update_dl_revised_wakeup()``
* ``update_dl_entity()``
* ``dl_next_period()``
* ``start_dl_timer()``
* ``dl_check_constrained_dl()``
* ``dl_runtime_exceeded()``
* ``task_contending()``
* ``task_non_contending()``
* ``enqueue_dl_entity()``
* ``dequeue_dl_entity()``
* ``enqueue_task_dl()``
* ``dequeue_task_dl()``
* ``task_tick_dl()``
* ``update_curr_dl_se()``
* ``update_curr_dl()``

All 29 entries remain unexported.
The package adds no module export.

Rust ownership
--------------

``rust/kernel/sched_dl_bandwidth_state.rs`` holds the direct implementations
with their original signatures.
Rust owns root-domain traversal, validation, admission decisions, CBS period
and timer state, contention transitions, tree publication decisions, execution
accounting, throttle recovery, failure injection, rollback, and completion
ordering.
No public C entry uses a tail call into Rust.

Root bandwidth state
~~~~~~~~~~~~~~~~~~~~

The visited query compares the root-domain cookie.
An unseen CPU publishes the new cookie before returning false.
The caller supplies the scheduler RCU section or the global serialization that
keeps the root domain live.

Initialization installs the bandwidth lock, publishes an infinite limit when
the global runtime is infinite, otherwise publishes the period-to-runtime
ratio, and clears the reserved total.

Global validation publishes one new cookie.
For each online CPU it enters scheduler RCU, skips an already visited root
domain, and locks that root domain.
An infinite runtime still goes through the retained ratio operation in the
original validation path.
The scaled new ratio and CPU count are compared with the reserved total.
The first insufficient root domain releases its bandwidth lock and scheduler
RCU, then returns ``-EBUSY``.

Runqueue ratio initialization handles infinite and finite global bandwidth.
An infinite limit uses full ratio and budget scales.
A finite limit computes the inverse ratio and the positive budget.
Global publication updates every possible runqueue first.
It then visits every possible CPU once per cookie and publishes the new limit
under each root-domain lock.

Cpuset shrink obtains the current root domain from the first current-mask CPU.
It holds scheduler RCU and the bandwidth lock while it compares the scaled
limit for the trial mask with the reserved total.
The decision is false when the trial capacity cannot cover the reservation.

Bandwidth management uses the original request order:

1. Free removes the reservation from the current root domain.
2. Allocate checks scaled capacity and publishes the reservation only after a
   successful check.
3. Deactivate subtracts the departing CPU capacity, discounts its deadline
   server reservation, and rejects either the last CPU case or insufficient
   remaining capacity.

The free path discards the overflow result, matching the original void entry.
Allocation and deactivation return ``-EBUSY`` on overflow.
The management operation releases the bandwidth spinlock and scheduler RCU
before it returns.

CBS replenishment
~~~~~~~~~~~~~~~~~

Starting a new period copies the inherited priority-inheritance parameters.
The absolute deadline uses the runqueue clock and the inherited relative
deadline.
Runtime uses the inherited maximum runtime.
A deferred reservation that is not already running becomes throttled and
armed.
The replenishment trace runs after those fields publish.

Explicit new-instance setup warns about invalid boost and clock order before it
checks throttle state.
A throttled entity returns without replacing its period.
An unthrottled entity starts a new period.

The overflow test compares runtime over remaining deadline with maximum runtime
over relative deadline.
Both products use the original scaled values and signed-difference comparison.

Replenishment prepares one complete plan before it mutates the entity:

* A zero relative deadline or an armed overflow request a fresh period from
  the inherited parameters.
* A yielded entity with positive runtime is zeroed before period advancement.
* The deadline advances by full periods until runtime becomes positive.
* A deadline behind the runqueue clock prints the lagged diagnostic and
  replaces the period.
* Yield and throttle state clear before the replenishment trace.
* An armed deferred reservation clears the armed state and returns.
* An unarmed deferred server before its activation point arms and throttles,
  starts the timer, and cancels the timer and clears both bits when startup
  fails.

Revised wakeup keeps a future deadline and computes runtime from entity
density and remaining deadline laxity.
The original wakeup path warns when the deadline is behind the clock.
An overdue or overflowing entity uses the revised rule only for a constrained
deadline or a running deferred server with a future deadline and no boost.
Every other invalid wakeup clears the running-defer bit and starts a new
period.
An unboosted `SCHED_DEADLINE` server can reuse its deadline after exiting the
running-defer state only when the original non-overflow branch arms and
throttles it.

The next-period query preserves the original
``deadline - dl_deadline + dl_period`` arithmetic.
Timer startup asserts the runqueue lock before it reads entity and timer
state.
An armed deferred timer uses ``deadline - runtime``.
A regular timer uses the next full period.
The retained wall-clock delta converts the runqueue expiry into absolute
``ktime`` form.
An expiry already behind the wall clock returns zero without a task reference
or timer start.
An unqueued timer takes one task reference unless it belongs to a deadline
server, starts in absolute hard mode, and reports success.

The constrained-deadline check runs only between an expired deadline and the
next period.
Boost suppresses it.
Timer startup failure suppresses throttling.
A successful check traces throttle state before publishing throttle and
zeroing positive residual runtime.
Runtime exhaustion is the original nonpositive-runtime predicate.

Task contention and tree transitions
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

Task contention returns for a zero runtime.
An ``ENQUEUE_MIGRATED`` flag restores runqueue bandwidth.
A non-contending entity clears its flag and cancels the inactive timer through
the reference-balanced primitive.
An already inactive entity adds active running bandwidth.

Task non-contention returns for zero runtime or a special entity and warns
when it was already non-contending.
It computes the 0-lag point from runtime, period, maximum runtime, and the
runqueue clock.
When the point has passed or the inactive timer is active, a server subtracts
running bandwidth.
A task subtracts running bandwidth when its policy is deadline.
An exit or dead task also removes runqueue bandwidth, root reserved bandwidth,
and clears all deadline parameters before returning.
For a future 0-lag point, Rust marks non-contending, takes one task reference
for a non-server entity, and starts the retained relative inactive timer.

Entity enqueue warns if the entity is already on the deadline tree and updates
the retained statistics callback.
An unthrottled constrained entity runs the constrained check.
Restore and migration flags add both runqueue bandwidth counters.
A throttled non-deferred entity without replenishment returns after optional
wakeup contention accounting.
Wakeup performs contention and original or revised wakeup updates.
Replenishment performs CBS replenishment.
A move whose deadline has expired and that is not boosted starts a new period.
A throttled entity that still starts its timer returns without tree insertion.
Otherwise, Rust cancels any stale timer, clears deferred-armed and throttle
state, and publishes the entity to the deadline tree.

Entity dequeue removes the tree entry first.
Save and migration flags subtract running and runqueue bandwidth.
Sleep invokes the complete non-contention transition.

Task enqueue handles boost and de-boost before the tree transition.
A boosted throttled entity cancels its replenishment timer and clears throttle
state.
A non-deadline-priority de-boost clears throttle state, reports the missing
replenishment flag when absent, and returns.
Rust checks scheduler-statistics requirements, records wait start, converts a
migrating task to the migrating flag, and invokes entity enqueue.
Server, blocked, current-deadline-entity, current-task, throttled, and
single-CPU cases suppress pushable-tree insertion in the original order.

Task dequeue updates current execution first, adds the migration flag, removes
the entity, and removes the task from the pushable tree only when it is not
throttled and not a server.
The task tick updates current execution, updates deadline PELT load, and starts
the deadline hrtick only when hrtick is enabled, the task is queued, runtime is
positive, and the entity is leftmost.

Execution accounting and throttle recovery
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

Execution accounting reads idle runqueue state and the yielded flag once.
A nonpositive interval returns unless the entity yielded.
It then enters the throttle path.

A positive interval returns for a throttled non-deferred server or a special
entity.
Only a non-server interval uses the retained reclaim and capacity scaling.
Rust subtracts scaled runtime and clears a stale deferred-idle bit.

A deferred throttled server whose runtime is exhausted either waits at the
period timer while already idle or clears running-defer state, cancels the
timer, starts a new period, publishes idle state, and warns if timer startup
fails.
The other throttle path applies when runtime is exhausted or the entity
yielded.
It traces first, publishes throttle state, records overrun only for exhausted
overrun-requested entities, removes the entity from the tree, updates
statistics and the pushable tree for non-servers, and starts timer recovery.

When boost suppresses a timer or timer startup fails, Rust preserves the
original recovery split:

* A deferred server starts a new period and retries its timer.
* A non-deferred server enqueues with replenishment.
* A regular task enqueues its task form with replenishment.

Rust requests rescheduling when the entity is not leftmost.
A throttle path traces before these recovery transitions.
The non-throttle path traces an execution update.
Servers return without real-time bandwidth accounting.
Regular tasks use the retained configuration-specific RT accounting helper.

Current execution finds the runqueue donor and returns unless it is a deadline
task with an entity on the deadline tree.
Rust accounts the common execution delta and calls the execution state machine.
The public update entry records admission, progress, and completion around that
transition.

Failure injection and ordering
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

Every returning direct entry records admission before it consumes an armed
failure point.
Tests can arm either admission or progress.
An admission failure records rollback and returns the original safe default.
A progress failure records rollback before any caller state mutates.
Successful work records completion separately from rollback.
Production and other non-KUnit builds compile the observation operations to
empty operations.

Retained C boundary
-------------------

The package adds 95 narrow helper declarations in
``include/linux/sched-dl-bandwidth-state-rust.h``.
The helper prefix is ``rust_helper_sched_dl_bw_``.
Each declaration is active only with
``CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE``.
C retains shared scheduler, task, runqueue, root-domain, deadline-entity, and
deadline-runqueue layouts.
C also retains raw locks and scheduler RCU, bandwidth accounting operations,
deadline and pushable trees, hrtimers and task references, runqueue clocks,
statistics, tracepoints, CPU capacity and scaling, task queries, architecture
hooks, RT accounting, diagnostics, and complete fallback bodies.
No helper forwards a selected production entry or selects a replenishment,
throttle, enqueue, dequeue, deactivate, or admission transition.

The complete C fallback remains compiled when the migration option is
disabled.
C-only builds retain that complete path with Rust disabled.
The C fallback entries use ``__used`` in non-direct builds so independent
audit symbols remain visible.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define all 29 entries.
Their C objects define none of the entries and exactly 95 helpers.
Fallback, non-direct KASAN, and C-only objects retain all 29 complete C
implementations and zero package helpers.

``CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST`` depends on ``KUNIT`` and ``SMP``.
It registers the ``sched_dl_bandwidth_state`` suite.
Rust adds 13 test observers under the prefix ``rust_sched_dl_bw_test_`` only
when native migration and the KUnit test option are both enabled.
These observers remain outside the 95-helper production boundary.
They cover bandwidth overflow, CPU deactivation, replenishment planning,
constrained throttling, enqueue and dequeue planning, failure injection,
stage counts, rollback counts, direct-entry exercise, state validation, and
all-entry observation.
The C KUnit object holds the suite and shared real-worker cases.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Scheduler, task, entity, and runqueue layouts
     - C task, runqueue, root-domain, deadline-entity, deadline-runqueue, and
       bandwidth layouts plus generated bindings
     - Retained layouts preserve the shared scheduler ABI and generated Rust
       bindings. Rust owns the state-machine decisions and publication order.
       C projection helpers read or publish one field without selecting a
       transition.
     - root bandwidth, cpuset, hotplug, replenishment, task transition,
       diagnostic, four-worker, and object audits.
   * - Locks, RCU, bandwidth arithmetic, and capacity scaling
     - C raw bandwidth locks, scheduler RCU, root reservation addition and
       subtraction, ratio operations, CPU capacity and scaling, root-domain
       lookup, and bandwidth request constants
     - Retained primitives preserve interrupt state, scheduler RCU, wrap-safe
       bandwidth arithmetic, architecture capacity, and root-domain
       accounting. Rust owns validation, overflow, allocation, deactivation,
       and cpuset decisions.
     - cpuset and hotplug plans, Scheduler RCU validation, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and final startup.
   * - Timers and task references
     - C hrtimer queries, cancellation, absolute and relative startup,
       wall-clock conversion, task references, and runqueue clocks
     - Retained timer and clock primitives preserve ktime conversion, hard
       timer modes, callback reference balance, and locked runqueue time. Rust
       owns expiry checks, deferred activation, task-reference acquisition,
       and recovery.
     - replenishment plan, timer start, constrained throttle, direct rollback,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, four workers, and disassembly.
   * - Trees, statistics, tracepoints, and scheduler callbacks
     - C deadline and pushable trees, scheduler statistics, trace callbacks,
       reschedule request, RT bandwidth accounting, and complete tree helpers
     - Retained operations preserve tree ABI, statistics side effects,
       tracepoint ABI, rescheduling, and shared RT bandwidth policy. Rust owns
       enqueue and dequeue ordering, throttle recovery, tree membership
       decisions, and trace placement.
     - enqueue and dequeue plans, real tasks, repeat and concurrent workers,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, and final startup.
   * - Diagnostics and task-state projections
     - C warning and warning-once helpers, deferred printk callbacks, task
       policy, priority, PID, state, CPU, affinity, current, blocked, migration,
       and deadline-entity projections
     - Retained diagnostics and queries preserve warning and printk ABI, task
       state access, and shared task layout. Rust owns invariant checks,
       boost and de-boost branches, contention decisions, and recovery paths.
     - direct rollback, 29-entry failure matrix, stage order, real deadline
       workers, KASAN Native, KCSAN, PREEMPT_RT lockdep, and final startup.
   * - Complete fallback, helper boundary, and KUnit isolation
     - C complete fallback bodies, 95 narrow helpers, static KUnit harness,
       and 13 Rust KUnit observers
     - Rust directly defines all 29 entries with no module export. C retains
       complete fallback and C-only paths, exactly 95 helpers, and an isolated
       KUnit suite. The observers compile only in Native KUnit builds and
       remain outside the helper count.
     - eight builds, strict frame-limit builds, object and helper audits,
       KUnit isolation, external-module probes, disassembly, focused tests,
       adjacent tests, and negative gate records.

Risk
----

A bandwidth defect can publish a limit before validation, skip a root domain
sharing a cookie, use the wrong capacity or CPU count, or return success after
an overflow.
An admission defect can allocate before rollback, fail to free on
deactivation, or accept a last-CPU deactivation.
A replenishment defect can reset an armed reservation, advance a constrained
deadline incorrectly, zero runtime after a yield, or start a timer in the past.
An enqueue defect can place a throttled entity on the tree, restore bandwidth
twice, or omit timer cancellation.
A contention defect can remove bandwidth from the wrong state, start the
inactive timer without a task reference, or retain bandwidth after task exit.
An accounting defect can scale a server, throttle a special entity, skip
overrun reporting, remove the wrong tree entry, or omit rescheduling.

Review conditions
-----------------

* Reopen this package when an upstream deadline layout, runqueue clock,
  bandwidth arithmetic primitive, timer mode, contention state, or scheduler
  class callback changes its ownership or ordering contract.
* Reopen the helper boundary when Rust can own a retained timer, task query,
  statistics, trace, tree, lock, or diagnostic primitive without an opaque
  projection or unguarded shared access.
* Reopen the direct-entry decision when a retained helper selects a bandwidth,
  replenishment, throttle, enqueue, dequeue, or recovery transition.
* Reopen the configuration decision when any validated build class stops
  exposing all 29 direct entries or a fallback build loses one complete C
  implementation.

Exit condition
--------------

This package exits when Native, KASAN Native, KCSAN, PREEMPT_RT, and Production
directly define all 29 entries, all 29 remain unexported, the 95 active helpers
and documented KUnit isolation are the complete new C boundary, Fallback,
non-direct KASAN, and C-only retain complete implementations, and focused,
adjacent, diagnostic, object, symbol, ABI, disassembly, documentation, and
startup gates pass.

Testing
-------

``CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST`` registers the
``sched_dl_bandwidth_state`` suite.
Every configuration contains three common cases:

1. A real deadline kernel task wakes, runs, and stops cleanly.
2. Four worker threads execute deadline work concurrently.
3. Four repeated worker lifecycles create, run, and stop cleanly.

Native migration configurations add eight deterministic cases:

1. Bandwidth overflow and CPU-deactivation arithmetic.
2. Replenishment period, lag, yield, and deferred-server planning.
3. Constrained-deadline and timer-start throttling decisions.
4. Enqueue wakeup, replenishment, move, and throttle planning.
5. Dequeue save, migration, and sleep flag planning.
6. Direct-entry exercise with admission and progress rollback.
7. Entry and progress failure injection for all 29 entries.
8. Entry, progress, completion, and rollback observation for all 29 entries.

The final focused matrix ran the eleven-case suite on Native image ``#264``,
KASAN Native image ``#124``, KCSAN image ``#127``, and PREEMPT_RT image
``#128`` with lockdep.
The eight starts ran at SMP1 and SMP4 and selected 88 cases.
All 88 passed with no failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.

Temporary Fallback and C-only configurations ran the three common cases at
SMP1 and SMP4 through complete C paths.
The four starts selected 12 cases.
All 12 passed without a failure or runtime diagnostic.
A temporary KUnit configuration paired with KASAN's non-direct fallback C
path ran three cases at SMP1 and SMP4.
The two starts selected six cases.
All six passed without a failure or runtime diagnostic.
The final Fallback, C-only, and KASAN images disable KUnit again.

The adjacent Native matrix selects 20 scheduler suites on temporary Native
image ``#262`` at SMP4.
The suites are ``sched_loadavg``, ``sched_numa_hotplug``, ``sched_rq_lock``,
``sched_wake_proxy_queue``, ``sched_wake``, ``sched_fair_enqueue``,
``sched_fair_dequeue``, ``sched_fair_runtime``,
``sched_fair_entity_hierarchy``, ``sched_fair_wake``,
``sched_cfs_bandwidth``, ``sched_rt_group``, ``sched_uclamp``,
``sched_fair_tick``, ``sched_fair_idle``, ``sched_rt_place_pick``,
``sched_rt_dl_runtime``, ``sched_dl_admit_pick``, ``sched_pelt_state``,
and ``sched_idle_state``.
All 20 starts selected 216 cases.
All 216 passed with no failure, skip, or diagnostic report.
Native restores its final configuration and rebuilds final image ``#264``
after the temporary run.

All eight final configuration classes ran at SMP1 and SMP4 without KUnit
auto-run.
Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production therefore provide 16 final startup starts.
Every start reaches only the expected missing-root-filesystem panic.
No command line contains ``kunit.autorun``.
KCSAN startup uses ``nohz=off``.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, RCU stall, or lock dependency complaint.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production package objects pass their final ``LLVM=1 W=1`` builds.
Each final gate log compiles this package's C, Rust, and applicable KUnit
objects and reports zero compiler warnings or errors.
Final images are Native ``#264``, Fallback ``#134``, C-only ``#127``,
KASAN ``#107``, KASAN Native ``#124``, KCSAN ``#127``, PREEMPT_RT ``#128``,
and Production ``#123``.

Package C, Rust, and KUnit objects pass strict 2048-byte frame-limit focused
builds for KASAN and KASAN Native.
Full KASAN and KASAN Native images use ``-Wframe-larger-than=4096`` for the
existing unrelated frame-limit report in ``fs/coredump.c``.
This package does not change that file.

The final object audit reports all 29 production entries only in Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain exactly 95 helpers and zero production-entry
definitions.
Fallback, KASAN, and C-only C objects retain all 29 complete C production
definitions and zero package helpers.
Fallback and KASAN Rust objects define none of the entries, and C-only has no
Rust object.
All 29 entries remain unexported.
No production entry, helper, KUnit control, or Rust observer appears in any
checked ``Module.symvers`` or ``vmlinux.symvers``.

KUnit builds expose 13 Rust test symbols under ``rust_sched_dl_bw_test_``.
Production, Fallback, C-only, and KASAN expose none.
The ``lib/tests/sched_dl_bandwidth_state_kunit.o`` object is present only in
Native, KASAN Native, KCSAN, and PREEMPT_RT.
The temporary negative Fallback Rust object was moved out of the Fallback
build tree before the final audit.

Independent GPL and proprietary external probes ran against Native,
Fallback, and Production.
Each probe contains all 29 unexported entry references.
Modpost rejects every probe, reports ten unresolved symbols, and suppresses
the remaining nineteen unresolved-symbol reports.
No entry or helper gains a module ABI.

Disassembly finds all 29 function bodies in every configuration class:

* Native Rust: 1468 instructions.
* Production Rust: 740 instructions.
* KASAN Native Rust: 2215 instructions.
* KCSAN Rust: 1468 instructions.
* PREEMPT_RT Rust: 1468 instructions.
* Fallback C: 2371 instructions.
* C-only C: 2285 instructions.
* KASAN C: 7011 instructions.

Seven negative gate variants reject wrong export class, wrong helper count
94, wrong helper prefix, a Fallback Rust definition, a missing Fallback C
object, a missing Native Rust object, and malformed JSON.

Package Rustfmt, Native/KUnit and Production Clippy, full Rustdoc, changed-hunk
``clang-format``, strict checkpatch, and ``git diff --check`` pass.
Focused Sphinx reports only the existing unknown
``../process/kernel-docs`` document in ``Documentation/rust/index.rst``.
