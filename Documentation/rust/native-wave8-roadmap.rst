.. SPDX-License-Identifier: GPL-2.0

Native Rust Wave 8 resource and core expansion
==============================================

Scope
-----

Wave 8 continues the direct native Rust transition into resource-framework,
locking, timer, interrupt, scheduler, memory, process, filesystem, networking,
block, and peripheral state that remains outside the completed Wave 1--7
closures. The completed Wave 1--7 packages and stage gates remain frozen.

The program contains 12 stages, 72 mandatory packages, 12 integrated stage
gates, and ten optional packages. Each stage has six mandatory packages and a
planned budget of about 20 hours. The full program has a planning ceiling of
about 240 hours; elapsed time does not replace any completion condition.

Execution contract
------------------

Before code changes, every candidate receives a production-entry,
call-relationship, symbol-ownership, retained-boundary, fallback, build,
test-selector, and external-module ABI audit. The package name becomes final
only when that audit proves a qualified direct Rust production boundary. A
candidate without such a boundary is replaced with recorded evidence while
preserving the six-package stage count.

Rust directly defines every selected production entry and owns its state
machine, lifecycle, error recovery, concurrency and publication ordering, and
final release. C retains only named layouts, architecture primitives, locks
and RCU, allocators, page-table or TLB operations, user-copy operations,
callback ABIs, hardware boundaries, low-level primitives, and complete
fallback implementations.

Each package retains a complete C fallback and an independently buildable
C-only implementation. A public C entry may not tail-call Rust as a substitute
for direct ownership. Focused KUnit covers normal lifecycle, injected
failures, rollback recovery, SMP1, four-worker SMP4 concurrency, symbol
ownership, and adjacent regression behavior.

Each package passes Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production ``LLVM=1 W=1`` builds. Each uses an
independent ``rs-core/wave8-PACKAGE`` branch and one signed-off commit, then
atomically publishes the package branch, ``master``, and ``rs`` without a
force push.

Package documents, the coverage ledger, this roadmap, the retained-boundary
inventory, the Sphinx index, and MAINTAINERS are updated in the package
commit. A stage gate uses a separate signed-off commit after all six packages
in the stage pass their build, focused, adjacent, symbol, ABI, frame,
disassembly, and lint gates.

Stage A: driver resource frameworks
-----------------------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``dmabuf-buffer-lifecycle-state``
     - Direct DMA-buf creation, publication, reference, iteration, and release
     - Complete
   * - ``clock-notifier-state``
     - Common-clock rate-change notifier registration, dispatch, and release
     - Complete
   * - ``reset-control-state``
     - Reset-controller acquisition, assertion, deassertion, and release
     - Complete
   * - ``gpio-descriptor-state``
     - GPIO descriptor lookup, request, use, and release lifecycle
     - Complete
   * - ``regulator-handle-state``
     - Regulator consumer-handle acquisition, rollback, managed lifetime, and release
     - Complete
   * - ``phy-provider-registry-state``
     - Generic-PHY provider publication, lookup, managed lifetime, and release
     - Complete

The Stage A1 direct-entry and retained-boundary audit accepted the DMA-buf
buffer lifecycle boundary. The Stage A2 audit rejected the composite
``clock-provider-state`` candidate because it combines the private common-clock
core, parent tree, runtime PM, OF lookup, and recursive prepare/enable state
without a closed Rust ownership domain. It accepted the replacement
``clock-notifier-state`` boundary, which owns notifier association, SRCU
publication, dispatch, device-managed lifetime, accounting, rollback, and
final release. The Stage A3 audit accepted the consumer reset-control handle
domain, including shared/exclusive acquisition, provider detachment, bulk and
array rollback, and device-managed release, while retaining provider
registration, firmware lookup, discovery, and auxiliary reset-GPIO lifetime in
C. The Stage A4 audit accepted the consumer GPIO descriptor acquisition,
configuration, array, hog, device-managed, and final-release boundary. It
retains provider registration, firmware and platform lookup,
post-acquisition operations, user interfaces, callbacks, SRCU/RCU, allocation,
and complete fallback/C-only behavior in C. The Stage A5 audit rejected the
fixed ``regulator-lifecycle-state`` candidate because its provider
registration, lookup, consumer handles, hardware operations, notifiers, and
power state do not form one closed ownership domain. It accepted the
replacement ``regulator-handle-state`` boundary, which owns lookup-to-handle
construction, provider references, consumer-list and exclusive publication,
bulk rollback, managed publication, and final release while retaining those
independent provider, hardware, lookup, and operational state machines in C.
The Stage A6 audit rejected the composite ``phy-provider-state`` candidate
because PHY device creation, hardware callbacks, runtime PM, regulators,
consumer references, software lookup, provider registration, and OF
translation do not form one closed ownership domain. It accepted the
replacement ``phy-provider-registry-state`` boundary, which owns provider
objects, ancestry validation, global-list publication and lookup,
device-managed lifetime, rollback, and final provider release while retaining
those independent PHY state machines in C.

The integrated Stage A gate is recorded in :doc:`native-wave8-stage-a`.

The Stage B1 audit rejected the fixed ``raw-spinlock-entry-state`` candidate.
The ``_raw_spin_*`` entry set changes between out-of-line, inline, and debug
configurations, while the authoritative lock words, ownership diagnostics,
lockdep context, and paravirtual lock algorithms remain architecture-specific
C state. The audit accepted the replacement ``qspinlock-slowpath-state``
boundary, which owns pending ownership, MCS node selection, queue publication
and handoff, node-exhaustion recovery, and cleanup while retaining atomic,
per-CPU, architecture, tracing, and paravirtual boundaries in C.

The Stage B2 audit accepted ``osq-wait-queue-state`` as the closed
optimistic-spin queue protocol formed by ``osq_lock()`` and ``osq_unlock()``.
The package owns private node initialization, tail exchange and publication,
predecessor linking, local wait outcomes, cancellation and tail recovery,
successor stabilization, final handoff, and release. Queue and node layouts,
shared per-CPU storage, mixed-architecture atomics and ordering, scheduler
and virtual-CPU predicates, inline helpers, mutex/rwsem ownership policies,
unexported visibility, and complete fallback remain in C.

The Stage B3 audit rejected the fixed ``rtmutex-proxy-state`` candidate because
the proxy-lock operations delegate enqueue, PI chain propagation, blocking,
dequeueing, deboost, and rollback decisions to complete shared C state
machines. It accepted the replacement ``rtmutex-pi-chain-state`` boundary,
which owns the complete ``rt_mutex_adjust_prio_chain()`` transition,
including reverse-lock retry, chain stability, requeue and priority
publication, deadlock detection, task-reference transfer, and terminal
rollback. Shared layouts, raw locks, intrusive rb-tree operations, scheduler
wake delivery, diagnostics, and complete fallback remain in C.

The Stage B4 audit accepted ``mutex-slowpath-state`` as the closed non-RT
mutex contention and slow-unlock protocol formed by
``rust_mutex_lock_slow()`` and ``rust_mutex_unlock_slow()``. Rust owns
optimistic owner waiting, wait-list publication and removal, blocked-on and
task-state ordering, signal and wound/wait cancellation, retry, proxy donor,
direct handoff, wake delivery, and final task-reference release. Shared
mutex, waiter, owner, waiter-list, and wake-queue layouts, raw locks and IRQ
state, scheduler and blocked-on primitives, wound/wait insertion policy,
tracing, diagnostics, and the complete fallback remain in C. Both the
production Kconfig symbol and its KUnit symbol disable under PREEMPT_RT, so
the RT build retains the established real-time mutex implementation.

The Stage B5 audit accepted ``rwsem-wake-state`` as the closed non-RT
read-write-semaphore contention, waiting, and wake protocol formed by
``rust_rwsem_down_read_slowpath()``, ``rust_rwsem_down_write_slowpath()``,
``rust_rwsem_wake()``, and ``rust_rwsem_downgrade_wake()``. Rust owns reader
stealing, waiter publication and removal, optimistic writer spinning, reader
batching, writer handoff, timeout and RT policy, signal cancellation,
task-reference transfer, wake delivery, failure rollback, and final state
restoration. Shared rwsem, waiter, owner, task, and wake-queue layouts;
raw-lock and atomic primitives; scheduler and diagnostic effects; frozen
Wave 7 rwsem transitions; frozen Wave 8 OSQ entries; and the complete C
fallback remain in C. Both production and KUnit options disable under
PREEMPT_RT, preserving the independent rwbase/rtmutex representation.

The Stage B6 audit rejected the fixed ``wake-affinity-state`` candidate
because its subject entries are already direct Rust definitions frozen by
Wave 7. It accepted the replacement ``wake-nohz-cpu-state`` boundary, whose
single production entry is ``wake_up_nohz_cpu()`` on the live timer-wheel
idle-publication edge. Rust owns offline suppression, full-NOHZ local and
remote selection, stopped-tick continuation, ordinary idle-task publication,
the single atomic reschedule-and-polling result, IPI versus no-IPI trace
selection, and terminal ordering. CPU masks, runqueue and task layouts,
thread flags, full-NOHZ IRQ work, architecture IPI delivery, tracepoints, and
the complete C fallback remain in C. Unlike B4 and B5, the package applies to
PREEMPT_RT and is verified with lockdep.

The integrated Stage B gate is recorded in :doc:`native-wave8-stage-b`.

Stage B: locks, waits, and wakeups
----------------------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``qspinlock-slowpath-state``
     - Native queued spinlock pending ownership, MCS queueing, handoff, and recovery
     - Complete
   * - ``osq-wait-queue-state``
     - Optimistic-spin queue insertion, cancellation, handoff, and unlock
     - Complete
   * - ``rtmutex-pi-chain-state``
     - Shared RT-mutex priority-inheritance chain walk, requeue, and rollback
     - Complete
   * - ``mutex-slowpath-state``
     - Mutex contention, optimistic wait, wakeup, and handoff state
     - Complete
   * - ``rwsem-wake-state``
     - Reader-writer semaphore contention, wake policy, and handoff state
     - Complete
   * - ``wake-nohz-cpu-state``
     - Offline suppression, full-NOHZ selection, idle publication, and wake action
     - Complete

Stage C: time, timers, and clocks
---------------------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``posix-clock-state``
     - POSIX dynamic-clock registration, lookup, destruction, and ABI state
     - Complete
   * - ``hrtimer-schedule-state``
     - Frozen Wave 5/7 hrtimer state; rejected before code changes
     - Rejected
   * - ``tick-device-state``
     - Tick-device programming, periodic and one-shot transition, and shutdown
     - Complete
   * - ``ntp-frequency-state``
     - NTP frequency, phase, leap, and offset adjustment application state
     - Complete
   * - ``time-namespace-state``
     - Time-namespace lifetime and monotonic offset visibility state
     - Complete
   * - ``clocksource-suspend-state``
     - Non-stop clocksource selection, timing snapshot, and suspend/resume order
     - Complete
   * - ``timecounter-state``
     - Cycle-counter initialization, wrapped reads, conversion, and state publication
     - Complete
   * - ``timer-wheel-enqueue-state``
     - Frozen Wave 7 timer-wheel state; rejected before code changes
     - Rejected

The Stage C1 pre-change audit rejected the fixed
``timer-wheel-enqueue-state`` candidate because frozen Wave 7
``rust/kernel/timer_wheel.rs`` already directly defines 19 production entries
covering enqueue, update, cancellation, migration, expiration, pending
observation, stack lifetime, and rounding. Wave 5 completed that accepted
boundary, so a new package could only duplicate or reopen frozen work. The
audit accepted ``posix-clock-state`` as the qualified replacement. It owns the
closed registration, zombie, open-context, device-reference, file-operation,
descriptor, access-validation, rollback, and release state in
``kernel/time/posix-clock.c``. The rejected candidate's later table slot is
retained as an explicit open replacement space so Stage C still describes six
mandatory positions; that slot must be filled by a separately audited package
before the Stage C gate.

The Stage C2 pre-change audit rejected the fixed
``hrtimer-schedule-state`` candidate because frozen Wave 5 and Wave 7
``rust/kernel/hrtimer_core.rs`` already directly defines the complete
schedule, cancellation, expiry, callback, interrupt, rearm, queue,
next-event, migration, and sleeper state. A new package would duplicate or
reopen that accepted boundary. The audit accepted ``tick-device-state`` as
the remaining direct C tick-device state in ``kernel/time/tick-common.c``
and ``kernel/time/tick-oneshot.c``. Rust now defines all 22 selected entries
and owns replacement selection, module-reference rollback, periodic and
one-shot transitions, programming retry, suspend and resume, freeze
decisions, timekeeping handoff, and shutdown. C retains layouts, per-CPU
lookup, raw locks and seqcounts, CPU masks, IRQ affinity, clock-event field
projections, timekeeping and scheduler bridges, diagnostics, GPL export
metadata, and complete fallback and C-only behavior. The package adds 58
narrow helpers while leaving frozen clock-event, tick-broadcast, hrtimer, and
CPU-hotplug boundaries unchanged.

The Stage C3 pre-change audit accepted ``ntp-frequency-state`` as the
remaining non-PPS NTP core in ``kernel/time/ntp.c``. Rust now directly defines
all 12 selected entries and owns frequency and phase calculations, offset and
``adjtime()`` draining, leap and error state, timex mode application and
response publication, RTC synchronization ordering and retry, boot
initialization, and permanent tick-adjustment rollback. C retains the shared
layouts and storage, NTP and real-time reads, hrtimer and workqueue
primitives, persistent-clock and RTC hardware boundaries, audit and parser
helpers, diagnostics, reviewed unowned status observation, and complete
Fallback, C-only, and ``CONFIG_NTP_PPS`` implementations. The package adds 21
narrow helpers and leaves frozen timekeeping, hrtimer, tick-device, and PPS
state unchanged. Its 12 entries are unexported; the separate PPS fallback
retains the original ordinary ``hardpps()`` export.

The Stage C4 pre-change audit accepted ``time-namespace-state`` as the closed
namespace lifetime and offset state in ``kernel/time/namespace.c``. Rust now
directly defines all 12 entries and owns conversion, sharing, complete clone
rollback, final release, fork and installation publication, proc callbacks,
offset validation and update, freeze policy, and owner lookup. C retains the
randomized layouts, allocator and namespace-tree state, task/nsproxy and
offset locks, reference and ucount accounting, VDSO handoff, clock reads,
capability predicates, display and error-pointer ABI, GPL-only export metadata,
and complete Fallback and C-only implementations. The package adds 45 narrow
helpers while leaving frozen timekeeping, tick, hrtimer, scheduler, and
namespace lifecycles unchanged.

The Stage C5 pre-change audit rejected ``alarmtimer-state`` as already frozen
Wave 6 work and accepted ``clocksource-suspend-state`` as the first qualified
Stage C replacement. Rust directly defines seven entries and owns suspend
source selection, rating and fallback decisions, timing snapshot publication,
enable and disable decisions, cycle acceptance, callback order, and watchdog
resume handoff. C retains the clocksource layout and list, selected-state
pointers, callback and cycle-conversion ABI, diagnostics, registration mutex,
non-lockless phase rules, and complete Fallback and C-only implementations.
The package adds 23 narrow helpers while leaving frozen clocksource-watchdog,
clock-event, tick-device, timekeeping, NTP, and namespace state unchanged.
The package is complete.

The Stage C6 pre-change audit accepted ``timecounter-state`` as the closed
initialization and read-publication state in ``kernel/time/timecounter.c``.
Rust directly defines initialization, the internal cycle-read transaction, and
the public nanosecond reader. It owns callback order, wrapped cycle-delta
calculation, mask selection, fractional carry, state publication, nanosecond
accumulation, and test-only failure rollback. C retains the public
cyclecounter and timecounter layouts, callback ABI, field projections, inline
conversion and adjustment APIs, GPL-only export metadata, and complete
Fallback and C-only implementations. The package adds 14 narrow helpers while
leaving frozen clocksource, timekeeping, tick-device, clock-event, NTP, and
namespace state unchanged.

The integrated Stage C gate is recorded in :doc:`native-wave8-stage-c`.

Stage D: IRQ, softirq, and deferred execution
---------------------------------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``softirq-action-state``
     - Softirq registration, raise, action selection, and completion state
     - Complete
   * - ``irq-descriptor-ref-state``
     - Sparse IRQ-descriptor reference, RCU handoff, and kobject final release
     - Complete
   * - ``irq-chip-transition-state``
     - IRQ activation, startup, mask, disable, shutdown, and per-CPU transitions
     - Complete
   * - ``irq-enable-disable-state``
     - Nested disable depth, balanced enable, warnings, synchronization, and NMI aliases
     - Complete
   * - ``irq-move-completion-state``
     - IRQ move-pending cleanup, hierarchy completion, and mask-move-unmask state
     - Complete
   * - ``rcu-work-state``
     - RCU grace-period admission, callback handoff, flushing, and release state
     - Complete

The Stage D1 pre-change audit accepted ``softirq-action-state`` as the closed
non-RT generic softirq action-state boundary. Rust directly defines all 15
registration, pending raise, bounded dispatch, architecture entry, forced
timer, and daemon entries and owns publication, callback ordering, bounded
restart, context restoration, failure rollback, and final cleanup. C retains
the action and per-CPU storage layouts, interrupt and context primitives,
callback ABI, accounting and tracepoints, architecture stack switching,
hotplug and daemon registration, complete Fallback, C-only, and PREEMPT_RT
implementations. The package adds 47 narrow helpers while leaving frozen
tasklet, IRQ-work, hrtimer, timerqueue, RCU, and other Stage D candidates
unchanged. The package is complete.

The Stage D2 pre-change audit rejected the fixed ``irq-descriptor-state``
candidate because sparse and dense storage, allocation and maple-tree
management, mask and per-CPU allocation, proc/sysfs/debugfs integration,
statistics, dispatch, locks, and unrelated handlers do not form one closed
reference or lifecycle domain. It accepted ``irq-descriptor-ref-state`` as the
replacement. Rust directly defines all six initial-reference, get, put, RCU
schedule, delayed kobject, and terminal-release entries and owns final-release
selection, callback ordering, fault rollback, and cleanup order. C retains
the sparse descriptor, RCU, kobject, and ``rcuref`` layouts and narrowing
allocator and callback primitives, along with the complete sparse Fallback
and C-only implementations and the independent dense path. The package adds
ten narrow helpers while leaving allocation, lookup, statistics, procfs,
sysfs, debugfs, handler dispatch, and adjacent IRQ state unchanged. The
package is complete.

The Stage D3 pre-change audit rejected the fixed ``irq-chip-driver-state``
candidate. ``kernel/irq/chip.c`` combines descriptor field writes, handler
installation, activation and enable/disable transitions, flow-handler
dispatch, hierarchical parent delegation, PM references, and occupied CPU
hotplug sweeps in one file. Those groups have different callers, locks,
lifetimes, and final-release models, so combining them would absorb unrelated
dispatch and parent ABIs or leave partial C transition adapters. The audit
accepted ``irq-chip-transition-state`` as the closed replacement. Rust
directly defines thirteen activation, startup, managed-startup, mask,
mask-ack, unmask, threaded-unmask, disable, shutdown, deactivation, and
per-CPU entries. Rust owns state publication, callback selection and order,
disable depth, managed activation, resend order, warning decisions, rollback,
and per-CPU bit publication. C retains the descriptor, IRQ-data, chip, mask,
lock, callback, warning, and frozen domain/affinity/resend boundaries,
complete Fallback and C-only implementations, and all 21 narrow helpers.
The package is complete.

The Stage D4 pre-change audit rejected the fixed ``irq-manage-state``
candidate. ``kernel/irq/manage.c`` mixes observation-only synchronization,
frozen Wave 7 affinity and threaded-action lifecycles, request/action/trigger
wake and teardown storage, and the isolated nested disable/enable protocol.
Those families have different callers, locks, lifetimes, and release models,
so one package would reopen frozen work or retain partial C adapters. The
audit accepted ``irq-enable-disable-state`` as the closed replacement. Rust
directly defines eight public, internal, synchronization-path, and NMI entries
and owns depth publication, balanced-enable selection, warning decisions,
``IRQ_NOPROBE`` publication, synchronization order, rollback, and final
publication. C retains descriptor state and lock layouts, state projections,
retained synchronization and diagnostics, frozen D3 chip transitions, export
metadata, complete Fallback and C-only implementations, and 15 narrow
helpers. The package is complete.

The Stage D5 pre-change audit rejected the fixed ``irq-pending-state``
candidate because it crossed frozen Wave 7 ``irq-resend`` pending and replay
state, frozen Wave 7 ``irq-affinity-state`` pending-move creation, and the x86
APIC vector completion state with its target CPU and vector storage, timers,
remote-IRR acknowledgment, and architecture callbacks. The audit accepted
``irq-move-completion-state`` as the closed completion protocol after those
pending producers. Rust directly defines five unexported entries for dying-CPU
cleanup, hierarchy force completion, masked completion, active mask-move-unmask
completion, and deferred-move capability. Rust owns pending comparison,
target-mask selection, callback order, ``-EBUSY`` retry, rollback, and final
publication. C retains descriptor, IRQ-data, chip, pending-mask, hierarchy,
callback, lock, cpumask, and diagnostics boundaries, frozen affinity
programming, and complete Fallback and C-only implementations in addition to
21 narrow helpers. The package is complete.

The Stage D6 pre-change audit rejected the fixed ``delayed-work-state``
candidate because delayed-work expiry, ordinary work cancellation, disabling,
synchronous draining, and re-enable operations share the governing
``work_struct`` state word and workqueue execution core. Migrating only the
delayed-work alias would leave those C state machines in place, while
expanding the package would absorb the general workqueue lifecycle. The audit
accepted ``rcu-work-state`` as the closed handoff between the RCU grace-period
subsystem and the frozen workqueue and RCU callback layers. Rust directly
defines the RCU transfer callback and ordinary ``queue_rcu_work()`` and
``flush_rcu_work()`` entries. Rust owns PENDING admission, duplicate and
disabled-inner-work rejection, target and callback publication order,
post-grace workqueue ordering, pending/idle flush selection, three injected
failure points, rollback, and final publication. C retains work, RCU, and
workqueue layouts; atomic and IRQ primitives; callback and barrier ABIs;
frozen workqueue queue and flush implementations; lifetime and diagnostic
boundaries; export metadata; and complete Fallback and C-only implementations
in addition to 15 narrow helpers and four test controls. The package is
complete.

The :doc:`Stage D integrated gate <native-wave8-stage-d>` passed with 46
SMP1/SMP4 starts, 332 selected cases, 309 effective passes, 23 expected SMP1
concurrency skips, and no failure or retry. It records the six package
commits, 50 direct production entries, 129 retained helpers, 49 Native test
controls, export classes, complete fallback and C-only paths, external-module
ABI, static ownership, diagnostics, and startup evidence. D1 remains
intentionally disabled under PREEMPT_RT and retains its complete real-time C
implementation.

Stage E: remaining scheduler state
----------------------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``sched-autogroup-state``
     - Scheduler autogroup creation, lookup, ownership, and destruction
     - Complete
   * - ``sched-priority-change-state``
     - Task nice, load-weight, and temporary scheduling-class change state
     - Complete
   * - ``sched-affinity-change-state``
     - CPU-affinity mask publication, pending request, completion, and rollback state
     - Complete
   * - ``sched-proxy-exec-state``
     - Mutex blocked-on owner walk, idle publication, deactivation, and migration state
     - Complete
   * - ``sched-wait-statistics-state``
     - Wait, sleep, block, and I/O-wait scheduler statistics update state
     - Complete
   * - ``sched-rt-sysctl-state``
     - Scheduler RT period/runtime and RR timeslice sysctl callback state
     - Complete

The Stage E1 pre-change audit accepted ``sched-autogroup-state`` as a closed
autogroup lifetime boundary. Rust directly defines initialization and final
free, task eligibility and selection, creation and signal attachment,
detachment, whole-thread movement, fork and exit reference transfer, the boot
switch, nice update and rollback, proc display, and path formatting. C retains
the shared layouts, reference and rwsem primitives, signal and scheduler
locks, frozen task-group operations, policy and security checks, proc and
formatting interfaces, RCU free, export metadata, and the complete Fallback
and C-only state machines in addition to 54 narrow helpers and five Native
controls. The two public creation and detachment entries retain ordinary
exports; the other eleven entries remain private. The package is complete.

Enabling the existing exit, signal, and scheduler adjacent suites exposed a
SMP1 task-exit KUnit observation race: ``kthread_stop_put()`` can return
before the final exit counter publishes. Two separate support commits make the
test wait for that final counter and guard the wait in inverse builds; they do
not change the frozen task-exit state machine.

The Stage E2 pre-change audit rejected the fixed ``sched-priority-state``
candidate because its proposed ``__sched_setscheduler()`` boundary combines
independent DL and RT bandwidth, cpuset, scheduler extension, security,
utilization clamp, priority inheritance, balance callbacks, and policy
wrappers. The accepted replacement ``sched-priority-change-state`` owns the
complete temporary change used by ``set_user_nice()`` through four direct
production entries: the ordinary nice update, load-weight selection and
publication, and matched class-change begin and end. C retains the scheduler
layouts, task runqueue lock, clock update, weight tables and scaling,
scheduling-class callback ABI, frozen queue operations, export metadata, and
complete Fallback and C-only implementations in addition to 39 narrow helpers
and five Native controls. ``set_user_nice`` keeps its ordinary export class;
the other three entries, all helpers, and all controls remain unexported. The
shared Rust lock storage uses a C-defined layout whose size and offsets are
statically checked against private scheduler ``rq_flags``. The package is
complete.

The Stage E3 pre-change audit rejected the fixed ``sched-affinity-state``
candidate because it combines the syscall and user-copy transaction,
security and cpuset policy, force and relax hotplug paths, the affinity
producer, and the already frozen Wave 7 task-migration consumer. The
accepted replacement ``sched-affinity-change-state`` owns the closed
producer up to mask publication, destination selection, pending
installation, stop reservation, completion, failure rollback, and final
lock release. Rust directly defines four production entries while the
accepted Wave 7 ``migration_cpu_stop()`` and ``select_fallback_rq()`` remain
frozen consumers of the shared pending and migration-argument ABI. C
retains the shared layouts and static bridge checks, locks and lock
transfer, mask primitives, scheduler-class callback, pending lifetime,
stopper and direct-move primitives, diagnostics, export metadata, and complete
Fallback and C-only implementations through 35 narrow helpers and five
Native controls. ``set_cpus_allowed_ptr`` retains the GPL-only export class;
the other three entries, all helpers, and all controls remain unexported.
The package is complete.

The Stage E4 pre-change audit rejected the fixed ``sched-migration-state``
candidate because it crosses the frozen Wave 7 ``migration_cpu_stop()`` and
``select_fallback_rq()`` entries, the completed scheduler affinity producer,
the inline migration-disable state, and the Wave 7 scheduler NUMA boundary.
It accepted the replacement ``sched-proxy-exec-state`` boundary. Rust
directly defines the sole internal production entry ``find_proxy_task()`` and
owns admission, mutex blocked-on traversal, owner selection, idle
publication, donor deactivation, cross-runqueue migration order, failure
rollback, and the final scheduling result. C retains task, mutex, runqueue,
private runqueue-flags, and scheduler-class layouts; raw lock order; owner,
blocked-edge, runqueue-state, scheduler-class, queue, and migration
primitives; diagnostics; export metadata; and complete Fallback and C-only
implementations through 36 narrow helpers and seven Native controls. The
entry, all helpers, and all controls remain unexported; the accepted ordinary
``sched_proxy_exec()`` export is unchanged. The package is complete.

The Stage E5 pre-change audit rejected the fixed
``sched-statistics-state`` candidate because it mixed the wait and sleeper
update protocol with procfs collection, static-key and sysctl enablement,
``sched_info_*`` state, scheduler-class timestamp initialization, and SysRq
reset. Those state machines have independent configurations, callback ABIs,
and lifetimes. The accepted replacement ``sched-wait-statistics-state`` owns
the closed, caller-protected update protocol. Rust directly defines the
three unexported production entries and owns every sample, unsigned delta,
signed-negative clamp, strict maximum, count, sum, timestamp clear,
migration short circuit, task predicate branch, tracepoint decision,
latencytop decision, failure rollback, pointer-scoped test observation, and
final state. C retains the shared
runqueue, task, and statistics layouts; the runqueue clock; task migration
and I/O-wait observations; tracepoint callbacks; latency accounting; complete
Fallback and C-only implementations through 32 narrow helpers; and seven
Native-only controls. The three entries, all helpers, and all controls remain
unexported. ``/proc/schedstat``, static-key and sysctl switching,
``sched_info_*``, scheduler timestamp initialization, and SysRq reset remain
unchanged C-owned state. The package is complete.

The Stage E6 pre-change audit rejected the fixed ``sched-sysctl-state``
candidate because it combined independent sysctl tables, configuration
surfaces, registration lifetimes, and completed scheduler state machines
across autogroup, CFS bandwidth, NUMA balancing, energy-aware scheduling,
uClamp, scheduler statistics, and scheduler-class files. The accepted
replacement ``sched-rt-sysctl-state`` owns the two callbacks referenced by the
existing scheduler RT/RR sysctl table. Rust directly defines
``sched_rt_handler()`` and ``sched_rr_handler()`` and owns proc-result
interpretation, RT lock ordering, RT and deadline validation order, both-field
rollback, deadline distribution, RR conversion and default reset,
publication order, inverse lock release, and domain-rebuild ordering. C
retains the table and proc callback ABI, persisted fields and locks, integer
conversion, RT constraints validation, frozen deadline consumers,
scheduler-domain rebuild, conversion primitives, diagnostics, export
metadata, complete Fallback and C-only implementations, 18 narrow helpers,
four test bridge controls, and seven Native controls. Both callbacks, all
helpers, and all controls remain unexported. The other scheduler sysctl tables
remain unchanged C-owned state. The package is complete.

The Stage E integration exposed a precondition shared by RT group scheduling
and autogroup: while the root task group held its default 100% RT budget, the
validation case could not write a 500000-microsecond global runtime. The E6 C
fallback and an E1 C-autogroup control reproduced the same ``-EINVAL``, while
the independent ``SCHED_AUTOGROUP=n`` matrix passed. The Stage E gate commit
therefore adjusts only the E6 focused test fixture to prepare and restore the
root task-group budget when RT group scheduling is active. Production
callbacks, helpers, fallback bodies, and export classes are unchanged.

The integrated Stage E gate is recorded in :doc:`native-wave8-stage-e`.

Stage F: memory mappings, pages, and caches
-------------------------------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``anon-vma-state``
     - Anonymous-VMA construction, linking, cloning, and destruction state
     - Complete
   * - ``rmap-state``
     - Reverse-map insertion, removal, traversal, and release state
     - Pending
   * - ``migrate-page-state``
     - Page migration preparation, copying, publication, and rollback state
     - Pending
   * - ``shmem-lifecycle-state``
     - Shared-memory-file creation, lookup, truncation, and destruction state
     - Pending
   * - ``mmap-lock-state``
     - Multi-range mmap-lock tracking, release, and diagnostic state
     - Pending
   * - ``swap-cluster-state``
     - Swap-cluster allocation, lookup, draining, and release state
     - Pending

The Stage F1 audit accepted ``anon-vma-state`` as the closed anonymous-VMA
construction, reuse, linking, clone, fork, rollback, and destruction boundary.
Rust directly defines ``find_mergeable_anon_vma()``,
``__anon_vma_prepare()``, ``anon_vma_clone()``, ``anon_vma_fork()``, and
``unlink_anon_vmas()``. It owns neighbour preference and reuse, publication,
reverse tree insertion, root pin and count transitions, partial cleanup, and
two-phase unlink while C retains the shared VMA/anon_vma layouts, slab and RCU
lifetime, locks, map queries, compatibility predicates, interval tree,
diagnostics, the RCU-safe free primitive, the shared release path for unrelated
callers, and the complete Fallback and C-only paths in addition to 46 narrow
helpers and six Native controls. The selected entries own the final-root
release decision. The five entries remain unexported. The package is complete;
the integrated Stage F gate remains pending on the other five Stage F
packages.

Stage G: processes, signals, and tasks
--------------------------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``ptrace-access-state``
     - Ptrace attachment, access checking, request dispatch, and release state
     - Pending
   * - ``exit-reaping-state``
     - Task exit, child notification, reparenting, reaping, and release state
     - Pending
   * - ``process-group-state``
     - Process-group creation, membership, lookup, and teardown state
     - Pending
   * - ``session-state``
     - Session creation, terminal association, lookup, and teardown state
     - Pending
   * - ``cred-reference-state``
     - Credential preparation, commit, reference transfer, and release state
     - Pending
   * - ``signal-altstack-state``
     - Alternate-signal-stack selection, validation, consumption, and release
     - Pending

Stage H: VFS and filesystems
----------------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``exportfs-state``
     - Filesystem export-handle encoding, decoding, lookup, and release state
     - Pending
   * - ``mount-namespace-state``
     - Mount-namespace propagation, cloning, lookup, and teardown state
     - Pending
   * - ``superblock-lifecycle-state``
     - Superblock allocation, setup, activation, freezing, and destruction state
     - Pending
   * - ``aio-request-state``
     - Asynchronous-I/O request creation, completion, cancellation, and release state
     - Pending
   * - ``buffer-cache-state``
     - Buffer-head lookup, get, release, read, and invalidation state
     - Pending
   * - ``quota-account-state``
     - Quota lookup, enforcement, accounting, rollback, and release state
     - Pending

Stage I: sockets and network devices
------------------------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``socket-accept-state``
     - Listening-socket accept queue, allocation, completion, and release state
     - Pending
   * - ``socket-bind-state``
     - Socket-address validation, binding, publication, and rollback state
     - Pending
   * - ``socket-listen-state``
     - Socket-listen transition, backlog admission, and rejection state
     - Pending
   * - ``socket-sendmsg-state``
     - Socket send-message validation, iovec preparation, dispatch, and rollback
     - Pending
   * - ``socket-recvmsg-state``
     - Socket receive-message validation, wait, copy, completion, and cleanup
     - Pending
   * - ``netdev-registration-state``
     - Network-device registration, namespace publication, unregistration, and release
     - Pending

Stage J: routing, packet flow, and netfilter
--------------------------------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``fib-rule-state``
     - Routing-rule insertion, lookup, replacement, and deletion state
     - Pending
   * - ``xfrm-policy-state``
     - IPsec-policy allocation, lookup, template resolution, and release state
     - Pending
   * - ``xfrm-state-lifecycle``
     - IPsec-state allocation, insertion, lookup, destruction, and release state
     - Pending
   * - ``nf-tables-state``
     - nftables table, chain, rule, set, and transaction publication state
     - Pending
   * - ``netfilter-queue-state``
     - Netfilter queue enqueue, verdict transfer, flush, and release state
     - Pending
   * - ``qdisc-lifecycle-state``
     - Traffic-control qdisc creation, replacement, grafting, and destruction
     - Pending

Stage K: block layer
--------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``bio-allocation-state``
     - BIO allocation, vector reservation, cloning, chaining, and release state
     - Pending
   * - ``bio-map-state``
     - BIO mapping, bounce, direction, completion, and unmap state
     - Pending
   * - ``block-partition-state``
     - Partition parsing, registration, cleanup, and device association state
     - Pending
   * - ``block-plug-state``
     - Block-request plugging, flushing, list transfer, and release state
     - Pending
   * - ``blk-cgroup-state``
     - Block-cgroup policy, association, accounting, and teardown state
     - Pending
   * - ``io-poll-state``
     - Block I/O polling registration, matching, completion, and release state
     - Pending

Stage L: driver peripheral resources
------------------------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``i2c-adapter-state``
     - I2C-adapter registration, lookup, transfer dispatch, and release state
     - Pending
   * - ``spi-controller-state``
     - SPI-controller registration, device lookup, transfer, and teardown state
     - Pending
   * - ``usb-interface-state``
     - USB-interface matching, binding, unbinding, and release state
     - Pending
   * - ``pci-device-state``
     - PCI-device enabling, state transition, reset, and release state
     - Pending
   * - ``dma-engine-state``
     - DMA-engine-channel registration, lookup, preparation, and release state
     - Pending
   * - ``iommu-domain-state``
     - IOMMU-domain allocation, attachment, detachment, and release state
     - Pending

Optional packages
-----------------

Optional packages start after all 72 mandatory packages and all 12 stage gates
complete. They use the same audit, implementation, validation, branch,
commit, documentation, and atomic-push rules.
The next optional package is ``seq-file-state``.

1. ``seq-file-state``.
2. ``eventfd-state``.
3. ``signalfd-state``.
4. ``pstore-record-state``.
5. ``relay-channel-state``.
6. ``memfd-file-state``.
7. ``inotify-watch-state``.
8. ``fscrypt-key-state``.
9. ``fsverity-state``.
10. ``membarrier-state``.

Checkpoint and gate rules
-------------------------

A checkpoint is written at least every six hours with completed packages,
current build and boot evidence, failed checks, unresolved evidence gaps,
remaining risks, and the next action.

Only the 72 mandatory packages and 12 stage gates can complete the mandatory
objective. Completion requires the full Wave 8 report to run without
``--mandatory-only`` and return ``status=pass`` and ``failures=[]`` with
72/72 mandatory packages, 12/12 stage gates, and 10/10 optional packages.
All package, stage, and final-report commits must be ancestors of both
``master`` and ``rs``.

The mandatory Wave 8 objective is pending at 31/72 packages. Stages A through
E and their integrated gates are complete. All six qualified Stage C packages
are complete:
``posix-clock-state``, ``tick-device-state``, ``ntp-frequency-state``,
``time-namespace-state``, ``clocksource-suspend-state``, and
``timecounter-state``. The Stage D1 package ``softirq-action-state`` and
Stage D2 replacement ``irq-descriptor-ref-state`` and Stage D3 replacement
``irq-chip-transition-state`` and Stage D4 replacement
``irq-enable-disable-state`` and Stage D5 replacement
``irq-move-completion-state`` and Stage D6 replacement ``rcu-work-state`` are
complete. The Stage D3 fixed ``irq-chip-driver-state``, Stage D4 fixed
``irq-manage-state``, Stage D5 fixed ``irq-pending-state``, and Stage D6 fixed
``delayed-work-state``
remain rejected historical candidates. All six Stage D packages and the
integrated Stage D gate are complete. Stage E1 ``sched-autogroup-state``,
the E2 replacement ``sched-priority-change-state``, and the E3 replacement
``sched-affinity-change-state``, the E4 replacement
``sched-proxy-exec-state``, and the E5 replacement
``sched-wait-statistics-state`` are complete. The E6 fixed
``sched-sysctl-state`` candidate was rejected and the accepted replacement
``sched-rt-sysctl-state`` is complete. All six Stage E packages are complete;
the integrated Stage E gate is complete. Stage F1 ``anon-vma-state`` is
complete; the remaining five Stage F packages and the integrated Stage F gate
are pending. The optional sequence is pending. The first planned optional
package is ``dmabuf-buffer-lifecycle-state``.
