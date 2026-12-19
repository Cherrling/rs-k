.. SPDX-License-Identifier: GPL-2.0

Wave 7 native scheduler pressure stall information state
========================================================

Scope
-----

This package closes PSI scheduler and cgroup entry points for task-state
classification, per-CPU time sampling, weighted aggregation, running
averages, trigger windows, trigger admission and lifetime, RT polling,
display, and userspace polling.
``CONFIG_RUST_SCHED_PSI_STATE`` depends on ``RUST``, ``SMP``, and ``PSI``.
It selects direct Rust definitions for 15 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 15 production entries:

* ``psi_init()``
* ``psi_task_change()``
* ``psi_task_switch()``
* ``psi_account_irqtime()``
* ``psi_memstall_enter()``
* ``psi_memstall_leave()``
* ``psi_cgroup_alloc()``
* ``psi_cgroup_free()``
* ``cgroup_move_task()``
* ``psi_cgroup_restart()``
* ``psi_show()``
* ``psi_trigger_create_rtpoll_worker()``
* ``psi_trigger_create()``
* ``psi_trigger_destroy()``
* ``psi_trigger_poll()``

``psi_memstall_enter()`` and ``psi_memstall_leave()`` retain their original
GPL module export.
The C export directives stay outside both implementation branches.
The remaining 13 entries remain unexported.
No helper or KUnit symbol receives a module export.

Rust ownership
--------------

``rust/kernel/sched_psi_state.rs`` holds the direct implementations with
their original signatures.
Rust owns PSI task classification, per-CPU sampling, weighted aggregation,
running-average arithmetic, trigger admission, trigger windows, trigger
rate limiting, trigger lifetime, RT polling state, rollback, and completion
ordering.
No public C entry uses a tail call into Rust.
C retains shared PSI storage and layouts, seqcounts, locks, per-CPU and
object allocation, task and cgroup queries, workqueues, timers, waitqueues,
kthreads, RCU, user parsing, output formatting, warning and diagnostic
helpers, and complete fallback bodies.

Entry admission and fallback order
----------------------------------

Every direct entry records admission before it consumes an armed failure
point.
An admission failure records rollback and returns the original safe value.
A progress failure records rollback before caller-visible progress.
Successful work records completion separately from rollback.
Production and other non-KUnit builds compile the observation operations to
empty operations.

The complete C fallback enters the same semantic path.
Fallback rows ignore the injected failure controls.
The 15 entries cover the following groups:

* Scheduler initialization and task accounting.
* IRQ and memory-stall accounting.
* Cgroup PSI allocation, release, migration, and restart.
* Display and polling.
* Trigger creation, destruction, and lifetime.

Initialization and task classification
--------------------------------------

``psi_init()`` reads the retained runtime and cgroup enable state.
It disables the corresponding static branches when the feature is disabled
or restricted.
It computes the two-second average period in nanoseconds once and publishes
that value with release ordering.
It initializes the static system group only after the period is visible.

``psi_task_change()`` ignores tasks with PID zero.
It validates each requested task-state transition before changing the
retained task PSI flags.
Rust reports an inconsistent request once, then still applies the requested
clear and set masks.
The writer holds the retained runqueue serialization and the per-CPU
seqcount.
It samples the CPU clock once, walks the selected cgroup group and every
parent, and completes the seqcount after all group changes.

Each group change decrements the selected task counts before it increments
the new counts.
Rust reports a task-count underflow once and prevents unsigned underflow.
The state classifier derives IO some and full, memory some and full, CPU
some and full, non-idle, and on-CPU retention from those counts.
An active memory-stall task on the current CPU forces memory-full state.
Rust records elapsed time for the previous mask before it publishes the new
one.
An enabled group that intersects the RT polling state set schedules polling
work.
An average-clock wake schedules delayed average work when that work is not
already pending.

``psi_task_switch()`` writes one coherent runqueue transition.
Rust marks the incoming task on-CPU and advances each cgroup until it finds
the first group shared with the incoming task.
Rust then clears the outgoing task's on-CPU state, and also clears running,
memory-stall-running, or sets IO-wait state when the switch is a sleep.
The switch skips average-clock wake for the retained average-work worker.
If the previous and next task state differ beyond on-CPU, Rust applies the
remaining transition to the shared group and its parents.
One seqcount write section covers both tasks.

IRQ and memory-stall accounting
-------------------------------

``psi_account_irqtime()`` rejects disabled PSI, disabled IRQ-time
accounting, PID-zero tasks, unchanged task groups, and non-positive clock
deltas.
It requires the retained runqueue lock, reads the CPU IRQ-time counter, and
publishes the consumed value.
For each enabled cgroup, Rust closes the previous state interval and adds
the positive delta to the IRQ-full counter.
It schedules RT polling when any group polls IRQ-full state.
When IRQ-time accounting is disabled, the direct entry keeps its ABI and
returns after the admission and completion sequence.

``psi_memstall_enter()`` and ``psi_memstall_leave()`` preserve nested
sections through the caller's flags word.
Disabled PSI records completion without touching task state.
An already-nested enter and a nested leave return without a second
transition.
Rust allocates real storage for the opaque bindgen runqueue-flag type.
It takes the current runqueue lock with interrupts disabled, changes the
memory-stall task bit and PSI mask together, and releases the lock.
The enter and leave paths use the same group-order and seqcount rules as
ordinary task changes.

Cgroup PSI lifecycle
--------------------

``psi_cgroup_alloc()`` returns zero without allocation when cgroup PSI is
disabled.
Rust allocates a group and its per-CPU storage.
If per-CPU allocation fails, Rust frees the group before it returns
``-ENOMEM``.
The initialized group receives its parent before Rust publishes it through
the retained cgroup pointer.
The root cgroup maps to the static system group.

``psi_cgroup_free()`` leaves disabled cgroup state untouched.
For an enabled dying group, Rust cancels delayed average work and shuts down
the RT polling timer before it frees per-CPU storage.
It reports a retained active RT polling state as a trigger leak, then frees
the group.
No new reader can see the group because the caller removed it before this
entry.

``cgroup_move_task()`` assigns the retained CSS set when cgroup PSI is
disabled.
For enabled PSI, Rust acquires the task's runqueue lock.
It removes the task's existing PSI flags from the old group, assigns the new
CSS set, and adds the same flags to the new group before unlock.
The remove, assignment, and add order prevents double accounting.

``psi_cgroup_restart()`` returns for a disabled group.
For each possible CPU, Rust acquires that runqueue with interrupts disabled,
opens the writer seqcount, samples the clock, and recomputes the group mask
from retained task counts.
It updates elapsed state time and closes the seqcount before unlock.

Sampling and weighted aggregation
---------------------------------

Rust reads each per-CPU snapshot between a retained seqcount begin and retry.
The snapshot includes the current state times, mask, state start, and
current-CPU task counts.
It extrapolates an active state through the current CPU clock before it
compares values with the previous aggregator snapshot.
Rust computes unsigned wrapping deltas and publishes each new previous
value.
For delayed average work, it marks rescheduling when the current worker CPU
has more than one active task or another CPU changes non-idle time.

Aggregation skips impossible CPUs.
For each possible CPU, non-idle time in jiffies weights every state delta.
Rust divides each weighted state sum by the maximum of total non-idle time
and one.
It adds that scaled value to cumulative totals for the selected aggregator.
The denominator guard prevents division by zero when all possible CPUs are
idle.

Running averages
----------------

The average update uses the retained two-second period, last sample time,
next scheduled sample time, and current scheduler clock.
Rust derives missed average periods with wrapping arithmetic.
It advances the next sample time by the missed periods plus the current
period.
It then calculates the current sample duration against the last update after
the missed periods.

Each total exposes a clipped sample duration no greater than one period.
Rust advances the retained aggregate total before it applies the averages.
Missed periods first decay each of the 10-second, 60-second, and 300-second
fixed-point averages toward zero.
The current sample then applies the original integer percentage scaling and
fixed-point decay constants.
The update sequence runs before Rust stores the next update time.

The delayed average worker holds the retained average lock through sampling,
trigger updates, and average updates.
Rust reschedules the delayed worker only when sampling requested it.
The work callback derives its group from the embedded work item through a
retained helper.

Trigger windows and event state
-------------------------------

Rust represents each trigger window with a size, start time, start value,
and previous growth.
An elapsed interval within the window combines current total growth with a
linear interpolation from the previous growth.
After the window expires, Rust resets its start time and value and retains
current growth as the next previous-growth value.

Trigger updates run under the retained aggregator lock.
Rust tracks cumulative total, aggregator total, and the pending-event bit.
It updates the window only for new stall activity.
Rust compares growth with the stored threshold before it marks an event
pending.
A pending event cannot fire again until the current window has elapsed after
the previous event time.
Rust claims a pending event with an atomic compare-exchange from zero to one.
It wakes the event waitqueue or notifies the retained kernfs open file, then
records the event time and clears the pending bit.

Trigger creation and lifetime
-----------------------------

Trigger planning maps every resource and full/some request to the original
state number.
Only IRQ-full accepts the IRQ resource when IRQ time accounting exists.
Rust rejects a state outside the normal pressure range, a zero or oversized
window, an unprivileged window that is not a multiple of two seconds, a zero
threshold, and a threshold larger than its window.
A privileged trigger uses RT polling.
An unprivileged trigger uses delayed averages.

``psi_trigger_create()`` checks disabled PSI, parses the threshold, window,
and full marker through retained user parsing, and applies the Rust trigger
plan.
It returns negative errno pointers for disabled PSI, parse failure,
invalid state, and allocation failure.

Rust allocates and initializes one trigger before publication.
The initial window starts at the current RT polling total with zero previous
growth.
Rust initializes the event, open-file or waitqueue callback, pending state,
and aggregator.
For RT polling, it links the trigger under the retained lock, lowers the
minimum polling period to one tenth of the window, increments the per-state
trigger count, and adds the state to the polling mask.
The output flag requests a worker only when no retained RCU worker pointer
exists.
For delayed averages, Rust links the trigger and increments the per-state
average count under the retained average lock.

The RT worker entry calls retained kthread creation with a Rust callback and
the live group pointer.
It converts pointer errors to errno values.
Under the retained polling lock, it publishes a worker only if the RCU task
pointer is still empty.
It clears the wakeup word, wakes the worker, publishes the task with RCU, and
schedules polling work.
A duplicate concurrent request stops the newly created task after unlock.

``psi_trigger_destroy()`` wakes or notifies any waiting poller before it
removes the trigger.
Rust unlinks only a linked trigger and decrements the matching state count.
When the last RT trigger for a state disappears, Rust removes that state
from the polling mask.
When the removed window supplied the minimum period, Rust rescans the trigger
list for a smaller remaining update interval.
When no RT state remains, Rust disables the polling horizon, detaches the
worker pointer, and deletes the timer.
Rust then synchronizes RCU before it stops a detached worker.
It clears the scheduled word and frees the trigger once.

RT polling and workers
----------------------

Rust schedules one retained timer only when the scheduled word changes from
zero to one.
It reads the worker pointer under RCU.
Without a worker, Rust clears the scheduled word.
With a worker, it modifies the retained timer for the requested delay.
A forced schedule can shorten an existing timer.

The retained timer callback sets a wakeup word and wakes the RT worker.
The worker waits interruptibly until that word is set or the kthread stop
flag is visible.
After each wake, it acquires the polling lock and performs one polling step.
The worker sets the low RT FIFO policy before it enters the wait loop.

One polling step checks the retained deadline.
Rust clears and fences the scheduled word after the deadline expires.
It samples per-CPU time for the polling aggregator and compares changed
states with the polling mask.
When polling work remains and the previous sampling horizon expired, Rust
initializes every trigger window from the current polling total and opens a
new horizon.
Rust carries lateness into the next schedule choice.
When the next sample time arrives, it updates triggers and copies cumulative
totals into the RT aggregate before it schedules the next period.

Display and userspace polling
-----------------------------

``psi_show()`` returns ``-EOPNOTSUPP`` when PSI is disabled or a requested
IRQ row is unavailable.
It takes the retained average lock, samples all per-CPU time, and updates
averages only when the next update is due.
Rust releases the lock before it emits rows.
For ordinary resources it emits some and full rows.
The system group does not emit a CPU-full row.
The IRQ resource emits one full row.
Rust divides cumulative totals by nanoseconds per microsecond and delegates
formatting to the retained line helper.

``psi_trigger_poll()`` returns the default error mask when PSI is disabled or
the published trigger pointer is null.
It reads the trigger under RCU protection and registers the retained
event-wait or kernfs poll wait.
Rust consumes an asserted event with an atomic compare-exchange from one to
zero.
An asserted event adds the priority flag to the normal polling mask.
The function owns event consumption and the final mask.

KUnit, failure, and isolation
-----------------------------

The package adds 12 KUnit cases in
``lib/tests/sched_psi_state_kunit.c``.
Four common cases run the real task, four-worker, repeat, and memory-stall
paths through either implementation.
The eight native-only cases cover trigger lifetime, the admission and
progress failure matrix, stage ordering, state classification, window
update, average arithmetic, average planning, and trigger planning.
Rust adds 14 focused KUnit controls with prefix
``rust_sched_psi_test_``.
These controls live outside the 174 production helpers and are absent from
Production, Fallback, and C-only Rust objects.
The KUnit object is ``lib/tests/sched_psi_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

Focused matrix evidence
-----------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed the
12-case suite at SMP1 and SMP4.
The eight starts selected 96 cases.
Every selected case passed without a failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.
Native also passed six consecutive SMP4 starts with 72 selected cases.

Temporary Fallback and C-only configurations passed the 4 common cases at
SMP1 and SMP4 through complete C paths.
A temporary KUnit configuration paired with non-direct KASAN fallback also
passed the 4 common cases at both CPU counts.
The six temporary starts selected 24 cases.
Every case passed without a failure or runtime diagnostic.
The final Fallback, C-only, and KASAN images restore KUnit to disabled.

Adjacent matrix evidence
------------------------

The adjacent Native matrix uses a temporary Native image with all scheduler
KUnit suites enabled.
It runs all 23 scheduler suites at SMP4 with ``psi=1``:
``sched_psi_state``, ``sched_cfs_bandwidth``, ``sched_dl_admit_pick``,
``sched_dl_bandwidth_state``, ``sched_fair_dequeue``,
``sched_fair_enqueue``, ``sched_fair_entity_hierarchy``,
``sched_fair_idle``, ``sched_fair_runtime``, ``sched_fair_tick``,
``sched_fair_wake``, ``sched_idle_state``, ``sched_loadavg``,
``sched_numa_balance_state``, ``sched_numa_hotplug``, ``sched_pelt_state``,
``sched_rq_lock``, ``sched_rt_dl_runtime``, ``sched_rt_group``,
``sched_rt_place_pick``, ``sched_uclamp``, ``sched_wake``, and
``sched_wake_proxy_queue``.
The NUMA suite also uses ``numa_balancing=enable``.
All 23 starts selected 250 cases.
All 250 passed with no failure, skip, or runtime diagnostic.
Native restores its final configuration and rebuilds the final image after
the temporary run.

Startup, build, and ABI evidence
--------------------------------

All eight final configuration classes ran at SMP1 and SMP4 without KUnit
auto-run.
Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production provide 16 final startup starts.
Every start reaches only the expected missing-root-filesystem panic.
No command line contains ``kunit.autorun``.
KCSAN startup uses ``nohz=off``.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, RCU stall, or lock dependency complaint.

``psi.c`` is included by ``kernel/sched/build_utility.c``, so final C object
evidence uses ``kernel/sched/build_utility.o``.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all 15 entries.
Their C objects define none of the entries and retain 174 narrow helpers.
Fallback and non-direct KASAN Rust objects define none of the entries and
retain no package helpers.
Their C objects retain all 15 complete implementations and define no
package helpers.
C-only has no Rust object and retains all 15 complete C implementations
with no package helpers.

KASAN and KASAN Native passed strict 2048-byte frame builds for the package
C object.
KASAN Native also passed the same frame limit for the KUnit object.
Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production package-object builds passed ``LLVM=1 W=1`` with zero warnings.
Full KASAN image builds hit unrelated frame-size failures in existing tree
code, starting with a 2072-byte report in ``fs/coredump.c``.
The final KASAN image links used ``KCFLAGS=-Wno-error=frame-larger-than``
to allow those existing unrelated diagnostics.
The package C object and KUnit object were rebuilt separately under strict
2048-byte checks without that override.

``psi_memstall_enter()`` and ``psi_memstall_leave()`` appear as
``EXPORT_SYMBOL_GPL`` in the current Native, Fallback, and Production symbol
tables and in every final ``vmlinux.symvers``.
The other 13 entries do not appear as module exports.
No PSI helper or test symbol appears as a module export.
GPL external-module probes link against both memstall entries in Native,
Fallback, and Production.
Proprietary probes are rejected by modpost because both entries are
GPL-only.

Retained boundaries
-------------------

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared PSI, scheduler, cgroup, task, work, timer, wait, trigger, and
       window layouts
     - C shared layouts, generated bindings, explicit numeric projections,
       and object sizes
     - Retained layouts preserve the scheduler and PSI ABI. Rust owns state
       classification, arithmetic, transition decisions, and ordering.
     - Builds, object audits, focused KUnit, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and disassembly.
   * - Seqcounts, locks, and runqueue serialization
     - C per-CPU seqcounts, PSI mutexes, runqueue locks, and interrupt flags
     - Retained primitives preserve interrupt state, runqueue serialization,
       low-level lock classes, and coherent per-CPU snapshots. Rust owns
       read-retry, write ordering, and group traversal.
     - Task-switch, four-worker, memstall, KASAN Native, KCSAN, lockdep,
       and strict frame tests.
   * - Scheduler, clock, CPU, task, and cgroup queries
     - C clock conversion, CPU enumeration, static keys, task flags and
       groups, IRQ time, current CPU, and cgroup hierarchy queries
     - Retained queries preserve architecture time, static-branch state, and
       shared task and cgroup access. Rust owns periods, deltas, masks,
       parent walks, and admission.
     - State classification, window, average, irq path, cgroup paths, and
       final startup.
   * - Allocation, workqueues, timers, kthreads, waitqueues, and RCU
     - C group, per-CPU, and trigger allocation, delayed work, timers,
       kthread creation and stop, event waits, RCU publication, and callback
       recovery
     - Retained primitives preserve ownership, callback ABI, worker
       publication, timer cancellation, and deferred release. Rust owns
       allocation rollback, linking, counts, compensation, and stop order.
     - Trigger lifecycle, worker creation, destruction, concurrent workers,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, and final startup.
   * - User parsing, formatting, diagnostics, fallback, helpers, and KUnit
       isolation
     - C trigger parsing, seq output, warning and printk helpers, 174 narrow
       helpers, complete fallback bodies, and the KUnit harness
     - Retained operations preserve user ABI, formatting, diagnostics,
       complete fallback and C-only paths, and test isolation. Rust owns
       trigger plans, event decisions, and all production entry results.
     - Eight builds, strict frames, object and export audits, six module
       probes, focused and adjacent tests, fallback and C-only tests, and
       seven negative gate checks.

Risk: A task-state defect can use the wrong on-CPU mask, double count a
shared group, publish a switch half way, or omit a parent. A sampling defect
can read an incoherent CPU snapshot, choose the wrong aggregation weight, or
avoid rescheduling an active group. An average defect can lose missed
decays, clamp the wrong integer width, or publish the next update early. A
trigger defect can admit an invalid window, fire inside the rate limit,
forget an event wait, leak a worker, or free a trigger before RCU readers
finish. A cgroup defect can publish a group before initialization, move a
task without removing its old accounting, or free per-CPU storage while
teardown still uses it.

Review conditions
-----------------

* Reopen this package if any of the 15 entries gains a public C tail-call
  adapter, loses direct Rust ownership, or changes its export class.
* Reopen this package if the active helper set, KUnit control set, fallback
  behavior, or C-only implementation differs from the recorded 174 helpers
  and 14 focused Rust controls.
* Reopen this package if focused, adjacent, fallback, KASAN Native, KCSAN,
  PREEMPT_RT lockdep, external-module ABI, or disassembly evidence changes.

Exit condition: Remove a row when Rust can own the named layout, lock,
seqcount, query, allocation, timer, workqueue, kthread, waitqueue, RCU
section, callback, parsing step, or diagnostic without an opaque projection
or unguarded shared access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all 15 entries, the two memstall entries preserve
GPL exports, the other 13 remain unexported, the 174 active helpers and
documented KUnit isolation form the complete new C boundary, Fallback,
non-direct KASAN, and C-only keep complete implementations, and the symbol,
disassembly, ABI, focused, adjacent, diagnostic, documentation, lint, and
startup gates pass.
