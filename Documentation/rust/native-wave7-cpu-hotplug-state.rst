.. SPDX-License-Identifier: GPL-2.0

Wave 7 native CPU hotplug state
===============================

Scope
-----

This package closes CPU online and offline admission, target selection,
BP-side and AP-side state progression, callback dispatch, multi-instance
rollback, AP handoff, installation rollback, CPU teardown, dead and starting
publication, and final online completion.
``CONFIG_RUST_CPU_HOTPLUG_STATE`` depends on ``RUST``, ``SMP``, and
``HOTPLUG_CPU``.
It selects direct Rust definitions for 18 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 18 production entries:

* ``cpuhp_next_state()``
* ``cpuhp_invoke_callback()``
* ``cpuhp_invoke_ap_callback()``
* ``cpuhp_kick_ap()``
* ``cpuhp_kick_ap_work()``
* ``cpuhp_thread_fun()``
* ``cpuhp_up_callbacks()``
* ``cpuhp_down_callbacks()``
* ``cpuhp_issue_call()``
* ``cpuhp_rollback_install()``
* ``_cpu_up()``
* ``_cpu_down()``
* ``take_cpu_down()``
* ``takedown_cpu()``
* ``cpuhp_report_idle_dead()``
* ``notify_cpu_starting()``
* ``cpuhp_online_idle()``
* ``__cpuhp_invoke_callback_range()``

All 18 entries remain unexported.
The existing ``add_cpu()`` and ``remove_cpu()`` GPL exports stay in C.
Those functions remain distinct high-level composition callers.
No helper or KUnit symbol receives a module export.

Rust ownership
--------------

Rust owns CPU and target admission, state increments and decrements,
empty-step skipping, registered failure consumption, single and
multi-instance callback selection, multi-instance cursor recovery, transition
rollback, AP wakeup and wait sequencing, AP single-callback rollback, atomic
callback interrupt handling, BP and AP transition ordering, CPU teardown
ordering, installation rollback, dead and starting publication, and final
online completion.

C retains the per-CPU state and callback-table layouts, CPU masks, hotplug
write and lockdep state, callback-table storage, AP completions, stop-machine
and sparse IRQ operations, architecture CPU-up, CPU-disable, idle, and die
interfaces, scheduler and arch SMT updates, RCU and tick reporting, lockdep
cleanup, task wakeup, tracepoints, diagnostics, and complete fallback bodies.
No public C entry forwards one of the 18 selected entries to Rust.

The per-CPU state layout moved to the shared
``include/linux/cpu-hotplug-state-rust.h`` header.
``kernel/cpu.c`` retains the per-CPU instance, callback-table structure,
state mutex, step lookup, and low-level locking helpers.
These retained definitions preserve the existing hotplug storage and callback
ABI.

State progression and callback dispatch
---------------------------------------

``cpuhp_next_state()`` advances the retained state before callback dispatch.
For bringup, Rust increments the state until it reaches the target.
For teardown, Rust selects the current state and then decrements it.
Rust skips empty steps and returns false at the target boundary.

``cpuhp_invoke_callback()`` selects the retained single or multi-instance
callback at the requested state.
Rust consumes a registered state failure through ``CPUHP_INVALID`` before
callback selection.
An empty step emits the retained warning and returns zero.
A single callback uses the retained single-callback tracepoint.
For a single instance node, Rust emits the multi-entry tracepoint and invokes
that node only.

For a full multi-instance transition, Rust scans the retained list and skips
through the stored rollback cursor.
On a callback error, Rust stores the failing node as the cursor when a cursor
was requested.
For a full range with no cursor, Rust selects the opposite callback and
invokes it for every instance completed before the failure.
If no opposite callback exists, Rust returns the original failure.
Any rollback error emits the retained warning.
Reaching the stored cursor clears it and returns success.

``cpuhp_issue_call()`` returns zero for an empty step.
Rust sends AP-bound states through the retained AP handoff and invokes other
states directly.
Rust enforces the retained teardown-failure BUG condition before it returns.

BP and AP transition control
----------------------------

Rust selects the target, clears rollback and cursor state, sets the single and
bringup modes, synchronizes the retained dying-CPU flag, and preserves the
previous state.
``cpuhp_kick_ap()`` wakes the retained AP thread through a release barrier,
waits on the retained completion, and resets to the previous state when the
AP reports an error.
Rust then wakes the AP again to execute the rollback transition.

``cpuhp_kick_ap_work()`` validates the retained hotplug lock maps, emits the
entry and exit tracepoints, and drives the already selected target.
``cpuhp_invoke_ap_callback()`` checks online state first.
For an early CPU without an AP thread, Rust invokes the callback directly.
Otherwise Rust enters single-callback mode, wakes and waits on the AP, and
performs a partial multi-instance rollback when the AP reports a cursor
failure.
Rust clears the temporary node and cursor before it returns.

``cpuhp_thread_fun()`` checks ``should_run`` with the retained warning and
barrier, acquires the AP lockdep and hotplug callback locks, and selects either
the single callback state or the next transition state.
Rust disables local interrupts around retained atomic-state callbacks and
reports a forbidden failure.
Rust publishes the callback result, stops further AP work on failure, records
a rollback failure, releases both locks, and completes the retained AP waiter
when no further state remains.

``_cpu_up()`` acquires the retained CPU write lock, rejects a non-present CPU,
prepares a completely offline idle context, records the frozen-task mode,
selects the target, and synchronizes dying state.
When the current state is already in AP range, Rust first drives the retained
AP thread.
Rust then runs BP startup callbacks up to the bringup boundary, releases the
write lock, and updates architecture SMT state.
``cpuhp_up_callbacks()`` records the previous state, invokes the startup range,
reports a failure, resets the target and direction, and invokes the opposite
range when rollback is permitted.

``_cpu_down()`` rejects the last online CPU and a non-present CPU before it
acquires the write lock.
It rejects a target that would leave no housekeeping CPU, records the
frozen-task mode, and selects the requested target.
Rust clamps the AP target to the teardown boundary, drives the AP thread, and
then restores the requested target after the AP reaches that boundary.
BP teardown callbacks then run to the requested target.
``cpuhp_down_callbacks()`` records the previous state, invokes the teardown
range, reports a failure, resets the target and direction, and invokes startup
callbacks only for states already consumed.

CPU teardown and state publication
----------------------------------

``take_cpu_down()`` disables the runtime CPU through the retained
architecture boundary.
Rust checks the documented teardown state, runs the non-failing teardown
range to at least the AP-offline boundary, and parks the retained stopper.

``takedown_cpu()`` parks the retained AP thread and holds the sparse IRQ lock
while stop-machine invokes the direct Rust ``take_cpu_down()`` entry.
On refusal, Rust releases the IRQ lock and unparks the AP thread for rollback.
On success, Rust confirms offline state, waits for the AP idle-dead
completion, checks the final state, releases the IRQ lock, pulls the retained
broadcast tick, invokes the architecture die operation, synchronizes BP dead
state, cleans up lockdep state, and migrates RCU callbacks.

``cpuhp_report_idle_dead()`` checks the offline state, asserts the retained
timekeeping handover, reports RCU dead state, publishes
``CPUHP_AP_IDLE_DEAD``, and delegates the completion to an online CPU through
the retained smp-call boundary.

``notify_cpu_starting()`` clamps the target to the AP-online boundary, reports
RCU starting state, records that the CPU booted once, and runs the
non-failing startup range.
``cpuhp_online_idle()`` ignores every state except
``CPUHP_AP_ONLINE_IDLE``.
For that state, Rust updates retained online synchronization, unparks the
stopper, publishes the online-idle state, and completes the retained BP
waiter.

Installation calls and rollback
-------------------------------

``cpuhp_rollback_install()`` walks present CPUs below the failed CPU through
the retained CPU mask helpers.
Rust invokes the teardown callback for the selected state on each CPU whose
retained state had already reached that state.
Rust does not change the failed CPU or later CPUs.

Composition layers above direct entries
---------------------------------------

``add_cpu()``, ``remove_cpu()``, ``cpu_up()``, ``cpu_down()``,
``cpu_down_maps_locked()``, and their callers retain high-level device,
policy, and CPU-map locking state.
They call the direct Rust entries under those retained locks.
``add_cpu()`` and ``remove_cpu()`` retain their existing GPL exports.

State registration, callback-table mutation, AP thread registration, CPU-map
update synchronization, architecture bringup, hibernation, shutdown, and
CPU-device composition remain in C.
The retained smpboot thread descriptor points to the direct Rust
``cpuhp_thread_fun()`` entry.
These functions are callers or retained composition layers rather than
replacement adapters for the 18 selected entries.

Retained C helpers and fallback
-------------------------------

The package adds 60 narrow helpers under the
``rust_helper_cpu_hotplug_state_`` prefix.
The header ``include/linux/cpu-hotplug-state-rust.h`` declares the complete
boundary.

Thirty-six shared helpers live in ``rust/helpers/cpu_hotplug_state.c``.
They cover warnings and diagnostics, barriers, task wakeup, CPU presence,
online, dying, count, housekeeping, and mask iteration, CPU write locks,
architecture SMT update, frozen-task state, idle-context preparation,
current-CPU lookup, CPU disable, stop-machine park and unpark, kthread park
and unpark, sparse IRQ lock and unlock, broadcast tick pull, architecture die,
lockdep cleanup, RCU callback migration and reporting, tick handoff checks,
one-time boot marking, stop-machine unpark, and local interrupt control.
No shared helper selects a state transition, callback identity, callback
order, rollback decision, admission decision, or completion order.

Twenty-four helpers live beside the retained hotplug state in
``kernel/cpu.c``:

* ``per_cpu_state()`` and ``this_cpu_state()`` preserve per-CPU state lookup.
* The six step helpers preserve callback metadata and list-head access.
* ``cpuhp_lock_acquire()``, ``cpuhp_lock_release()``,
  ``lockdep_cpus_acquire()``, and ``lockdep_cpus_release()`` preserve lock and
  lockdep boundaries.
* ``wait_ap_thread()``, ``complete_ap_thread()``,
  ``ap_update_sync_online()``, ``bp_sync_dead()``, and
  ``complete_idle_dead()`` preserve completion and synchronization primitives.
* The three trace helpers preserve tracepoint ABI.
* ``stop_machine_take_cpu_down()`` preserves the stop-machine call boundary.
* The three report helpers preserve debug, no-fail, and dead-callback
  diagnostics.

The 60 production helpers are absent from Fallback, non-direct KASAN, and
C-only builds.
All production helpers, the ten package test controls, and the package KUnit
symbols remain unexported through the shared Rust unexported-symbol list.

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all 18 entries.
C-only builds no Rust migration object.
The originally static C entry bodies retain explicit ``noinline`` attributes
where needed when Rust is disabled, so fallback ownership remains auditable.
``cpuhp_kick_ap()`` retains its original static body and multiple callers, and
the object audit verifies its fallback symbol in every C implementation class.
The three originally external entries retain their existing linkage.
Under a temporary C-only or Fallback KUnit configuration, the shared KUnit
harness removes only the ``static`` qualifier from seven callable entry
bodies.
The final disabled-KUnit configuration restores those qualifiers.
The existing unconditional GPL export directives for ``add_cpu()`` and
``remove_cpu()`` remain unchanged.

KUnit, failure, and isolation
-----------------------------

The package adds 14 KUnit cases in
``lib/tests/cpu_hotplug_state_kunit.c``.
The following six common cases exercise safe paths:

* Fake-state startup and teardown progression selects a non-empty state and
  advances retained state exactly once.
* No-op BP startup and teardown ranges preserve their target states.
* An empty single-step issue returns zero without invoking a callback.
* Installation rollback with no earlier present CPU performs no callback.
* ``cpuhp_online_idle()`` ignores a state other than
  ``CPUHP_AP_ONLINE_IDLE``.
* Non-present CPU up returns ``-EINVAL``.

Four additional common cases cover:

* Bringup of an already-online CPU is an idempotent no-op.
* Down admission returns ``-EBUSY`` for the last online CPU and ``-EINVAL``
  for a non-present CPU when another CPU remains online.
* Four workers concurrently repeat only the safe paths above with coordinated
  starts.
* One worker repeats those same safe paths in a deterministic loop.

The concurrent and repeat cases consume the safe-path helper routines.
They do not create additional live CPU transitions.

Four native-only cases cover direct-entry observation, the complete
18-entry by two-stage failure matrix, a real multi-instance rollback fixture,
and stage ordering.
The direct-entry case observes completed calls for eight non-destructive
paths.
The failure matrix arms entry and progress failures for every one of the 18
entries.
Each selected call must consume the failure, record rollback, record no
completion, and return before it dereferences an unused argument or changes
live state.

The multi-instance fixture links three private nodes and supplies real
startup and teardown callbacks.
The second startup fails after one completed instance, and the fixture proves
one teardown rollback.
The cursor-resume path skips the first node, invokes the second node once, and
clears the cursor at the boundary.
The stage-order case observes entry, progress, and completion for all 18
entries through the focused synthetic control path.

Rust adds ten focused KUnit controls with the prefix
``rust_cpu_hotplug_test_``.
These controls live outside the 60 production helpers and are absent from
Production, Fallback, and C-only builds.
The KUnit object is ``lib/tests/cpu_hotplug_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

The suite does not actually offline a QEMU CPU or drive a live hardware
teardown chain.
Every SMP4 boot exercises the real live bringup path through the retained
architecture and AP machinery before KUnit runs.
The focused matrix covers admission, progress, rollback, cursor recovery,
four-worker concurrency, repeat behavior, KASAN, KCSAN, PREEMPT_RT with
lockdep, and full startup.
Live teardown safety is supported by object ownership, disassembly, ABI
isolation, adjacent stop-machine and scheduler tests, diagnostic builds, and
the retained boundary review rather than by a claimed live offline KUnit case.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed the 14-case
suite at SMP1 and SMP4.
The eight starts selected 112 cases.
Every selected case passed without a failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.
Native also passed six consecutive final-source SMP4 stress starts with 84
selected cases.

Temporary Fallback, C-only, and non-direct KASAN configurations passed the 10
common cases at SMP1 and SMP4.
The six starts selected 60 cases.
Every case passed without a failure, skip, or runtime diagnostic.
The final Fallback, C-only, and non-direct KASAN configurations restore KUnit
to disabled.

An adjacent Native tree enables G6 and the kthread, cgroup, signal, PID,
task, scheduler, IRQ, stop-machine, workqueue, RCU, SRCU, percpu, cpupri, and
cpumask suites.
Fourteen SMP4 starts cover 73 unique suites and 497 unique cases across
497 case instances.
The matrix covers CPU hotplug, stop-machine, scheduler stop, scheduler NUMA
hotplug, scheduler PELT, IRQ domain, IRQ affinity, IRQ thread, workqueue
rescuer, RCU grace periods, RCU tasks, SRCU grace periods, per-CPU rwsem,
kthread lifecycle, CPU priority and mask state, cgroup, signal, PID, and task
state.
Every selected case passed without a failure, skip, or runtime diagnostic.

Build, object, and export evidence
----------------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
The selected final build logs report no compiler warning or error.
The final images are Native ``#31``, Fallback ``#23``, C-only ``#22``,
KASAN ``#19``, KASAN Native ``#21``, KCSAN ``#22``, PREEMPT_RT ``#20``, and
Production ``#17``.
Each image runs at SMP1 and SMP4 without KUnit auto-run.
Every one of the 16 starts reaches only the expected missing-root-filesystem
panic.
No command line contains ``kunit.autorun`` in those startup checks.
No start reports an unexpected ``BUG``, warning, KASAN report, KCSAN report,
RCU stall, or lock-dependency complaint.
KCSAN startup uses ``nohz=off``.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all 18 entries.
Their C objects define none of the entries and retain exactly 60 helpers.
Typical Native and Production builds place 24 helpers in
``kernel/cpu.o`` and 36 in ``rust/helpers/helpers.o``.
Fallback, non-direct KASAN, and C-only C objects retain all 18 complete
implementations and define no package helpers.
C-only has no Rust migration object and retains all 18 complete
implementations with no package helpers.
The ten Rust KUnit controls and the KUnit object occur only in Native, KASAN
Native, KCSAN, and PREEMPT_RT.

KASAN full image links use the 4096-byte compatibility override only because
an unrelated existing ``vfs_coredump()`` frame exceeds the default
2048-byte limit.
Both final KASAN images use incremental clean ``W=1`` build logs.
KASAN fallback and KASAN Native separately rebuild all six package objects
under the normal 2048-byte limit.
Every one of the six rebuilt objects matches its saved final image object
byte for byte.

The eight final ``vmlinux.symvers`` and ``Module.symvers`` sets contain none
of the 18 entries, 60 helpers, or ten KUnit controls.
They retain the existing GPL exports for ``add_cpu()`` and ``remove_cpu()``.
Six external-module probes run in each of Native, Fallback, and Production.
The GPL public probe resolves both GPL exports.
The proprietary public probe is rejected because both symbols are GPL-only.
Both licenses receive undefined-symbol errors for all 18 unexported entries
and for the representative synchronization helper probe.
Modpost reports 10 of the 18 unresolved entries and suppresses eight because
the warning limit is reached.
The probe objects contain all 18 unresolved package symbols.

Final disassembly contains one non-empty body for each entry in every
configuration class.
The instruction totals are:

* Native Rust: 1198 instructions.
* Fallback C: 1278 instructions.
* C-only C: 1290 instructions.
* KASAN C: 3747 instructions.
* KASAN Native Rust: 1825 instructions.
* KCSAN Rust: 1101 instructions.
* PREEMPT_RT Rust: 1101 instructions.
* Production Rust: 686 instructions.

Static validation evidence
--------------------------

Rustfmt passes the final Rust source.
Changed-hunk ``clang-format`` and direct checks on the new C header, helper,
and KUnit source pass.
``git diff --check`` passes on the complete patch.
Native focused Clippy, complete Production Clippy, complete Rustdoc, focused
Sphinx, strict full-patch checkpatch, commit checkpatch, and seven negative
gate tests are recorded by the final package validation logs.

Risk: A progression defect can skip a non-empty state, use the wrong
increment or decrement order, cross the target boundary, or alter state after
an early failure. A callback defect can select the wrong single or
multi-instance callback, start from a wrong cursor, fail to roll back
completed instances, or publish the wrong tracepoint. An AP-handoff defect
can expose a stale node, cursor, bringup mode, or result, omit a completion,
run an atomic callback with interrupts enabled, or leave ``should_run``
inconsistent. An admission defect can lock the wrong range, accept a
non-present CPU, skip idle preparation, cross the housekeeping boundary, or
roll back in the wrong direction. A teardown defect can disable a CPU before
admission is complete, park a required thread, mishandle stop-machine
refusal, wait for dead state twice, complete from an offline CPU, publish
starting state before RCU, or continue after a forbidden failure. A fallback
or helper defect can hide an entry body, duplicate ownership, leak a helper
export, or replace an owned transition decision with a retained helper.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, retained helper, helper prefix, or export class
  changes.
* The per-CPU state, callback-table, completion, mask, tracepoint, or
  diagnostic layout changes.
* State progression, callback order, multi-instance cursor recovery,
  AP handoff, atomic interrupt handling, admission, teardown, or completion
  ordering changes.
* A high-level caller, retained architecture boundary, C fallback body, or
  KUnit harness changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object,
  disassembly, static, or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, mask, lock,
completion, stop-machine operation, IRQ primitive, architecture hook, RCU or
tick hook, tracepoint, diagnostic, or fallback body without an opaque
projection or unguarded shared access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all 18 entries, keep all 18 unexported and preserve
the existing ``add_cpu()`` and ``remove_cpu()`` GPL exports, the 60 helpers
and documented KUnit isolation form the complete new C boundary, Fallback,
non-direct KASAN, and C-only retain complete implementations, and the symbol,
disassembly, ABI, focused, adjacent, diagnostic, documentation, lint, and
startup gates pass.
