.. SPDX-License-Identifier: GPL-2.0

Wave 8 native scheduler NOHZ CPU wake state
===========================================

Scope
-----

This Stage B6 package directly defines the production
``wake_up_nohz_cpu()`` entry in Rust. Rust owns offline suppression, the
ordinary idle-task publication path, full-NOHZ selection, the local
stopped-tick decision, the choice between a reschedule IPI and a no-IPI
trace, and the terminal return order.

The original fixed Stage B6 candidate, ``wake-affinity-state``, was rejected
before implementation because its subject entries are already direct Rust
definitions frozen by Wave 7. ``wake_wide()`` and ``wake_affine()`` belong to
``rust/kernel/sched_fair_wake.rs``; task wakeup, reschedule, placement, and
preemption entries belong to ``rust/kernel/sched_core.rs``;
``__wake_up()`` belongs to the frozen wait-queue implementation;
completion entries belong to ``rust/kernel/completion_core.rs``; and
``wake_up_new_task()`` belongs to ``rust/kernel/task_fork_publication.rs``.
Moving or wrapping any of those entries would reopen accepted work.

The replacement boundary is closed and independent. The only in-tree caller
is the timer-wheel publication edge in ``kernel/time/timer.c``, which reaches
``wake_up_nohz_cpu()`` after publishing a timer into an idle base. The entry
was an ordinary unexported global C function before this package and remains
an ordinary unexported global symbol with an unchanged C signature.

``CONFIG_RUST_SCHED_WAKE_NOHZ_CPU_STATE`` depends on ``RUST`` and
``NO_HZ_COMMON`` and defaults to enabled. It is applicable to PREEMPT_RT and
to uniprocessor configurations. Configurations without ``NO_HZ_COMMON``
retain the existing empty inline declaration in ``include/linux/sched/nohz.h``.
The ``SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST`` option depends on ``KUNIT`` and
``NO_HZ_COMMON`` so the shared production cases can also run with the
complete C fallback and C-only paths.

Production entry
----------------

Rust directly defines ``wake_up_nohz_cpu(int cpu)`` in
``rust/kernel/sched_wake_nohz_cpu_state.rs``. Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production objects contain one non-empty ``.text`` definition
of the unchanged global name and no C definition or tail-call adapter.

The decision sequence is:

1. Check ``cpu_is_offline(cpu)``. An offline CPU returns without checking
   full-NOHZ state, selecting an idle task, or publishing a wake.
2. Check ``tick_nohz_full_cpu(cpu)``. For a full-NOHZ CPU, observe the current
   CPU and then, only when the target is local, check whether the tick is
   stopped. A remote target or a local stopped tick selects
   ``tick_nohz_full_kick_cpu(cpu)``. A local running tick selects no kick.
   The branch always returns through the full-NOHZ terminal path.
3. For a non-full-NOHZ CPU, observe the current CPU and return when the target
   is current.
4. Select ``cpu_rq(cpu)->idle`` for the remaining remote idle target. Invoke
   the retained atomic helper that publishes ``TIF_NEED_RESCHED`` and tests
   the concurrently changing ``TIF_POLLING_NRFLAG`` state in the same atomic
   result.
5. A non-polling result selects ``smp_send_reschedule(cpu)``. A polling
   result selects ``trace_sched_wake_idle_without_ipi(cpu)``. The branch then
   returns.

The full-NOHZ test is evaluated after offline suppression, matching the
original closure. The remote full-NOHZ case uses short-circuit ordering and
therefore does not query the current CPU's stopped-tick state. The ordinary
idle path publishes the task flag once and derives its IPI or trace decision
from that same helper result without a second flag read.

Ownership and concurrency
-------------------------

Rust owns every branch decision and action order in the complete protocol.
The entry acquires no lock and owns no allocated object or task reference.
Its C ABI retains the original caller contract:

* The CPU argument names a possible CPU.
* ``cpu_is_offline()`` suppresses a known-offline target. If a CPU becomes
  offline after that observation, the caller remains responsible for the
  lost wake, exactly as documented by the original function.
* For an online ordinary idle target, ``rq->idle`` names a persistent task
  whose ownership is not transferred by the retained lookup helper.
* ``set_nr_and_not_polling()`` atomically publishes
  ``TIF_NEED_RESCHED``. Rust never clears that bit; the result of the same
  atomic operation determines whether an IPI or only a trace is needed.
* ``tick_nohz_full_kick_cpu()`` retains its own full-NOHZ membership recheck
  and asynchronous IRQ-work publication. Rust selects the call position.
* Concurrent callers preserve the original fetch-or ordering: the atomic
  operation remains the only publication on the ordinary idle path, and
  racing callers can each observe a non-polling result.

The original path has no fallible production operation and no persistent
Rust state to unwind. Focused failure injection therefore aborts before the
selected external action—before a full-NOHZ kick or before idle-task
publication. No flag, kick, IPI, or trace is published by the aborted call,
and a subsequent unarmed call through the same inputs proves that no stale
state was left behind. Both injection hooks are compiled out of non-test
configurations.

Shared layouts
--------------

C remains authoritative for all shared objects:

* CPU online state queried by ``cpu_is_offline()``;
* per-CPU ``struct rq`` identity and the lifetime of ``rq->idle``;
* ``struct task_struct`` and ``struct thread_info``, including the flags
  word, ``_TIF_NEED_RESCHED``, and ``_TIF_POLLING_NRFLAG``;
* the full-NOHZ membership mask and its context-tracking/static-key gate;
* per-CPU ``struct tick_sched`` stopped-tick state;
* per-CPU full-NOHZ ``irq_work`` state; and
* architecture IPI delivery and tracepoint layouts.

Rust projects these C interfaces through generated bindings and does not
define parallel CPU, runqueue, task, thread-info, tick, or NOHZ layouts. The
opaque ``struct task_struct *`` returned by the retained idle-task lookup is
passed only to the retained atomic helper.

Retained C boundaries
---------------------

Rust stops at these nine named boundaries:

* CPU online/offline observation, full-NOHZ membership, current-CPU identity,
  and stopped-tick observation are scheduler, CPU-hotplug, architecture, and
  tick-subsystem queries. Rust selects when each query is evaluated.
* Per-queue idle-task selection is a scheduler layout and lifetime boundary.
  Rust orders it after current-CPU suppression and passes the pointer without
  ownership transfer.
* The thread-flag fetch-or operation and polling observation are retained
  atomic and scheduler-layout semantics. Rust consumes the single result to
  select IPI or trace.
* Full-NOHZ IRQ-work queueing, architecture reschedule IPI delivery, and both
  corresponding tracepoint contracts remain C hardware and observability
  boundaries. Rust owns the action selection and call order.

The C boundary does not decide offline suppression, full-NOHZ selection,
local stopped-tick continuation, current-CPU suppression, or IPI versus
trace selection. No helper releases an object or clears the published
reschedule bit.

Retained helpers
----------------

Applicable Native-family and Production C objects retain exactly nine
unexported helpers with the
``rust_helper_sched_wake_nohz_cpu_`` prefix. Their declarations are in
``include/linux/sched-wake-nohz-cpu-state-rust.h`` and their definitions are
in ``kernel/sched/core.c``:

* ``rust_helper_sched_wake_nohz_cpu_is_offline()`` retains the CPU-online
  query.
* ``rust_helper_sched_wake_nohz_cpu_current_cpu()`` retains the current-CPU
  identity query.
* ``rust_helper_sched_wake_nohz_cpu_is_full_nohz()`` retains full-NOHZ
  membership under the tick subsystem's gate.
* ``rust_helper_sched_wake_nohz_cpu_tick_stopped()`` retains the current
  per-CPU stopped-tick query.
* ``rust_helper_sched_wake_nohz_cpu_idle_task()`` retains the per-queue idle
  task lookup.
* ``rust_helper_sched_wake_nohz_cpu_set_remote()`` retains the exact
  ``set_nr_and_not_polling()`` atomic publication and result.
* ``rust_helper_sched_wake_nohz_cpu_full_kick()`` retains full-NOHZ IRQ-work
  publication.
* ``rust_helper_sched_wake_nohz_cpu_send_ipi()`` retains the architecture
  reschedule IPI and its ``smp_send_reschedule`` tracing contract.
* ``rust_helper_sched_wake_nohz_cpu_trace_without_ipi()`` retains the no-IPI
  scheduler tracepoint contract.

The frozen Wave 7 helper ``rust_helper_sched_resched_set_remote()`` performs
the same underlying atomic primitive, but it exists only when the unrelated
``CONFIG_RUST_SCHED_RESCHED_CURR`` package is enabled. B6 defines its own
package-scoped helper so the new entry does not add a condition to that
frozen interface.

The five
``rust_sched_wake_nohz_cpu_test_{reset,count,failure_count,fail_next,run}``
controls exist only in Native-family KUnit configurations. They are
unexported and absent from Production and inverse configurations. The test
run control selects the same generic Rust decision engine with a mock
primitive backend; it does not define another production entry.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, proxy-test,
adjacent, and Native KUnit objects directly define ``wake_up_nohz_cpu()`` and
reference the nine package helpers. Their C objects define those helpers, no
public entry, and none of the original ``wake_up_idle_cpu()`` or
``wake_up_full_nohz_cpu()`` state bodies.

Fallback and non-direct KASAN disable the package and compile the complete
original C helpers and public entry with no package helper or Rust
definition. Fallback-test and KASAN-test retain that original C path and run
the shared production roundtrip and concurrent-entry cases.

C-only disables Rust and the package and compiles the complete original C
state and public entry directly. C-only-test runs the same shared production
cases without a Rust kernel object. The package does not create an internal
glue entry that needs to be required in C-only.

PREEMPT_RT keeps the package and KUnit options enabled because every needed
CPU, NOHZ, timer, atomic, IPI, and trace primitive is available there. Its
lockdep build verifies the unchanged no-lock entry contract and the complete
focused suite.

The inverse configuration wraps the original C block without changing its
text. ``get_nohz_timer_target()`` remains compiled independently in all
configurations, and no original helper body is copied into Rust.

Focused and adjacent tests
--------------------------

The focused suite is ``wake_nohz_cpu_state`` in
``lib/tests/test_sched_wake_nohz_cpu_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=wake_nohz_cpu_state
   kunit.filter_glob=wake_nohz_cpu_state.wake_nohz_test_production_roundtrip
   kunit.filter_glob=wake_nohz_cpu_state.wake_nohz_test_offline_suppresses_wake
   kunit.filter_glob=wake_nohz_cpu_state.wake_nohz_test_full_local_stopped_kicks
   kunit.filter_glob=wake_nohz_cpu_state.wake_nohz_test_full_local_running_does_not_kick
   kunit.filter_glob=wake_nohz_cpu_state.wake_nohz_test_full_remote_kicks
   kunit.filter_glob=wake_nohz_cpu_state.wake_nohz_test_idle_current_is_noop
   kunit.filter_glob=wake_nohz_cpu_state.wake_nohz_test_idle_nonpolling_sends_ipi
   kunit.filter_glob=wake_nohz_cpu_state.wake_nohz_test_idle_polling_emits_trace
   kunit.filter_glob=wake_nohz_cpu_state.wake_nohz_test_injected_failure_recovery
   kunit.filter_glob=wake_nohz_cpu_state.wake_nohz_test_concurrent_four_workers

The first case calls the real production entry on the current or an online
remote CPU as an ABI roundtrip. Native test configurations add eight cases
through the shared Rust decision engine: offline suppression; full-NOHZ local
stopped and running decisions; the remote full-NOHZ path; ordinary idle
current-CPU suppression; IPI and polling-trace selection; injected abort and
retry recovery at both failure points; and four workers pinned across online
CPUs running 200 decisions each under SMP4. The concurrent case calls the
complete C production entry on the assigned current CPU when Rust is absent.

The selected adjacent suites are:

.. code-block:: text

   kunit.filter_glob=sched_wake
   kunit.filter_glob=timer_wheel
   kunit.filter_glob=timerqueue
   kunit.filter_glob=tick_broadcast_state

They cover the frozen scheduler wake layer, the live timer-wheel caller edge,
linked timer ordering below the hrtimer and timer-wheel layers, and per-CPU
tick transition state. The Native and PREEMPT_RT adjacent trees run them at
SMP1 and SMP4.

The initial plan included ``hrtimer_core`` in place of ``timerqueue``.
PREEMPT_RT SMP4 reproduced a same-base requeue failure and a
``__local_bh_enable_ip`` warning. A control tree changing only B6 to its
complete C implementation reproduced the same diagnostics, so they belong to
the frozen Wave 7 hrtimer state rather than this package. ``hrtimer_core`` is
therefore excluded from the B6 acceptance decision and retained for the later
Stage C hrtimer work. ``timerqueue`` supplies deterministic linked-ordering
coverage without reopening the frozen code.

Two intermediate PREEMPT_RT adjacent boots emitted the pre-existing RCU Tasks
boot-time self-test warning at ``kernel/rcu/tasks.h:1616`` because delivery of
the ``call_rcu_tasks()`` callback exceeded its 30-second boot timeout under
QEMU. In both boots the warning trace contained only frozen RCU, workqueue,
and kthread frames, the callback still completed shortly afterward, and every
selected KUnit case passed. A B6-disabled control with matching KUnit
configuration completed fifteen boots without this warning, while a fresh
eight-boot run of the unchanged B6 image completed with no warning at all.
The intermediate logs are retained separately as PREEMPT_RT boot-timing
evidence and do not alter the accepted adjacent result.

Validation
----------

Rust directly defines the one unchanged production entry in Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production Rust objects. Each affected C object
retains exactly the nine declared helpers and no public entry; all nine
helpers, the production entry, and the five test controls remain unexported.
Production disassembly contains 44 instructions at the direct entry. Native,
KASAN Native, KCSAN, and PREEMPT_RT contain the entry in one non-empty
``.text`` definition with no duplicate C definition.

The complete original C block is byte-equal beneath the fallback guard: its
75-line SHA-256 is
``d7190c6f0387e3396117ae8b9a301206d0920df7c75f3f8f5ad918c8ce6feaa3`` in
both sources. With exact B6 configurations, normalized C disassembly finds no
changed, missing, or extra function in Fallback, KASAN, or C-only. Production
differs only by removing ``wake_up_nohz_cpu`` and adding the nine helpers.
All 119 pre-existing scheduler helper definitions are preserved, and all 11
frozen Wave 7 scheduler/wakeup Rust functions selected by the ownership audit
remain normalized-code identical.

The focused matrix records 16 SMP1/SMP4 boots and 112 passing cases out of
112, with no failures or skips. All ten exact single-case selectors pass. Each
of the Native and PREEMPT_RT adjacent runs contains eight boots selecting 140
cases: 133 pass and seven SMP1 cases skip because their tests require two
online CPUs. No selected adjacent case fails or warns. All 16 formal startup
boots reach only the expected missing-root panic, with KUnit disabled or
absent.

All 14 cold ``LLVM=1 W=1`` builds exit zero and produce valid images. Their
logs reproduce 11 unique kernel-doc diagnostics in eight untouched baseline
files; every line is classified against ``git diff HEAD``, and no B6 source
has a diagnostic. The final 14-tree incremental ``LLVM=1 W=1`` matrix builds
with zero diagnostic lines while retaining the cold logs as baseline
evidence.

Strict 2048-byte ordinary and 4096-byte KASAN frames rebuild 44 target objects
across 14 trees with zero diagnostics and restore every configuration and
object byte-identically. Object and linked-layout audits cover all 14 trees.
The 48 external-module probes reject the private entry, helpers, and controls
for GPL and Proprietary clients, resolve the inline and ordinary APIs for
both, and resolve the GPL-only control only for GPL clients. Seven negative
package gates reject wrong export class, helper count, helper prefix, missing
Fallback C entry, missing Native Rust entry, leaked Fallback Rust entry, and
malformed records.

Native and Production Clippy complete without diagnostics and restore their
objects byte-identically. Rustdoc completes without diagnostics. The scoped
rustfmt, focused Sphinx build, changed-hunk clang-format, strict checkpatch,
``git diff --check``, and commit-email checkpatch pass for the package commit.

Review conditions
-----------------

* Reopen the direct-entry boundary if C retains a
  ``wake_up_nohz_cpu()`` definition or tail-call adapter, or if a helper
  decides offline, full-NOHZ, local stopped-tick, current-CPU, IPI, or trace
  selection.
* Reopen the publication boundary if the reschedule flag is published more
  than once, the IPI/trace choice performs a second polling read, or a
  polling result sends an IPI.
* Reopen the full-NOHZ boundary if an offline CPU is checked further, a
  remote CPU consults local tick state, a local running tick is kicked, or a
  local stopped tick is skipped.
* Reopen the inverse boundary if disabling the package changes the original
  C closure, C-only loses its public entry, a helper or control gains export
  metadata, or the Rust entry is compiled in C-only or Fallback.
* Reopen the concurrency boundary if concurrent callers change the atomic
  fetch-or result, bypass the retained polling bit, or introduce a lock,
  reference, or state whose release order is not owned by Rust.

Risk and exit condition
-----------------------

A CPU-state or layout defect can read a stale CPU identity, dereference the
wrong idle task, consult full-NOHZ state for an offline target, or pass an
invalid task to the atomic helper. A publication defect can clear or skip
``TIF_NEED_RESCHED``, send an unnecessary IPI while the target is polling,
omit the required IPI, or omit its scheduling trace.

A branch-order defect can wake an offline CPU, suppress a remote full-NOHZ
CPU, spuriously kick a local full-NOHZ CPU whose tick is running, or query
local tick state on a remote target. An inverse or visibility defect can
retain a C adapter, make a helper choose policy, expose an unexported entry,
helper, or control, lose the complete C fallback or C-only entry, or make
Native and C behavior diverge.

The package exits only after the one direct entry, nine justified helpers,
complete C fallback and C-only paths, applicable PREEMPT_RT path, eight formal
and six auxiliary builds, focused failure and concurrency matrices, adjacent
and PREEMPT_RT regression, SMP1/SMP4 startup checks, strict-frame restoration,
linked layout and disassembly ownership, external-module ABI checks, seven
negative gates, lint, documentation, and one signed-off commit published
atomically to the package branch, ``master``, and ``rs`` all pass. The Stage B
gate remains a separate commit after B1 through B6 all pass.
