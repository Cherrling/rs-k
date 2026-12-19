.. SPDX-License-Identifier: GPL-2.0

Wave 7 native scheduler stop state
==================================

Scope
-----

This package closes scheduler stop-task installation, runnable classification,
task selection, balancing, enqueue and dequeue accounting, execution state,
and the remaining stop-class callbacks.
``CONFIG_RUST_SCHED_STOP_STATE`` depends on ``RUST`` and ``SMP``.
It selects direct Rust definitions for 15 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 15 production entries:

* ``sched_set_stop_task()``
* ``sched_stop_runnable()``
* ``select_task_rq_stop()``
* ``balance_stop()``
* ``wakeup_preempt_stop()``
* ``set_next_task_stop()``
* ``put_prev_task_stop()``
* ``pick_task_stop()``
* ``enqueue_task_stop()``
* ``dequeue_task_stop()``
* ``task_tick_stop()``
* ``switching_to_stop()``
* ``prio_changed_stop()``
* ``update_curr_stop()``
* ``yield_task_stop()``

All 15 entries remain unexported.
No helper or KUnit symbol receives a module export.

Rust ownership
--------------

``rust/kernel/sched_stop_state.rs`` holds the direct implementations with
their original signatures.
Rust owns stop-task setup planning, replacement publication, old-task
retargeting, runnable admission, task selection, balancing, runqueue
accounting, execution start, scheduling completion, fatal invariants,
rollback, and completion ordering.
No public C entry uses a tail call into Rust.

C retains shared scheduler, task, runqueue, and class layouts, candidate
scheduling-policy admission, persistent lockdep classification, the
``DEFINE_SCHED_CLASS(stop)`` table, common CPU-affinity policy, clocks,
accounting primitives, fatal diagnostics, and complete fallback bodies.
The common class table and ``set_cpus_allowed_common()`` are retained C
boundaries and are not members of the 15-entry package.

Entry admission and fallback order
----------------------------------

Every direct entry records admission before it consumes an armed failure
point.
Every entry also records a progress point before it dereferences an argument
or changes state.
An admission or progress failure records rollback and returns without
touching the caller's objects.
Successful work records completion separately from rollback.
Production and other non-KUnit builds compile the observation and failure
operations to empty operations.

The complete C fallback enters the same semantic path.
It contains no injected failure controls.
The 15 entries cover these groups:

* Stop-task installation and old-task retargeting.
* Runnable classification, selection, balancing, and task pickup.
* Runqueue accounting and runtime state.
* Empty, no-preemption, no-yield, and priority-change class callbacks.

Stop-task installation and removal
----------------------------------

``sched_set_stop_task()`` first reads the installed stop pointer from the
target CPU.
It then plans the mutation order from candidate presence and old-pointer
presence.
The original pointer is read before any candidate task changes.

For a non-null candidate, Rust applies three retained operations in order:

1. Install the stop priority as a high-priority FIFO policy.
2. Assign the stop scheduling class.
3. Assign the stop task's ``pi_lock`` to its dedicated persistent lockdep
   class.

Rust then publishes the runqueue stop pointer.
If an old stop task was installed, Rust restores that old task to the
real-time scheduling class only after publication.
Replacing a task therefore keeps the old pointer valid through candidate
setup and publishes the new pointer before old-task retargeting.

Removing a stop task skips the three candidate operations.
It clears the runqueue pointer and then restores a present old task to the
real-time class.
An empty-to-empty removal still records publication and then completes.
The complete fallback is in ``kernel/sched/core.c``.

Runnable classification, selection, and pickup
-----------------------------------------------

``sched_stop_runnable()`` was an inline function in ``kernel/sched/sched.h``.
The package makes it an external production entry so Rust can own the
classification directly.
It first checks whether the runqueue has a stop pointer.
When the pointer is absent, it returns false without querying task queue
state.
When the pointer is present, it returns the retained queued-state answer.

``select_task_rq_stop()`` keeps a stop task on its assigned CPU.
It ignores the requested CPU and wake flags and returns the retained task CPU.
A stop task never migrates.

``balance_stop()`` returns the boolean runnable result as the class balance
result.
``pick_task_stop()`` first classifies the runqueue.
It returns null when the stop task is absent or not queued.
When the stop task is runnable, Rust reads the runqueue stop pointer again
and returns it.
The second read preserves the original pickup order under scheduler
ownership.

Accounting and execution state
------------------------------

``enqueue_task_stop()`` adds one to the runqueue's runnable-task count.
``dequeue_task_stop()`` subtracts one and returns true.
Rust owns both accounting directions.
The actual counter updates remain retained runqueue primitives.

``set_next_task_stop()`` reads the runqueue task clock and writes that value
to the stop task's execution start.
The clock query and shared entity layout remain C boundaries.

``put_prev_task_stop()`` completes common runtime accounting before the stop
task leaves.
The accounting primitive remains in C because it is shared by scheduler
classes.

Remaining stop-class callbacks
------------------------------

``wakeup_preempt_stop()``, ``task_tick_stop()``, and
``update_curr_stop()`` retain empty callback contracts.
They accept the class ABI arguments and do not access those objects.
Rust owns the entry decisions and successful completion.

``yield_task_stop()`` and ``switching_to_stop()`` retain fatal invariant
contracts.
A stop task cannot yield, and another task cannot switch into the stop class.
Rust owns those branch decisions and calls the retained fatal diagnostic
helper on the illegal path.

``prio_changed_stop()`` reads the task priority.
When the priority equals the old priority, Rust completes and returns.
When the priority differs, Rust calls the retained fatal diagnostic helper.
The fatal helper owns the architecture ``BUG()`` mechanism.

The retained KUnit harness injects failure before these entries reach an
argument dereference or fatal invariant.
Its successful-path observation uses the shared stage path and does not
execute the deliberate ``BUG()`` paths.

Retained C helpers and fallback
-------------------------------

The package adds 16 narrow helpers under
``include/linux/sched-stop-state-rust.h``.
All helper names use the prefix ``rust_helper_sched_stop_``.
Six helpers retain installation and layout operations: old stop lookup,
runqueue pointer publication, FIFO-policy admission, stop-class assignment,
dedicated ``pi_lock`` classification, and real-time class restoration.
Ten helpers retain scheduler operations: task CPU, runqueue stop lookup,
queued-state query, runqueue task clock, execution-start storage, running
count addition and subtraction, common runtime accounting, task priority,
and the fatal diagnostic.

No helper forwards a selected production entry to C or chooses an installation,
selection, accounting, or fatal path.
The 16 helpers are absent from Fallback, non-direct KASAN, and C-only builds.

Fallback and non-direct KASAN keep complete C implementations of all 15
entries.
C-only keeps the same complete implementations and builds no Rust object.
The fallback implementation of ``sched_set_stop_task()`` is in
``kernel/sched/core.c``.
The fallback runnable classifier and 13 class callbacks are compiled through
``kernel/sched/build_utility.c`` from ``kernel/sched/stop_task.c``.

KUnit, failure, and isolation
-----------------------------

The package adds 12 KUnit cases in
``lib/tests/sched_stop_state_kunit.c``.
Four common cases run a real task, four concurrent workers, repeated
lifecycles, and argument-purity callbacks through either implementation.
The eight native-only cases cover direct entry completion, installation
planning, runnable planning, pickup and priority planning, accounting
planning, direct rollback, the complete 15-entry failure matrix, and stage
ordering.

Rust adds 14 focused KUnit controls with prefix
``rust_sched_stop_test_``.
These controls live outside the 16 production helpers and are absent from
Production, Fallback, and C-only Rust objects.
The KUnit object is ``lib/tests/sched_stop_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

The failure matrix arms both admission and progress failures for every one of
the 15 entries.
It calls each entry with null or otherwise unusable arguments.
The entry must consume the failure and record rollback before it dereferences
an argument or completes.
Direct rollback also proves representative return values and accounting
rollback order.
Stage order proves admission, progress, and completion for all 15 entries
without rollback.

Focused matrix evidence
-----------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed the 12-case
suite at SMP1 and SMP4.
The eight starts selected 96 cases.
Every selected case passed without a failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.
Native also passed six consecutive SMP4 stress starts with 72 selected cases.

Temporary Fallback and C-only configurations passed the four common cases at
SMP1 and SMP4 through complete C paths.
A temporary KUnit configuration paired with non-direct KASAN fallback also
passed the four common cases at both CPU counts.
The six temporary starts selected 24 cases.
Every case passed without a failure or runtime diagnostic.
The final Fallback, C-only, and KASAN images restore KUnit to disabled.

Adjacent matrix evidence
------------------------

The adjacent Native matrix uses a temporary Native image with all 24
scheduler KUnit suites enabled and ``CONFIG_KUNIT_ALL_TESTS`` disabled.
It runs every scheduler suite at SMP4 from temporary image ``#3``, including
``sched_stop_state`` and
the 23 suites recorded by the PSI package.
The 24 starts selected 262 cases. All 262 passed without a failure, skip, or
runtime diagnostic.
Native restores its final configuration and rebuilds the final image after
the temporary run.

Build and symbol evidence
-------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production images are run at SMP1 and SMP4 without KUnit auto-run.
Every start reaches only the expected missing-root-filesystem panic.
No command line contains ``kunit.autorun``.
KCSAN startup uses ``nohz=off``.

The final image numbers are Native ``#4``, Fallback ``#9``, C-only ``#9``,
KASAN ``#9``, KASAN Native ``#7``, KCSAN ``#7``, PREEMPT_RT ``#7``, and
Production ``#6``.

Final object evidence uses both ``kernel/sched/core.o`` and
``kernel/sched/build_utility.o``.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all 15 entries.
Their C objects define none of the entries and retain 16 narrow helpers.
Fallback and non-direct KASAN Rust objects define none of the entries.
Their C objects retain all 15 complete implementations and define no
package helpers.
C-only has no Rust object and retains all 15 complete C implementations
with no package helpers.

The eight final package object builds pass ``LLVM=1 W=1`` with no source
warning or error.
KASAN and KASAN Native pass strict 2048-byte frame checks for both C objects
and, where enabled, the KUnit object without a
``KCFLAGS=-Wno-error=frame-larger-than`` compatibility override.
Full KASAN image links use that override only for unrelated existing
tree code.

Final ``vmlinux.symvers`` files contain none of the 15 entries.
Module-enabled symbol tables contain no entry, helper, or KUnit symbol.
External-module probes reference all 15 entries and are rejected by
modpost.

Final disassembly contains one non-empty body for each entry in every
configuration class.
The audit records the instruction totals for Rust-owned and fallback-owned
objects.

All 15 entry bodies are present in every class. The disassembly totals are:

* Native Rust: 602 instructions.
* Production Rust: 159 instructions.
* KASAN Native Rust: 636 instructions.
* KCSAN Rust: 602 instructions.
* PREEMPT_RT Rust: 602 instructions.
* Fallback C: 135 instructions.
* C-only C: 136 instructions.
* KASAN C: 414 instructions.

The eight final ``vmlinux.symvers`` files and six module-enabled
``Module.symvers`` files contain none of the 15 entries, 16 helpers, or 14
Rust KUnit controls.
Six Native, Fallback, and Production probes use both GPL and proprietary
licenses and reference all 15 entries. Modpost rejects every probe because
all 15 entries remain unexported.

Negative gate evidence
----------------------

Seven negative records are rejected by the package gate.
They cover a wrong export class, a wrong helper prefix, a wrong helper count,
a missing Fallback C object, a Fallback Rust object that defines an entry, a
missing Native Rust object, and malformed JSON.
Every negative record is rejected with the intended failure.
The valid package record passes the strict precommit gate. Its postcommit
gate may fail only for the pending Stage F gate commit before the stage gate
is recorded.

Final startup and ABI evidence
------------------------------

All eight final configuration classes run at SMP1 and SMP4 without KUnit
auto-run.
The 16 final starts use the recorded final image numbers. Every start reaches
only the expected missing-root-filesystem panic.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, RCU stall, or lock-dependency complaint.
No start contains ``kunit.autorun``.
KCSAN uses ``nohz=off``.

Static evidence
---------------

All eight final objects rebuilt under their checked-in configuration match
the objects used by the final image links byte for byte.
The 27-object comparison covers C production objects, Native-class Rust
objects, and paired KUnit objects.

Rustfmt, Native and Production Clippy, full Rustdoc, focused Sphinx,
changed-hunk ``clang-format``, full-patch and new-file strict checkpatch,
and ``git diff --check`` pass.
Focused Sphinx reports only the existing unresolved ``kernel-docs`` and
``getting_llvm`` references.
Strict checkpatch reports 0 errors, 0 warnings, and 0 checks over 2390 patch
lines; the two new C files also report 0 errors, 0 warnings, and 0 checks.

Retained boundaries
-------------------

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared scheduler, task, runqueue, and stop-class layouts
     - C shared layouts, generated bindings, runqueue stop pointer, task
       CPU, queued state, task priority, and execution-start fields
     - Retained layouts preserve the scheduler ABI and generated Rust
       bindings. Rust owns planning, admission, ordering, and outcomes.
     - Object audits, direct-entry tests, four-worker runs, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - Scheduling policy, class table, and lockdep classification
     - C no-check FIFO admission, stop and real-time class assignment, the
       persistent ``pi_lock`` class, the stop class table, and common CPU
       affinity policy
     - Retained operations preserve policy admission, class-table ABI,
       lockdep lifetime, and common affinity behavior. Rust owns candidate
       setup order, publication order, and old-task retargeting.
     - Installation-plan, replacement, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, focused, and final startup tests.
   * - Runqueue accounting, clock, and fatal diagnostics
     - C running-count updates, runqueue task clock, common runtime
       accounting, and architecture ``BUG()`` reporting
     - Retained primitives preserve runqueue serialization, accounting ABI,
       clock conversion, and fatal reporting. Rust owns accounting direction,
       runtime start, callback decisions, and invariant checks.
     - Accounting-plan, callback-plan, direct rollback, failure matrix,
       stage order, KASAN Native, KCSAN, PREEMPT_RT lockdep, and startup.
   * - Complete fallback, helpers, KUnit harness, and isolation
     - C complete fallback and C-only bodies, 16 narrow helpers, the shared
       KUnit harness, and 14 Rust controls
     - Rust directly defines all 15 entries with no module export. C
       retains complete fallback and C-only paths, exactly 16 helpers, and an
       isolated KUnit suite.
     - Eight builds, strict frame checks, object and helper audits, KUnit
       isolation, external-module probes, disassembly, focused and adjacent
       tests, fallback and C-only tests, and seven negative gate records.

Risk: An installation defect can read the old stop pointer after candidate
mutation, skip the dedicated lockdep class, publish the new task before its
class is ready, or retarget the old task before publication. A runnable or
pickup defect can report a missing task as runnable, skip the queued check,
or return a different stop pointer. An accounting defect can add the wrong
count, subtract during enqueue, return false after dequeue, or lose the
execution-start clock. A callback defect can dereference an intentionally
unused argument, suppress a fatal invariant, accept a changed priority, or
complete after an injected failure.

Review conditions
-----------------

* Reopen this package if any of the 15 entries gains a public C tail-call
  adapter, loses direct Rust ownership, or gains a module export.
* Reopen this package if the active helper set, KUnit control set, fallback
  linkage, or C-only implementation differs from the recorded 16 helpers and
  14 focused Rust controls.
* Reopen this package if focused, adjacent, fallback, KASAN Native, KCSAN,
  PREEMPT_RT lockdep, external-module ABI, or disassembly evidence changes.

Exit condition: Remove a row when Rust can own the named layout, policy
admission, class assignment, lockdep classification, counter, clock,
accounting primitive, callback, or diagnostic without an opaque projection
or unguarded shared access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all 15 entries, all 15 remain unexported, the 16
active helpers and documented KUnit isolation form the complete new C
boundary, Fallback, non-direct KASAN, and C-only keep complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, lint, and startup gates pass.
