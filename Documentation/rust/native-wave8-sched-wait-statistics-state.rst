.. SPDX-License-Identifier: GPL-2.0

Wave 8 native scheduler wait-statistics state
=============================================

Scope
-----

This package owns the closed wait-start, wait-end, sleep, block, and I/O-wait
statistics update protocol used by the CFS, real-time, and deadline scheduler
classes. Rust directly defines the three unexported production entries and
owns every clock sample, unsigned delta, signed-negative clamp, strict maximum
comparison, count increment, sum accumulation, timestamp clear, migration
short circuit, task-observation branch, tracepoint decision, latencytop
decision, and final state.

The rejected roadmap candidate ``sched-statistics-state`` mixed four
independently owned and configured state machines:

* the three wait and sleeper update transactions in
  ``kernel/sched/stats.c``;
* the ``/proc/schedstat`` sequence callback, CPU iteration, RCU domain
  traversal, cpumask formatting, and procfs registration;
* the scheduler-statistics static key, boot parameter, capability-checked
  sysctl writer, and forced-enable path in ``kernel/sched/core.c``; and
* the ``sched_info_*`` inline arrival, departure, queue-stamp, real-time
  timestamp, and reset state in ``kernel/sched/stats.h``, together with
  scheduler-class timestamp initialization and Magic SysRq reset.

Those paths have separate configuration surfaces, lifetimes, callback ABIs,
and failure behavior. Combining them would require C adapters and would cross
frozen scheduler-class and proc paths. The audited replacement
``sched-wait-statistics-state`` leaves all of those state machines unchanged
and owns only the update functions called by the established scheduler
classes.

The three entries already had unexported global linkage in C. Rust defines
the same symbols, signatures, and visibility; no existing public scheduler
API or external-module ABI changes. The complete original C bodies remain
available when the Rust package is disabled.

Configuration
-------------

``CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE`` depends on ``RUST`` and
``SCHEDSTATS`` and defaults to enabled. Disabling it selects the complete C
implementation without changing any scheduler caller. Disabling
``CONFIG_SCHEDSTATS`` removes the caller macros and all three definitions;
models of that configuration contain no package entry, helper, or control in
either C or Rust objects.

``CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST`` depends on ``KUNIT=y`` and
``SCHEDSTATS`` and defaults to ``KUNIT_ALL_TESTS``. Its public cases run
against the selected production implementation in both Rust and complete C
builds. The Native-only observation and failure cases compile only when both
the Rust package and the focused test option are enabled.

Unlike scheduler proxy execution, this package has no dependency on a
non-real-time scheduler feature. The formal PREEMPT_RT role therefore keeps
the Rust package, retained helpers, focused suite, and Native controls enabled
and validates their behavior with lockdep. A separate ``no-schedstats`` role
disables ``SCHEDSTATS`` and proves complete absence of the package symbols.

Production entry
----------------

Rust directly defines these three production entries:

* ``__update_stats_wait_start()`` -- samples the runqueue clock, decides
  whether to rebase a prior wait stamp for a present task, and publishes the
  new wait-start value.
* ``__update_stats_wait_end()`` -- computes the wait delta, preserves the
  migrating-task rebase branch, and otherwise publishes trace, maximum,
  count, sum, and cleared stamp state.
* ``__update_stats_enqueue_sleeper()`` -- independently completes nonzero
  sleep and block intervals, accumulates their runtime and optional I/O-wait
  state, and publishes trace and latency actions in the original order.

All three definitions are in ``rust/kernel/sched_wait_statistics_state.rs``
and all three remain unexported. CFS, real-time, and deadline enqueue and
dequeue paths resolve the same symbols in Native, Fallback, and Production
builds. Native and Production C objects contain only the 32 retained narrow
helpers and undefined references to these entries. No C production entry
tail-calls Rust, and no helper defines or transfers to one of the entries.

The accepted C source bodies already had global linkage. In Fallback and
C-only builds, all three complete embedded bodies are assembled into
``build_utility.o`` without source or argument-contract changes. Source
comparison against the E4 baseline is byte-identical for all three bodies,
and the linked machine code of all three functions is byte-identical in the
Fallback and C-only formal roles.

State transitions
-----------------

The caller supplies a live runqueue, an optional task pointer, and statistics
storage belonging to a task or CFS group. A null task selects the non-task
form used for scheduler-group statistics. The caller's existing runqueue and
scheduler context protects the storage. Rust retains no pointer, reference,
allocation, lock, RCU publication, or delayed work after return and
introduces no production atomic state.

``__update_stats_wait_start`` first samples the runqueue clock and snapshots
the previous wait-start value. When a task is present and the new sample is
strictly greater than the previous value, Rust subtracts the previous value;
all other cases publish the sampled clock. The comparison and subtraction stay
at the exact point of the accepted implementation. Rust then commits the one
wait-start field.

``__update_stats_wait_end`` samples the clock, reads the wait-start stamp, and
forms the unsigned wrapping delta. For a present task whose runqueue state
marks it as migrating, Rust publishes that delta back into wait-start and
returns. This preserves accumulated wait time before migration, suppresses
the wait tracepoint, and leaves maximum, count, and sum unchanged. For every
other task or a null task, Rust publishes the wait tracepoint when a task is
present, updates the maximum only on a strict greater-than comparison,
increments the count with modulo arithmetic, adds the delta with modulo
arithmetic, and clears wait-start. Trace publication precedes all aggregate
mutation and stamp clearing.

``__update_stats_enqueue_sleeper`` snapshots both sleep-start and block-start
before changing either. Each nonzero stamp independently samples the
runqueue clock, forms an unsigned delta, clamps a signed-negative result to
zero, updates its strict maximum, clears its stamp, and accumulates runtime.
A zero stamp performs no branch clock sample, mutation, trace, or latency
action.

For a nonzero sleep stamp, Rust first updates the sleep maximum, clears the
sleep stamp, and adds the delta to the signed sleep-runtime storage using the
original modulo-2^64 conversion. When a task is present, it then accounts
latency using the original shifted delta and sleep classification before
publishing the sleep tracepoint.

For a nonzero block stamp, Rust updates the block maximum, clears the block
stamp, adds the delta to both accumulated sleep runtime and accumulated block
runtime, and then handles a present task. If that task is in I/O wait, Rust
updates I/O-wait sum and count before publishing the I/O-wait tracepoint.
It always publishes the blocked tracepoint for a present task and finally
accounts latency with the block classification. The exact sleep, I/O-wait,
blocked, and latency ordering is preserved, including the separate clock
sample in each active interval.

Native failure injection has admission, branch-selection, and commit points.
Admission runs before any state observation that can mutate state; branch
failure runs after stable inputs are sampled but before any trace or field
mutation; commit failure runs before the first terminal mutation of the
selected path. A failed transaction leaves every visible statistics field
unchanged, consumes exactly one armed failure, records rollback, and permits
an unarmed retry to complete. The suite covers admission on wait-start,
branch selection on all three entries, commit on wait-start, normal and
migrating wait-end, both-stamp sleeper, and block-only sleeper paths.
Before arming a failure, the test reset registers the exact test-owned
statistics pointer. Stage observation and failure consumption match that
pointer, so unrelated concurrent scheduler updates on other statistics cannot
consume the injection or change the observed stage. Production removes the
hooks, counters, selectors, pointer tracking, and rollback branches.

Ownership and concurrency
-------------------------

C remains the owner of ``struct rq`` and its cached scheduler clock,
``struct task_struct`` and its ``on_rq`` and ``in_iowait`` fields, and the
complete ``struct sched_statistics`` layout, including signed and unsigned
members selected across scheduler configurations. Rust treats all three as
opaque pointers supplied by the caller and accesses every field through one
of the narrow C helpers.

C also owns the task migration predicate and its original read semantics, the
four scheduler-statistics tracepoints and their generated call ABI, the
latencytop availability and enable checks, latency stack accounting, and the
caller-provided lifetimes of all three pointers. Rust owns only when each
observation is sampled, which branch follows from it, what arithmetic is
applied, and where each retained action is called.

The accepted entries acquire no lock themselves. Their scheduler-class
callers hold the runqueue and scheduling context that serializes task or
group statistics, while the tracepoint and latency helpers retain their
subsystem contracts. Rust preserves that caller contract and its ordering.
The four-worker focused case creates four real kernel threads, gives each
thread independent statistics storage, and runs repeated transactions through
the real runqueue-lock wrapper at SMP4. The threads remain alive until
explicit stop. The atomic stage and failure counters exist only in focused
direct test configurations and never enter Production. Those controls are
also scoped to the exact test-owned statistics pointer registered by reset,
which isolates them from concurrent production updates on task and group
statistics.

Retained helpers
----------------

C retains exactly 32 helpers with the prefix
``rust_helper_sched_wait_stats_``. Their declarations are in
``include/linux/sched-wait-statistics-state-rust.h`` and their definitions are
in ``kernel/sched/stats.c``:

* 24 get and set helpers project or commit the 12 wait, sleep, block, and
  I/O-wait statistics fields;
* one helper samples the runqueue clock;
* two helpers observe task migration and I/O-wait state;
* four helpers publish wait, sleep, I/O-wait, and blocked tracepoints; and
* one helper accounts scheduler latency with the existing latencytop gate.

Each statistics helper performs one field projection or mutation. Rust
performs every delta, clamp, comparison, increment, signed or unsigned
addition, clear, and action-order decision. The clock, predicates,
tracepoints, and latency helper retain the shared C layout, hardware-facing
clock, task encoding, generated callback ABI, or subsystem enablement.

All 32 helpers remain unexported, contain no selected entry definition, and
do not transfer to any selected entry. The seven Native controls use the
distinct prefix ``rust_sched_wait_stats_test_`` and are not helpers. No
production helper exists solely to tail-call a selected C entry.

Fallback and inverse behavior
-----------------------------

With ``CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE`` disabled, the complete
original wait-start, wait-end, and sleeper bodies compile under the inverse
guard in ``kernel/sched/stats.c``. The Fallback, C-only, KASAN fallback,
Fallback-test, C-only-test, and KASAN-test roles define no Rust entry, helper,
or Native control. Their C objects contain the accepted complete bodies and
no helper prefix. C-only independently disables Rust while keeping
``SCHEDSTATS``.

The KUnit-only C function
``sched_wait_statistics_state_test_call()`` is present only in focused test
configurations. It disables preemption and interrupts, locks the local
runqueue, updates and samples its clock, calls exactly one selected production
entry, unlocks, and restores the execution context. It supplies a test seam
for both the Rust and complete C implementations and owns no production
state. It is not a public production entry and does not tail-call Rust in
inverse builds.

The focused C wrapper and public fixtures run on Native, KASAN Native, KCSAN,
and PREEMPT_RT-with-lockdep direct roles. The direct Production and adjacent
roles contain no controls, failure injection, or focused test wrapper.
Fallback-test, C-only-test, and KASAN-test run the four public cases through
the complete C implementation. The ``no-schedstats`` role defines none of the
three entries, 32 helpers, seven controls, or test wrapper because its caller
and implementation configuration is absent.

Focused and adjacent tests
--------------------------

The focused suite is ``sched-wait-statistics-state`` in
``lib/tests/test_sched_wait_statistics_state.c``. Its exact suite and case
selectors are:

.. code-block:: text

   kunit.filter_glob=sched-wait-statistics-state
   kunit.filter_glob=sched-wait-statistics-state.sched_wait_stats_test_wait_start
   kunit.filter_glob=sched-wait-statistics-state.sched_wait_stats_test_wait_end
   kunit.filter_glob=sched-wait-statistics-state.sched_wait_stats_test_enqueue_sleeper
   kunit.filter_glob=sched-wait-statistics-state.sched_wait_stats_test_four_workers
   kunit.filter_glob=sched-wait-statistics-state.sched_wait_stats_test_stage_order
   kunit.filter_glob=sched-wait-statistics-state.sched_wait_stats_test_failure_rollback

``wait_start`` covers null and present tasks, subtraction of an earlier
stamp, a stamp not below the sampled clock, and preservation of a prior stamp
above the clock. ``wait_end`` covers normal null-task aggregation, strict
maximum preservation, count and sum updates, stamp clearing, and the
migrating-task rebase short circuit without wait-trace publication.
``enqueue_sleeper`` covers sleep-only, block-only, both-stamp, clock
wrap/negative clamp, null and present tasks, I/O-wait aggregation, strict
maximum preservation, and zero-stamp suppression. ``four_workers`` runs four
real kernel threads for 64 iterations each on SMP4 and skips only when fewer
than four CPUs are online.

``stage_order`` observes the entry, sample, branch, commit, completion,
migration, I/O-wait, trace, and latency decisions for all three entries.
``failure_rollback`` covers all three failure classes described above,
requires unchanged field snapshots, verifies one-shot consumption, and proves
clean retry. The focused matrix runs all seven configurations at SMP1 and
SMP4. It accepts 14 starts, selects 72 case instances, records 65 effective
passes and seven expected four-worker SMP1 skips, and reports no failed case,
lockdep warning, KASAN report, or KCSAN report.

The precise selector matrix independently runs the full suite and every
applicable case for Native, KASAN Native, KCSAN, PREEMPT_RT, Fallback-test,
C-only-test, and KASAN-test. It accepts 43 starts, 72 selected case instances,
and all applicable cases without a QEMU truncation or retry.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=sched_fair_enqueue
   kunit.filter_glob=sched_fair_dequeue
   kunit.filter_glob=sched_fair_runtime
   kunit.filter_glob=sched_fair_tick
   kunit.filter_glob=sched_rt_place_pick

They exercise the CFS enqueue, dequeue, runtime, and tick producers and the
real-time placement and pick path that enter the selected statistics
implementation. Adjacent, Fallback-test, C-only-test, KASAN-test, and
PREEMPT_RT adjacent roles run all five suites at SMP1 and SMP4. The adjacent
matrix accepts all 50 starts with no skip, failure, lockdep report, or
sanitizer report.

Startup-only frames for Fallback, C-only, KASAN, PREEMPT_RT, and Production
accept all ten SMP1 and SMP4 boots. They reach only the expected missing-root
panic and emit no active KUnit output.

Exports and external-module ABI
-------------------------------

All three production entries, all 32 helpers, and all seven Native controls
remain unexported in Native, Fallback, C-only, and Production. The package
adds no ordinary, GPL-only, namespace, or symbol-version export. The accepted
ordinary ``set_user_nice`` probe succeeds for both licenses in all four
builds. The independent pre-existing GPL-only ``set_cpus_allowed_ptr`` symbol
remains available only to GPL modules. The existing unexported internal
``force_schedstat_enabled`` symbol remains rejected for both license classes.

External-module probes reject every selected entry, every helper, and every
Native control for both GPL and proprietary modules. Layout probes compile
the shared public task and ``sched_statistics`` expressions used across the
calls, including task runqueue, I/O-wait, and statistics offsets, while the
private ``struct rq`` remains internal. Four formal builds, seven probe
classes, and both license classes produce 56 accepted probes with no failure.

Validation
----------

All fourteen ``LLVM=1 W=1`` roles pass with zero compiler diagnostics. The
formal Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production roles reproduce the expected configuration values.
Fallback-test, C-only-test, KASAN-test, Native adjacent, PREEMPT_RT adjacent,
and ``no-schedstats`` cover runtime alternates and configuration isolation.

Symbol ownership covers all fourteen roles. Direct C objects contain the
exact 32 helpers and no selected entry; direct Rust objects contain the three
entries and reference the helpers without defining them. Inverse C objects
contain all three complete bodies and no helper or control; inverse Rust
objects and ``no-schedstats`` contain no selected package symbol. The helper
and adapter audit confirms that every helper has a named primitive role and
that no helper transfers to a production entry.

Linked disassembly covers the seven direct roles. It verifies the three entry
graphs, arithmetic and branch flow, expected helper calls, and the absence of
C entry transfers. Every one of the 32 helpers remains a C-owned linked
definition with its expected narrow relocation surface.

The strict-frame pass compiles every role at the 4096-byte KASAN frame limit
or the 2048-byte ordinary limit as applicable, restores the archived
configuration, and requires all 33 archived C, Rust, and focused-test objects
to be byte-identical after restoration. A later object-hash pass after
Clippy, rustdoc, and the final lint fixes confirms the same 33 archived
objects remain byte-identical.

Three real issues found during validation were corrected without changing the
accepted production state machine. A sleep-only focused fixture initially set
``block_start`` and therefore exercised the correct block branch while
asserting the sleep-only outcome; changing that fixture field to zero made it
test its stated path. Clippy found missing safety documentation on the narrow
unsafe helper wrappers and configuration-only failure code that compiled into
dead or needless diagnostics outside focused tests. The wrappers received
explicit safety contracts, and failure code was split by configuration. Final
Native and Production Clippy and rustdoc are clean and restore byte-identical
Rust objects.

An exact-selector PREEMPT_RT full-suite boot exposed a real concurrency defect
in the test seam. The final armed commit failure was consumed by an unrelated
production statistics update before the test caller reached its entry: the
failed log ended at the normal completion stage, accumulated the fixture
fields, and left the injection spent, while the same RT failure case passed
when selected alone. The fix registers the exact test-owned statistics
pointer through the private reset control; stage observation and failure
consumption now require that pointer, while all production entries, 32
helpers, and external ABI stay unchanged. After the fix, the 43 exact
selector starts pass on their first attempt, and twelve repeated
PREEMPT_RT SMP4 full-suite boots each pass all six focused cases.

Fallback and C-only source bodies match the E4 baseline byte-for-byte, and
their function machine code matches the baseline object for all three
entries. The Fallback-test, C-only-test, and KASAN-test runtime roles prove
the same public fixture behavior with the complete C path even though their
test configurations differ from the comparison objects.

Finally, seven negative package gates reject a wrong export class, helper
count mismatch, helper prefix scope error, missing Fallback C definition,
missing Native Rust definition, Fallback Rust leak, and malformed record.
Every case fails for the targeted reason rather than a parsing or unrelated
boundary error. Rustfmt on the new file only, changed-hunk clang-format,
strict checkpatch, ``git diff --check``, commit-email checks, and focused
Sphinx with fatal warnings pass.

Risk: Treating ``sched_statistics``, ``task_struct``, or the runqueue clock
as a locally owned Rust layout can overwrite a configuration-selected offset,
misread signed runtime storage, or violate the scheduler's existing lock and
task-lifetime contract. Sampling a clock earlier or later than its accepted
point can change a delta, migration rebase, or sleeper interval. Using the
wrong comparison can erase a strict maximum; using plain signed conversion
instead of the accepted modulo arithmetic can mis-account accumulated
runtime.

Reordering tracepoint or latency actions can publish a delta before its
statistics fields are stable, trace a null task, select the wrong
sleep/block classification, or bypass latencytop enablement. An export,
fallback, configuration, or metadata defect can expose an internal symbol,
omit a complete C body, leak Rust into a disabled configuration, or make
Native and Fallback disagree.

A concurrency defect can write an inspector-owned pointer or stale runqueue
clock, lose a migrating-task short circuit, or race an I/O-wait classification
against timeout and wake state. A failure rollback defect can consume one
injection and still mutate a maximum, count, sum, or timestamp, skip a
tracepoint on retry, or leave a zero interval indistinguishable from an
active interval. A test-only observation seam that is not scoped to its exact
statistics object can let concurrent production updates consume an injection,
change stage counts, or make a focused pass depend on unrelated scheduler
traffic.

Exit condition: Remove a retained helper only when Rust can own its named
statistics layout projection, runqueue clock, task migration or I/O-wait
encoding, generated tracepoint ABI, latencytop enablement and accounting, or
caller-backed lifetime without changing caller synchronization, arithmetic
bit patterns, order, failure recovery, concurrency, or external-module ABI.
The package exits only when all three production entries are direct Rust
definitions, C retains exactly 32 narrow helpers, complete Fallback and
C-only implementations remain, and every build, focused, failure,
concurrency, adjacent, startup, strict-frame, ownership, disassembly,
external-module ABI, negative-gate, lint, documentation, and package check
passes.
