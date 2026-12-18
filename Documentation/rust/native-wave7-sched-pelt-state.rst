.. SPDX-License-Identifier: GPL-2.0

Wave 7 native scheduler PELT state
==================================

Scope
-----

This package closes per-entity load tracking for blocked and runnable fair
entities, fair runqueues, real-time and deadline runqueues, IRQ load,
aggregate class propagation, initial entity load, and post-initialization
utilization extrapolation.
``CONFIG_RUST_SCHED_PELT_STATE`` depends on ``RUST``.
It selects direct Rust definitions for nine production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these nine production entries:

* ``__update_load_avg_blocked_se()``
* ``__update_load_avg_se()``
* ``__update_load_avg_cfs_rq()``
* ``update_rt_rq_load_avg()``
* ``update_dl_rq_load_avg()``
* ``update_irq_load_avg()``
* ``update_other_load_avgs()``
* ``init_entity_runnable_average()``
* ``post_init_entity_util_avg()``

All nine entries remain unexported.
The package adds no module export.

Conditional hardware-pressure implementation
--------------------------------------------

``CONFIG_SCHED_HW_PRESSURE`` guards a separate Rust implementation of
``update_hw_load_avg()`` and its helper
``rust_helper_sched_pelt_rq_avg_hw()``.
The validated x86 build classes do not expose that configuration.
The implementation and helper are absent from all eight audited objects.
The gate record counts only the nine active entries above.
The source keeps the conditional path to preserve support for configurations
that enable hardware pressure.

Rust ownership
--------------

``rust/kernel/sched_pelt_state.rs`` holds the direct implementations with
their original signatures.
Rust owns PELT decay, coefficient application, period accumulation,
timestamp handling, load, runnable, and utilization sums and averages,
RT and deadline class updates, IRQ update sequencing, aggregate propagation
order, entity initialization, utilization extrapolation, failure injection,
rollback, and completion ordering.
No public C entry uses a tail call into Rust.

Rust stores the 32-entry decay-coefficient table.
Large decay periods shift the value by whole 32-period intervals.
Periods above 63 complete intervals return zero before coefficient
application.
Remaining intervals multiply the value by the selected coefficient in 128
bits and shift the product right by 32 bits.

Period accumulation first decays existing load, runnable, and utilization
sums by whole 1024-unit intervals.
The residual interval uses the retained period contribution.
A nonzero load applies the decayed load-segment contribution and the
accumulated maximum contribution from the original position.
Load, runnable, and utilization inputs add only their own weighted
contributions.
The runnable and utilization inputs shift by ``SCHED_CAPACITY_SHIFT`` after
the contribution is selected.
The returned period count tells the caller whether average division is
required.

An update rejects a negative timestamp delta by storing the new timestamp
without changing the sums.
An update below one 1024-unit interval returns without changing any state.
For a valid interval, the timestamp advances only by completed units and
drops the sub-period remainder into retained state.
When load is zero, runnable and running inputs are zero before accumulation.

Average division uses ``LOAD_AVG_MAX - 1024 + period_contrib`` as the
divider.
Load average multiplies the caller's weight by the load sum before division.
Runnable and utilization averages divide their sums directly.
An average update runs only when the state machine crosses a period and the
caller requests average refresh.

Blocked-entity updates apply zero activity and use the entity's retained
weight.
Entity updates derive load from on-runqueue state, runnable weight from the
entity projection, and current-running state from the fair-runqueue relation.
They update utilization-estimate state after average commit when utilization
estimation is enabled.
Fair-runqueue updates use the runqueue average, scaled load weight, runnable
count, and current-entity relation.
RT and deadline updates apply the selected runqueue class as load, runnable,
and running state.

IRQ updates scale the running interval through the retained frequency and CPU
capacity primitives first.
They decay the interval from the previous clock to the new clock without
activity and then add the current clock interval with load, runnable, and
running state equal to one.
When either grid interval crosses, the IRQ average uses one as its weight.
Trace publication follows both interval transitions.

The aggregate update reads one PELT clock before class selection.
It asserts the retained runqueue lock before it prepares class plans.
RT, deadline, optional hardware-pressure, and IRQ plans are prepared before
any plan commits.
A failure in a later plan leaves every aggregate average unchanged and
records the outer rollback.
Successful commits run RT, deadline, optional hardware-pressure, and IRQ in
that order.
Each committed class traces only when its update crossed, then completes.
The outer aggregate completes only after every selected class completes.

Entity initialization replaces the complete average layout with zero state.
A task entity then installs its scaled initial load weight.
A group entity installs a zero initial load average.
The replacement occurs only after entry admission and progress checks pass.

Post-initialization detects whether a task is fair.
A nonfair task records the fair-runqueue PELT clock as its last update time.
A fair task computes half of the positive capacity above the fair-runqueue
utilization.
When that half-capacity is positive and the fair-runqueue utilization is
nonzero, Rust estimates utilization from fair-runqueue utilization, task
weight, and fair-runqueue load.
The estimate is limited by the computed capacity.
When fair-runqueue utilization is zero, the positive capacity is the
estimate.
Utilization and runnable averages publish together.

Each entry records admission before it checks the entry failure point.
Progress records after plan calculation and before any state commit.
A progress failure returns without mutating caller state and records
rollback.
A successful commit is followed by optional trace callbacks and completion.
Failure injection clears its armed target before returning.

Retained C boundary
-------------------

The main C boundary contains 32 narrow helper declarations in
``include/linux/sched-pelt-state-rust.h``.
The helper prefix is ``rust_helper_sched_pelt_``.
Each helper provides one reviewed layout projection, weight or feature
query, runqueue clock, architecture scaling operation, trace callback, or
runqueue-lock assertion.
The active helper set is enabled only with ``CONFIG_RUST_SCHED_PELT_STATE``.
Shared scheduler-entity, fair-runqueue, runqueue, and average layouts and
configuration constants are not part of the helper count.

``include/linux/sched-pelt-hw-rust.h`` contains the separate declaration of
``rust_helper_sched_pelt_rq_avg_hw()``.
``include/linux/sched-pelt-state-rust.h`` includes that narrow header only
when ``CONFIG_SCHED_HW_PRESSURE`` is enabled.
The separate declaration leaves exactly 32 active hardware-independent
helpers in the main header for the eight validated build classes.

One global C control,
``sched_pelt_state_test_decay_coefficient()``, exposes a decay coefficient
only when ``CONFIG_SCHED_PELT_STATE_KUNIT_TEST`` is enabled.
The static KUnit cases and one-control interface remain outside the
32-helper production boundary.
Rust adds ten observers under
``rust_sched_pelt_state_test_`` in KUnit builds with the native migration.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Scheduler layouts, weights, features, and capacity
     - C scheduler-entity, fair-runqueue, runqueue, and average layouts,
       weight conversion, runnable weight, entity identity, scheduler
       feature query, and architecture capacity and frequency scaling
     - Retained layouts and primitive conversions preserve the generated
       binding and architecture boundary. Rust owns decay, sums, period
       accumulation, average division, initialization, and propagation
       decisions.
     - decay, boundary, period, init, post-init, diagnostic builds, four
       workers, and object audits.
   * - Runqueue clocks, class relations, and IRQ scaling
     - C PELT, task, and runqueue clocks, fair and RT/deadline class
       relations, task entity and fair-runqueue projection, hardware
       pressure value, and IRQ frequency and capacity scaling
     - Retained clocks and queries preserve scheduler time, class selection,
       task lifetime, and architecture scaling. Rust owns timestamp
       adjustment, interval sequencing, class plans, and aggregate ordering.
     - boundary updates, IRQ sequencing, aggregate ordering, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and all-entry observation.
   * - Trace callbacks and runqueue-lock assertions
     - C entity, fair, RT, deadline, hardware-pressure, and IRQ trace
       callbacks and runqueue-lock assertion
     - Retained callbacks preserve tracepoint and lock-dependency ABIs.
       Rust owns callback selection, commit-before-trace order, nonzero-result
       gating, and aggregate assertion placement.
     - stage and period traces, aggregate rollback, PREEMPT_RT lockdep, and
       final startup.
   * - Conditional hardware-pressure layout and helper
     - Separate C hardware-pressure average projection guarded by
       ``CONFIG_SCHED_HW_PRESSURE``
     - Hardware-pressure configurations are architecture-dependent and absent
       from the validated x86 classes. The conditional helper remains isolated
       from the 32-helper main boundary.
     - conditional header audit, all-eight object audit, and zero hardware
       symbols in every validated class.
   * - Diagnostics, failure injection, and KUnit observation
     - C decay-coefficient control, static KUnit harness, and ten Rust
       observers
     - Retained controls preserve expected coefficient input and focused
       scheduling observation. Rust owns failure stages, rollback, counters,
       completion traces, and all-entry observation.
     - focused isolation, direct rollback, ten-entry failure matrix, stage
       order, four workers, and negative gate records.
   * - Direct symbols, configuration, 32 helpers, and KUnit controls
     - Rust entry module, main and conditional package headers, complete
       fallback definitions, one C KUnit control, ten Rust observers, and the
       KUnit object
     - Rust directly defines all nine active unexported entries. C retains
       complete fallback and C-only implementations, exactly 32 active narrow
       helpers, and the documented controls.
     - eight builds, strict frame-limit builds, object and helper audits,
       export checks, external-module probes, disassembly, focused tests,
       adjacent tests, and KUnit isolation.

Risk
----

A decay defect can use the wrong coefficient, skip a whole-interval shift,
return a nonzero value beyond the supported range, or truncate a product.
A period defect can drop residual time, mix load and runnable weights, omit
the utilization shift, or advance the timestamp on a rejected interval.
A division defect can use the wrong divider or multiply runnable and
utilization sums by a caller weight.
A class defect can read the wrong runnable weight, running relation, task
identity, or runqueue clock.
An IRQ defect can reverse or omit the two interval transitions, scale with
the wrong capacity, or skip average publication.
An aggregate defect can commit RT or deadline before a later class plan fails
or trace before commit.
An initialization defect can preserve old average fields for a group or
skip scaled task load.
A post-initialization defect can install utilization for a nonfair task,
divide by an unadjusted load value, exceed capacity, or publish only one of
the paired averages.
A failure-injection defect can leak its armed target, report completion
after rollback, or expose production test symbols.

Exit condition
--------------

Remove a row when Rust can own the named layout, clock, architecture
scaling, trace callback, or lock primitive without an opaque projection or
unguarded shared access.
This package exits only when Native and Production directly define all nine
active entries.
C must retain exactly 32 active helpers and the documented KUnit controls as
the complete new boundary.
The conditional tenth implementation and helper must remain isolated under
``CONFIG_SCHED_HW_PRESSURE``.
All nine active entries must remain unexported.
No public C tail-call adapter may remain for this boundary.
Fallback and C-only must retain complete implementations.
The focused, adjacent, diagnostic, symbol, disassembly, ABI, boot,
documentation, and formatting gates must pass.

Review conditions
-----------------

* Reopen the boundary when Rust can own scheduler layouts, weight or runtime
  conversions, scheduler-feature queries, clocks, architecture scaling,
  trace callbacks, locking assertions, or diagnostics without an opaque C
  projection.
* Reopen the boundary when the helper count, helper prefix, conditional
  hardware-pressure split, shared scheduler layouts, Kconfig gate, export
  metadata, or fallback ownership changes.

Ordering and invariants
-----------------------

1. A negative timestamp delta stores the new timestamp and preserves every
   sum, contribution, and average.
2. An interval below 1024 time units returns without changing any state.
3. A valid interval advances the timestamp by completed 1024-unit samples
   and retains only the sub-period remainder.
4. Zero load clears runnable and running inputs before accumulation.
5. Decay beyond ``32 * 63`` complete periods returns zero before coefficient
   selection.
6. Decay shifts by whole 32-period intervals before it applies the remainder
   coefficient with a right shift of 32.
7. Existing sums decay before the residual segment contribution is added.
8. The residual contribution includes the decayed first interval and the
   decayed form of the full maximum accumulation.
9. Load contributes its weight multiplied by the selected contribution.
10. Runnable and utilization contributions shift by the scheduler capacity
    shift.
11. Average division runs only when period crossing and requested average
    refresh are both true.
12. The divider includes the maximum average value, the retained 1024
    subtraction, and the current period contribution.
13. Plan calculation completes before progress failure injection.
14. A failed entry or progress point performs no average mutation and records
    rollback.
15. State commit happens before a nonzero trace callback and completion.
16. Utilization-estimate clearing checks the retained feature before it
    changes the unchanged bit.
17. Blocked entities update with zero load, runnable, and running inputs.
18. Entity updates derive on-runqueue load, runnable weight, current-running
    state, and entity weight before average planning.
19. Fair-runqueue updates use its scaled load weight, runnable count,
    current-entity relation, and fixed weight one.
20. RT and deadline updates use only the selected runqueue class as activity.
21. IRQ running time scales by frequency capacity and CPU capacity before
    interval planning.
22. IRQ planning decays from the previous clock to the current clock without
    activity, then adds load, runnable, and running state from the current
    clock interval.
23. IRQ average publication runs when either grid interval crosses and uses
    weight one.
24. Aggregate update asserts the runqueue lock before class plan
    preparation.
25. RT, deadline, optional hardware-pressure, and IRQ plans all complete
    before any class commits.
26. A later aggregate plan failure leaves every class average unchanged and
    records outer rollback.
27. Aggregate commits, traces, and completes RT before deadline.
28. Optional hardware-pressure and IRQ plans commit after RT and deadline and
    before outer completion.
29. Entity initialization uses scaled weight for a task and zero for a group.
30. Entity initialization replaces zeroed average state only after progress
    succeeds.
31. Post-initialization records the fair-runqueue clock for a nonfair task.
32. Post-initialization computes half of positive capacity above fair
    utilization for a fair task.
33. A positive fair estimate uses fair utilization times weight divided by
    load plus one and then saturates at the computed capacity.
34. A zero fair utilization uses the computed positive capacity directly.
35. Utilization and runnable post-initialization averages publish together.
36. Failure injection arms one entry and one stage, clears the armed target
    on consumption, and records rollback and completion separately.
37. Test observation applies only when its documented KUnit configuration is
    enabled.

Testing
-------

``CONFIG_SCHED_PELT_STATE_KUNIT_TEST`` depends on ``KUNIT``.
It registers the ``sched_pelt_state`` suite.
Every configuration contains three common cases:

1. One real fair task initializes entity and fair-runqueue PELT state.
2. Four worker threads execute concurrently and publish entity, init, and
   fair-runqueue state.
3. Four repeated worker lifecycles reinitialize PELT state.

Native builds with ``CONFIG_RUST_SCHED_PELT_STATE=y`` add eight native cases:

1. Coefficient-driven decay for every sub-period and complete-period
   boundary.
2. Timestamp boundary handling and one-period load, runnable, and
   utilization accumulation.
3. Period decay, residual contribution, dividers, load, runnable, and
   utilization averages.
4. Initial task and group entity load.
5. Nonfair and fair post-initialization extrapolation, load limits, and
   capacity saturation.
6. Direct blocked-entity progress rollback and successful recovery.
7. Entry and progress failure injection for all ten observed test paths.
8. Entry, progress, completion, and rollback stage ordering across every
   selected path.

The focused matrix ran the eleven-case suite on Native, KASAN Native, KCSAN,
and PREEMPT_RT with lockdep at SMP1 and SMP4.
The eight starts selected 88 cases.
All 88 passed with no failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.

Temporary Fallback and C-only configurations ran the three common cases at
SMP1 and SMP4 through complete C paths.
The four starts selected 12 cases.
All 12 passed without a failure or runtime diagnostic.
The final Fallback and C-only images disable KUnit again.

The adjacent Native matrix selects 19 scheduler suites on temporary Native
image ``#243`` at SMP4.
The suites are ``sched_loadavg``, ``sched_numa_hotplug``, ``sched_rq_lock``,
``sched_wake_proxy_queue``, ``sched_wake``, ``sched_fair_enqueue``,
``sched_fair_dequeue``, ``sched_fair_runtime``,
``sched_fair_entity_hierarchy``, ``sched_fair_wake``,
``sched_cfs_bandwidth``, ``sched_rt_group``, ``sched_uclamp``,
``sched_fair_tick``, ``sched_fair_idle``, ``sched_rt_place_pick``,
``sched_rt_dl_runtime``, ``sched_dl_admit_pick``, and ``sched_pelt_state``.
All 19 starts selected 205 cases.
All 205 passed with no failure, skip, or diagnostic report.
Native restores its final configuration and rebuilds final image ``#244``
after the temporary run.

The final Production, Fallback, C-only, and KASAN images at SMP1 and SMP4
reach only the expected missing-root-filesystem panic.
KUnit stays disabled in all four configurations.
All eight starts pass with only the normal panic trace and no unexpected
``BUG``, warning, Oops, KASAN report, KCSAN report, or lock dependency
complaint.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production package objects pass their final ``LLVM=1 W=1`` builds.
The final gate logs compile this package's C, Rust, and KUnit objects and
report zero compiler warnings or errors.
Full image relinks also report only existing unrelated kernel-doc warnings.
KUnit builds are Native, KASAN Native, KCSAN, and PREEMPT_RT.
Production, Fallback, C-only, and KASAN keep KUnit disabled.
The final image numbers are Native ``#244``, Fallback ``#126``, C-only
``#120``, KASAN ``#97``, KASAN Native ``#115``, KCSAN ``#117``,
PREEMPT_RT ``#118``, and Production ``#116``.

Package C, Rust, and KUnit objects pass strict 2048-byte frame-limit
focused builds for KASAN and KASAN Native.
Full KASAN images use ``-Wframe-larger-than=4096`` for two existing unrelated
frame-limit failures in ``fs/coredump.c`` and
``lib/tests/workqueue_rescuer_state_kunit.o``.
This package does not change either file.

The refreshed object audit reports all nine production entries only in
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain exactly 32 helpers and zero production-entry
definitions.
Fallback, KASAN, and C-only C objects retain all nine complete C production
definitions and zero package helpers.
Fallback and KASAN Rust objects define none of the entries, and C-only has no
Rust object.
Native, Fallback, and Production preserve all nine entries as internal
without module exports.
No selected entry, production helper, conditional hardware-pressure symbol,
KUnit control, or Rust observer appears in any checked ``vmlinux.symvers``
or exported symbol-table entry.

KUnit builds expose ten Rust test symbols under
``rust_sched_pelt_state_test_``, one global C control under
``sched_pelt_state_test_``, and the static C KUnit cases.
Production, Fallback, C-only, and KASAN expose no KUnit controls.
The ``lib/tests/sched_pelt_state_kunit.o`` object is present only in Native,
KASAN Native, KCSAN, and PREEMPT_RT.
Temporary KUnit objects were moved out of the Fallback and C-only build
directories before the final object audit.

Independent GPL and proprietary external probes reference all nine entries.
Modpost rejects every reference as undefined on Native, Fallback, and
Production.
Each probe object contains all nine undefined entry references.
Modpost reports all nine unresolved entry symbols.
No namespace violation or additional module ABI appears.

Disassembly finds all nine active function bodies in every configuration
class:

* Native Rust: 866 instructions.
* Production Rust: 1005 instructions.
* KASAN Native Rust: 2681 instructions.
* KCSAN Rust: 866 instructions.
* PREEMPT_RT Rust: 866 instructions.
* Fallback C: 1314 instructions.
* C-only C: 1314 instructions.
* KASAN C: 4154 instructions.

Seven negative gate variants reject wrong export class, wrong helper count
31, wrong helper prefix, a Fallback Rust definition, a missing Fallback C
object, a missing Native Rust object, and malformed JSON.

Package Rustfmt, Native and Production Clippy, full Rustdoc, focused Sphinx,
direct and changed-hunk ``clang-format``, strict checkpatch, and
``git diff --check`` pass.
Focused Sphinx reports only the existing unknown ``../process/kernel-docs``
document in ``Documentation/rust/index.rst`` and the undefined
``getting_llvm`` label in ``Documentation/rust/quick-start.rst``.
Strict checkpatch applies the existing permitted suppressions for file path
changes, kernel macro line layout, and the retained ``runnable_avg_yN_inv``
array name.
