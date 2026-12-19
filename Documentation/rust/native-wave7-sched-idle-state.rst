.. SPDX-License-Identifier: GPL-2.0

Wave 7 native scheduler idle state
==================================

Scope
-----

This package closes generic idle-loop orchestration for every CPU.
Rust selects the cpuidle path and idle scheduling class transitions.
Rust also owns polling control, tick policy, CPU startup, idle injection,
execution accounting, failure recovery, and completion order.
``CONFIG_RUST_SCHED_IDLE_STATE`` depends on ``RUST`` and ``CPU_IDLE``.
It selects direct Rust definitions for 22 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 22 production entries:

* ``sched_idle_set_state()``
* ``cpu_idle_poll_ctrl()``
* ``call_cpuidle_s2idle()``
* ``call_cpuidle()``
* ``idle_call_stop_or_retain_tick()``
* ``cpuidle_idle_call()``
* ``do_idle()``
* ``cpu_in_idle()``
* ``idle_inject_timer_fn()``
* ``play_idle_precise()``
* ``cpu_startup_entry()``
* ``select_task_rq_idle()``
* ``balance_idle()``
* ``wakeup_preempt_idle()``
* ``put_prev_task_idle()``
* ``set_next_task_idle()``
* ``pick_task_idle()``
* ``dequeue_task_idle()``
* ``task_tick_idle()``
* ``switching_to_idle()``
* ``prio_changed_idle()``
* ``update_curr_idle()``

The 21 internal entries remain unexported.
``play_idle_precise()`` preserves its original GPL module export through
the retained C export directive.
The package adds no other module export.

Rust ownership
--------------

``rust/kernel/sched_idle_state.rs`` holds the direct implementations with
their original signatures.
Rust owns idle state selection, cpuidle decision order, polling control,
entry and exit sequencing, CPU startup, idle-injection lifetime, task
accounting, callback ordering, failure rollback, and final state transitions.
No public C entry uses a tail call into Rust.

The idle scheduler decision follows the retained cpuidle availability,
suspend-to-idle, forced-latency, governor, and single-state order.
Rust checks a pending reschedule before it reads device-specific latency.
Rust evaluates cpuidle availability before it reads either latency limit or
driver state count.
That short-circuit order preserves early boot behavior when device or driver
state is incomplete.

Suspend-to-idle clears polling before entry.
An already pending reschedule returns without a cpuidle transition.
When suspend-to-idle is rejected, Rust retains the original fallback to the
deepest permitted state and tick stop.
The governor path passes its selected tick-stop decision to the retained
tick primitive.
The governor reflection callback runs after every entry attempt.
Every non-return path restores polling before completion.
The exit check reports disabled IRQs and restores them before completion.

The generic idle loop handles offline CPUs before any balance or tick work.
An online CPU runs idle balance, publishes polling, enters tick idle state,
and checks rescheduling before each entry.
Rust disables interrupts across architecture preparation, RCU deferred-wakeup
flush, polling checks, and the cpuidle or physical poll decision.
The physical poll path restarts the tick before it enters the retained
``__cpuidle`` polling primitive.
The cpuidle path receives whether the previous idle entry obtained a tick.
Rust reads the new tick result after each entry and runs the architecture
exit hook before the next loop check.

After the loop, Rust propagates the pending reschedule into the preemption
representation, exits tick idle state, clears polling, applies the required
order barrier, flushes SMP calls, and calls the retained idle scheduler
entry.
Livepatch state is sampled and updated only after that scheduler boundary.

Polling control uses the original signed counter transition.
An enabled control increments the counter.
A disabled control decrements it and reports a negative result.
An underflow warning follows the decrement, as in the complete C path.

An idle-injection timer marks completion before it sets need-reschedule.
The timer returns no restart request.
The bounded ``play_idle_precise()`` path validates six caller invariants,
checks RCU sleep legality, disables preemption, marks the task idle, and
applies the deepest-state override.
Rust initializes a live stack timer and waits only while its completion flag
remains clear.
On exit, Rust clears the override first.
Rust then rereads task flags before it removes only ``PF_IDLE``.
This preserves any unrelated flag updates that occurred during idle.
Rust folds a pending reschedule before it reenables preemption.

CPU startup marks the new idle task, runs architecture idle preparation,
publishes the hotplug online-idle state, and enters the permanent idle loop.
The scheduler callbacks keep their original class-specific contracts:

* Idle selection returns the task's assigned CPU.
* Idle balancing reports the impossible case and returns one.
* A runnable task preempting idle always marks the runqueue for rescheduling.
* Leaving idle accounts runtime, publishes the SCX idle exit, and updates the
  runqueue idle average.
* Entering idle updates the idle core, publishes SCX idle entry, accounts the
  scheduler idle counter, records execution start, and updates lost-idle PELT
  time.
* Picking idle notifies SCX only for an idle-to-idle re-pick.
* Idle dequeue releases the runqueue lock and IRQs, reports the fatal sleep
  attempt, then reacquires the lock and IRQs before returning.
* Tick accounting updates elapsed idle execution time.
* Switching to idle and a changed idle priority remain fatal invariants.
* Positive idle runtime updates the entity start before fair-server and
  extended-server accounting.

Every returning direct entry records admission and progress explicitly in
KUnit builds.
CPU startup records the same entry and progress marks before its permanent
idle loop.
The focused failure matrix uses a synthetic startup path because the real
entry cannot return.
Failure injection consumes one armed entry and stage, clears that target,
and records rollback.
A failed entry or progress point returns before caller state can change in
the focused synthetic checks.
Successful entries record completion separately from rollback.
Production and other non-KUnit builds compile these records to empty
operations.

Retained C boundary
-------------------

The package adds 68 narrow helper declarations in
``include/linux/sched-idle-state-rust.h``.
The helper prefix is ``rust_helper_sched_idle_``.
Each helper provides one reviewed task, runqueue, timer, cpuidle, tick,
architecture, scheduler-completion, lock, ordering, or diagnostic primitive.
The active helper set is enabled only with ``CONFIG_RUST_SCHED_IDLE_STATE``.

C retains the physical ``__cpuidle`` functions ``cpu_idle_poll()`` and
``default_idle_call()``.
C also retains the ``DEFINE_SCHED_CLASS(idle)`` table and all callback slots.
The physical functions preserve their ``__cpuidle`` text placement,
instrumentation bounds, architecture idle instruction, and polling loop.
The C table preserves the scheduler-class ABI.

The retained C boundary includes cpuidle driver and governor operations,
tick and NOHZ state, CPU hotplug transitions, RCU and deferred-wakeup
primitives, SMP call flushing, livepatch callbacks, SMP and preemption
operations, local-IRQ state, and ordering barriers.
C owns task, runqueue, scheduler-entity, cpuidle, hrtimer, and timer layouts.
C owns task flags and CPU relation queries, runqueue clocks, locks, scheduler
statistics, SCX, deadline servers, scheduler completion, reschedule, and
idle scheduling primitives.
The complete C fallback remains compiled when the Rust option is disabled.
C-only builds retain that complete path with Rust disabled.
The four local cpuidle helpers use ``__used`` in non-direct builds so the
complete C fallback retains independent audit symbols.

One C export directive remains for ``play_idle_precise()`` in every build.
It supplies the original GPL export class while native builds use the Rust
function definition.
The Rust automatic exporter skips all 22 selected symbols so the package adds
no duplicate export metadata.

``CONFIG_SCHED_IDLE_STATE_KUNIT_TEST`` depends on ``KUNIT`` and ``CPU_IDLE``.
It registers the ``sched_idle_state`` suite.
Rust adds eleven test observers under the prefix
``rust_sched_idle_state_test_`` when the native migration and KUnit test
option are both enabled.
These observers remain outside the 68-helper production boundary.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Physical idle instructions and instrumentation
     - C ``cpu_idle_poll()``, ``default_idle_call()``, arch hooks, trace and
       instrumentation bounds
     - Retained ``__cpuidle`` functions preserve physical no-instrumentation
       entry, architecture idle instructions, polling spin behavior, tick
       broadcast handling, and trace ABI. Rust owns when and in what order
       these functions run.
     - poll control, cpuidle plans, direct entries, diagnostic builds, final
       startup, and disassembly.
   * - Cpuidle, tick, hotplug, RCU, and livepatch callbacks
     - C cpuidle framework and governor calls, tick and NOHZ operations,
       hotplug transitions, RCU and SMP-call hooks, livepatch callbacks, and
       IRQ and preemption primitives
     - Retained callbacks preserve framework ownership, interrupt state,
       hotplug protocol, deferred wakeup, RCU ordering, and callback ABIs.
       Rust owns decision branches, tick policy, entry and exit order, and
       failure recovery.
     - cpuidle, tick, direct rollback, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, four workers, and final startup.
   * - Task, runqueue, timer, and scheduler primitives
     - C task and runqueue layouts, task flags, CPU relation, runqueue
       clocks, entity projection, timer setup and start, locks, scheduler
       accounting, SCX, deadline servers, reschedule, and idle scheduling
     - Retained layouts and primitives preserve generated bindings, locks,
       timer storage, accounting implementation, and scheduler class ABI.
       Rust owns idle entry and injection lifetime, callback order, state
       checks, execution updates, and final transitions.
     - idle injection, play validation, direct entries, callback order,
       four workers, KASAN Native, PREEMPT_RT lockdep, and object audits.
   * - Diagnostics, failure injection, and KUnit observation
     - C warning, bug, bad-dequeue report and stack dump, static KUnit
       harness, and eleven Rust observers
     - Retained diagnostics preserve warning, fatal, stack, and printk ABIs.
       Rust owns when diagnostics run, failure stages, rollback, counters,
       completion order, and all-entry observation.
     - direct rollback, 22-entry failure matrix, stage order, four workers,
       and negative gate records.
   * - Direct symbols, configuration, 68 helpers, and KUnit isolation
     - Rust entry module, package header, complete fallback definitions,
       eleven Rust observers, and the KUnit object
     - Rust directly defines all 22 entries. C retains complete fallback and
       C-only implementations, exactly 68 helpers, one preserved GPL export
       directive, and the documented KUnit isolation.
     - eight builds, strict frame-limit builds, object and helper audits,
       export checks, external-module probes, disassembly, focused and
       adjacent tests, and KUnit isolation.

Risk
----

A cpuidle decision defect can dereference incomplete early-boot state, skip
rescheduling, select the wrong tick policy, or misorder suspend-to-idle and
forced-latency fallbacks.
An entry defect can leave polling or IRQs inconsistent, omit an architecture
or RCU callback, lose a tick result, or skip post-schedule livepatch work.
A polling-control defect can clamp the signed count, skip underflow
detection, or apply the wrong increment direction.
A stack-timer defect can mark completion after rescheduling, leak an armed
state, or drop a restart decision.
A bounded-idle defect can accept invalid caller state, clear unrelated task
flags, leave the deepest-state override active, or reenable preemption before
folding pending work.
A scheduler-class defect can select the wrong CPU, duplicate SCX idle
entry, invert SCX notification, account a nonpositive interval, or skip
fair-server and extended-server updates.
A failure-injection defect can mutate state after failure, retain its armed
target, or report completion without a successful transition.

Exit condition
--------------

Remove a row when Rust can own the named physical instruction, layout,
framework callback, lock, timer, scheduler primitive, or diagnostic without
an opaque projection or unguarded shared access.
This package exits only when Native and Production directly define all 22
entries.
C must retain exactly 68 active helpers and the documented KUnit isolation.
The 21 internal entries must remain unexported, and ``play_idle_precise()``
must retain its GPL class.
Fallback, non-direct KASAN, and C-only must retain complete implementations.
No public C tail-call adapter may remain for this boundary.
The focused, adjacent, diagnostic, symbol, disassembly, ABI, boot,
documentation, strict-build, and formatting gates must pass.

Review conditions
-----------------

* Reopen the boundary when Rust can own task or runqueue layouts, cpuidle
  storage, hrtimer setup, locks, architecture hooks, tick state, hotplug
  transitions, scheduler completion, or diagnostics without an opaque C
  projection.
* Reopen the boundary when the helper count, helper prefix, physical
  ``__cpuidle`` functions, scheduler-class table, GPL export metadata,
  Kconfig gate, fallback ownership, or KUnit isolation changes.

Ordering and invariants
-----------------------

1. Polling control increments on enable and decrements on disable.
2. A negative polling count reports a warning after the decrement.
3. A pending reschedule prevents every cpuidle entry and restores local
   IRQs before return.
4. Cpuidle availability is checked before device latency or driver state
   count is read.
5. Suspend-to-idle has priority over an individually forced idle latency.
6. A forced idle limit has priority over the multi-state governor.
7. A driver with more than one state selects the governor path.
8. A single-state or zero-state driver attempts state zero without a governor
   call.
9. Every governor entry calls reflection after the entry attempt.
10. Suspend-to-idle and forced-latency paths stop the idle tick before state
    search and entry.
11. Every non-return idle path restores polling before completion.
12. Idle completion reports disabled IRQs and restores them before return.
13. A disabled polling control that becomes negative reports its warning
    after the state update.
14. The idle loop handles an offline CPU before idle balance and tick entry.
15. The online idle loop sets polling and enters tick idle state before its
    first reschedule check.
16. Interrupts stay disabled from the pre-entry check through architecture
    preparation and callback dispatch until a permitted idle entry begins.
17. Polling mode restarts the tick before the physical polling primitive.
18. The cpuidle path receives the previous tick result as its stop-tick
    request.
19. Each idle iteration reads the new tick result and runs the architecture
    exit hook before the next reschedule check.
20. The idle exit path propagates pending rescheduling before tick exit,
    polling clear, ordering barrier, SMP-call flush, scheduler entry, and
    post-schedule livepatch work.
21. ``cpu_in_idle()`` includes the start boundary and excludes the end
    boundary.
22. The injection timer stores completion before it sets need-reschedule.
23. The injection timer returns ``HRTIMER_NORESTART``.
24. ``play_idle_precise()`` validates FIFO policy, single-CPU affinity,
    kernel-thread status, no-affinity-lock status, nonzero duration, and
    absence of user memory before any state change.
25. ``play_idle_precise()`` checks RCU sleep legality, disables preemption,
    sets ``PF_IDLE``, and applies deepest-state override before timer setup.
26. ``play_idle_precise()`` clears deepest-state override first on exit.
27. ``play_idle_precise()`` rereads flags and clears only ``PF_IDLE``.
28. ``play_idle_precise()`` folds pending rescheduling before preemption
    enable.
29. CPU startup sets ``PF_IDLE``, runs architecture preparation, publishes
    hotplug online-idle state, and enters the permanent idle loop.
30. Idle task selection returns ``task_cpu()`` without migration.
31. Idle balancing reports the warning and returns one.
32. Idle preemption marking always calls the retained reschedule primitive.
33. Putting the previous idle task accounts runtime, publishes SCX exit,
    then updates the runqueue idle average.
34. Setting idle as next task updates idle core, publishes SCX entry,
    accounts scheduler statistics, records the task clock, then updates PELT
    lost-idle state.
35. Picking idle publishes SCX re-pick only when the current task is already
    idle.
36. Dequeueing idle releases the runqueue lock and IRQs before diagnostic
    report and stack dump, then reacquires both.
37. Tick accounting updates current idle execution time.
38. Switching to idle and changing idle priority reach the retained fatal
    invariant after admission and progress checks.
39. Idle runtime updates execute only for a positive task-clock delta.
40. A positive idle runtime updates fair-server state before optional
    extended-server state.
41. Failure injection records admission before its entry check.
42. A progress failure returns without a state commit and records rollback.
43. Entry failure consumes the armed target and records rollback without
    completion.
44. Successful state work records completion separately from rollback.
45. Test observation applies only when its documented KUnit configuration is
    enabled.

Testing
-------

``CONFIG_SCHED_IDLE_STATE_KUNIT_TEST`` registers the ``sched_idle_state``
suite.
Every configuration contains three common cases:

1. One real kernel thread wakes, runs, and stops cleanly through the idle
   class integration.
2. Four worker threads execute concurrently and report positive work.
3. Four repeated worker lifecycles create, run, and stop cleanly.

Native migration configurations add eight deterministic cases:

1. Direct polling control, text bounds, idle selection, and injection timer
   callback behavior.
2. Cpuidle path priority and tick-policy planning.
3. Every bounded-idle validation bit.
4. Tick stop and retention policy for all input combinations.
5. Signed execution-delta bounds, including unsigned wraparound.
6. Direct polling and injection-timer rollback with successful recovery.
7. Entry and progress failure injection for all 22 entries.
8. Entry, progress, completion, and rollback stage observation for all 22
   entries.

The final focused matrix ran the eleven-case suite on Native image ``#256``,
KASAN Native image ``#120``, KCSAN image ``#123``, and PREEMPT_RT image
``#124`` with lockdep.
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
image ``#253`` at SMP4.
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
Native restores its final configuration and rebuilds final image ``#256``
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
Final images are Native ``#256``, Fallback ``#129``, C-only ``#123``,
KASAN ``#101``, KASAN Native ``#120``, KCSAN ``#123``, PREEMPT_RT ``#124``,
and Production ``#119``.

Package C, Rust, and KUnit objects pass strict 2048-byte frame-limit focused
builds for KASAN and KASAN Native.
Full KASAN and KASAN Native images use ``-Wframe-larger-than=4096`` for the
existing unrelated frame-limit failures in ``fs/coredump.c`` and
``lib/tests/workqueue_rescuer_state_kunit.o``.
This package does not change either file.

The final object audit reports all 22 production entries only in Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain exactly 68 helpers and zero production-entry
definitions.
Fallback, KASAN, and C-only C objects retain all 22 complete C production
definitions and zero package helpers.
Fallback and KASAN Rust objects define none of the entries, and C-only has no
Rust object.
All 21 internal entries remain unexported.
One retained C export directive supplies ``play_idle_precise()`` through
``EXPORT_SYMBOL_GPL`` in every class.
The Rust automatic exporter skips all 22 selected symbols, so the Rust object
adds no duplicate export metadata.
No internal entry, production helper, KUnit control, or Rust observer appears
in any checked ``vmlinux.symvers``.

KUnit builds expose eleven Rust test symbols under
``rust_sched_idle_state_test_``.
Production, Fallback, C-only, and KASAN expose no KUnit controls.
The ``lib/tests/sched_idle_state_kunit.o`` object is present only in Native,
KASAN Native, KCSAN, and PREEMPT_RT.
The temporary negative Fallback Rust object was moved out of the Fallback
build tree before the final audit.

Independent GPL and proprietary external probes ran against Native,
Fallback, and Production.
The six internal probes each contain all 21 internal entry references.
Modpost rejects every internal probe, reports ten unresolved symbols, and
suppresses the remaining eleven unresolved-symbol reports.
The three GPL probes for ``play_idle_precise()`` pass modpost.
The three proprietary probes are rejected because ``play_idle_precise()`` is
GPL-only.
No internal entry or helper gains a module ABI.

Disassembly finds all 22 function bodies in every configuration class:

* Native Rust: 1109 instructions.
* Production Rust: 648 instructions.
* KASAN Native Rust: 1530 instructions.
* KCSAN Rust: 1109 instructions.
* PREEMPT_RT Rust: 1112 instructions.
* Fallback C: 540 instructions.
* C-only C: 551 instructions.
* KASAN C: 1380 instructions.

Seven negative gate variants reject wrong export class, wrong helper count
67, wrong helper prefix, a Fallback Rust definition, a missing Fallback C
object, a missing Native Rust object, and malformed JSON.

Package Rustfmt, Native and Production Clippy, full Rustdoc, direct and
changed-hunk ``clang-format``, strict checkpatch, and ``git diff --check``
pass.
Focused Sphinx reports only the existing unknown
``../process/kernel-docs`` document in ``Documentation/rust/index.rst`` and
the undefined ``getting_llvm`` label in
``Documentation/rust/quick-start.rst``.
Strict checkpatch applies the documented suppressions for file path changes,
kernel macro line layout, export metadata, the retained fatal BUG invariant,
and lockdep message classes.
