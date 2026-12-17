.. SPDX-License-Identifier: GPL-2.0

Wave 7 native Tree RCU grace-period state
=========================================

Scope
-----

This package closes the ordinary and expedited Tree RCU grace-period
synchronize, snapshot, start, poll, and conditional-wait boundary.
``CONFIG_RUST_RCU_GP_STATE`` selects direct Rust definitions for a Tree RCU
build. Disabling that option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these fifteen production entries:

* ``synchronize_rcu()``
* ``get_completed_synchronize_rcu_full()``
* ``get_state_synchronize_rcu()``
* ``get_state_synchronize_rcu_full()``
* ``start_poll_synchronize_rcu()``
* ``start_poll_synchronize_rcu_full()``
* ``poll_state_synchronize_rcu()``
* ``poll_state_synchronize_rcu_full()``
* ``cond_synchronize_rcu()``
* ``cond_synchronize_rcu_full()``
* ``synchronize_rcu_expedited()``
* ``start_poll_synchronize_rcu_expedited()``
* ``start_poll_synchronize_rcu_expedited_full()``
* ``cond_synchronize_rcu_expedited()``
* ``cond_synchronize_rcu_expedited_full()``

Rust ownership
--------------

``rust/kernel/rcu_gp_state.rs`` defines the production entries with their
original signatures. Rust owns blocking-grace-period classification,
early-boot vacuous handling, ordinary and expedited policy selection,
completed and snapshot cookie construction, completion classification,
barrier placement, request start and rollback order, direct versus queued
ordinary waits, conditional public-entry composition, direct versus queued
expedited processing, expedited polled request arming, final unlock order,
and final results.

C retains the RCU node, per-CPU, sequence, completion, stack-head, wait, and
RCU-head layouts. C also retains sequence arithmetic, root and expedited
completion comparisons, the grace-period node lock and IRQ state, direct
ordinary callback waiting, ordinary request publication and waiting,
expedited funnel and mutex ownership, worker readiness, CPU selection,
expedited workqueue handoff, poll-lock state, kthread wakeups, tracepoints,
read-side lock maps, lockdep diagnostics, memory barriers, and the complete
fallback definitions.

Retained C boundary
-------------------

The C boundary contains 37 helpers in
``include/linux/rcu-gp-state-rust.h``. The helper prefix is
``rust_helper_rcu_gp_``. Every helper is enabled only with
``CONFIG_RUST_RCU_GP_STATE`` and provides one layout operation, sequence
query, barrier, lock operation, wait primitive, callback ABI, worker
primitive, or diagnostic.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Global policy, boot classification, and read-side checks
     - C normal and expedited policy, boot classification, and lockdep maps
     - Retained global policy, scheduler activation, early-boot state, and
       read-side lock maps supply the classification values. Rust owns the
       branch order, normal-policy precedence, and vacuous versus real
       grace-period selection.
     - policy, failure matrix, rollback, and PREEMPT_RT lockdep.
   * - Ordinary synchronous chain and wait state
     - C RCU-head, completion, callback wait, trace, and sequence operations
     - Stack request layout, completion initialization and wait, direct
       callback wait, ordinary request publication, tracing, and sequence
       arithmetic use retained ownership. Rust owns the direct-versus-chain
       choice and calls the public Rust start entry.
     - ordinary entries, failure matrix, rollback, KCSAN, and disassembly.
   * - Polled snapshots and completion tests
     - C polled, ordinary, root, and expedited sequence state
     - The retained comparisons preserve sequence arithmetic and root-node
       completion semantics. Rust owns completed and not-tracked cookies,
       barrier placement, single and full completion policy, and final
       boolean results.
     - policy, all entries, KASAN Native, KCSAN, and rollback.
   * - Grace-period start request and locking state
     - C per-CPU data, RCU-node layout and lock, IRQ state, request start,
       and kthread wake
     - IRQ state, local RCU data, node locking, retained request start, and
       kthread wake use retained primitives. Rust owns request start and
       commit or abort ordering, wake selection, and rollback.
     - start entries, progress failures, SMP4 workers, and PREEMPT_RT
       lockdep.
   * - Expedited funnel, worker, and wait state
     - C expedited mutex, funnel lock, worker state, CPU selection, wait
       event, queue handoff, and mutex release
     - The expedited mutex, funnel outcome, scheduler and worker readiness,
       direct and queued processing, CPU selection, wakeup, and wait event
       use retained concurrency ownership. Rust owns normal fallback, funnel
       return, direct-versus-queued selection, and final unlock sequence.
     - expedited entries, four-worker concurrency, KCSAN, and PREEMPT_RT.
   * - Expedited polled context and workqueue state
     - C poll lock, request field, node work item, global workqueue,
       initialization query, and unlock
     - The request lock, per-node request slot, work item, global workqueue,
       initialization check, and wake handoff use retained ownership. Rust
       owns completion precheck, arming or skip decisions, and lock
       rollback.
     - expedited start entries, rollback, SMP4 workers, KASAN Native, and
       workqueue flush.
   * - Direct symbols, configuration, and test controls
     - Rust entry module with C Kconfig, declarations, metadata, fallback
       bodies, and KUnit controls
     - All fifteen production entries are defined in Rust. C retains
       complete fallback and C-only implementations, 37 helpers, and two
       KUnit-only controls. Every original GPL export remains unchanged.
     - eight builds, object and helper audits, three disassemblies, export
       checks, external-module probes, and KUnit process isolation.

Two KUnit-only C controls remain outside the production helper prefix:
``rust_rcu_gp_state_test_active()`` identifies controlled test contexts and
``rust_rcu_gp_state_test_flush_work()`` drains the retained expedited
workqueue. The active selector excludes interrupt contexts because softirq
work inherits the interrupted task command name.

Risk: A policy defect can select an ordinary wait during an expedited window,
override normal-policy precedence, or miss early-boot vacuous semantics. An
ordering defect can omit a required barrier, request the wrong generation,
return a stale completion cookie, or release callers before required memory
ordering. A conditional defect can skip public-entry policy selection or
normal fallback. An expedited defect can return with the funnel mutex held,
choose the wrong worker path, or fail to wake the retained worker. A rollback
defect can restore wrong full-snapshot fields, retain IRQ state or a node
lock, or leave a published expedited poll request. A test-control defect can
observe unrelated RCU callers and corrupt failure injection.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all fifteen entries, the 37
helpers and two KUnit controls are the complete new C boundary, all GPL
exports remain unchanged, Fallback and C-only retain complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Ordering and invariants
-----------------------

1. An entry failure returns before retained RCU state, locks, barriers, or
   sequence comparisons are read. Progress failures execute the recorded
   rollback before the core transition.
2. ``synchronize_rcu()`` first checks the ordinary read-side contract. A
   blocking or early-boot context completes a vacuous ordinary grace period.
   Otherwise an expedited policy calls the public Rust expedited entry, and
   the normal policy enters the ordinary wait chain.
3. The ordinary direct-wait path initializes the retained stack head, queues
   and waits for its callback, and finishes the request without publishing a
   second synchronous request.
4. The ordinary synchronous chain initializes completion state, captures
   both sequences when lockdep support is enabled, publishes one retained
   request, calls the public Rust ``start_poll_synchronize_rcu()`` entry,
   waits for completion, and ends the request.
5. A single sequence snapshot emits the full barrier before reading the
   polled ordinary sequence. A full snapshot emits the barrier before reading
   the ordinary and expedited sequence components.
6. The completed-state constructor writes the completed cookie into both full
   components. A completed single cookie succeeds in the polling entries
   without a retained sequence comparison.
7. Full polling accepts a completed ordinary component, a completed root
   sequence, a completed expedited component, or a completed expedited
   sequence while the expedited component is tracked. A not-tracked
   expedited component cannot complete a full snapshot by itself.
8. Single polling emits a full barrier after retained completion succeeds.
   Full polling emits a full barrier before testing either component and
   emits another after successful completion.
9. Conditional ordinary and expedited entries return without a wait when
   their poll succeeds. An incomplete normal cookie calls the public Rust
   ordinary synchronize entry. An incomplete expedited cookie calls the
   public Rust expedited synchronize entry.
10. ``synchronize_rcu_expedited()`` first checks the expedited read-side
    contract. A blocking context completes a vacuous expedited grace period.
    Otherwise normal-policy prohibition falls back to the ordinary
    synchronous chain. The remaining path enters expedited processing.
11. Expedited processing snapshots the retained expedited sequence and tests
    the retained funnel. A funnel wait returns after completion. Otherwise
    the caller holds the retained expedited mutex.
12. A ready direct expedited worker uses retained CPU selection and completion
    operations. An unavailable or prohibited direct path queues one retained
    work request and waits for its completion. Rust releases the funnel mutex
    after either path.
13. The ordinary polled start snapshots the polled sequence before taking the
    retained node lock. Rust commits the initialized request and wakes the
    grace-period kthread only when the commit result requests a wakeup.
14. A failed ordinary start aborts the pending request under the retained
    node lock, releases the saved IRQ state, and returns the original
    snapshot state.
15. The full ordinary polled start saves both caller-owned components before
    replacing them with a fresh snapshot. A failed start restores both saved
    fields after aborting the pending request.
16. An expedited polled start snapshots the polled sequence before preparing
    the retained per-CPU poll context and its optional lock. Rust arms the
    request only when the snapshot is incomplete, then releases the optional
    lock.
17. The full expedited polled start saves both prior components before
    updating the full snapshot and taking the single polled snapshot. A failed
    start restores both prior fields after unlocking the prepared context.
18. The ordinary and full expedited polled starts share completion
    classification, arming order, locking order, and unlock order. A
    completed snapshot skips queued work.
19. Four worker threads may call ordinary starts, expedited full starts, and
    their conditional waits concurrently. Counts are isolated to worker names
    and true task context, so unrelated interrupt or softirq calls do not
    consume a failure or alter controlled counts.
20. Every public entry completes exactly once on the successful path. Every
    injected entry or progress failure records one rollback and leaves no
    pending injection selection.

Testing
-------

``CONFIG_RCU_GP_STATE_KUNIT_TEST`` registers the ``rcu-gp-state`` suite. It
contains five cases:

1. Completed and not-tracked cookie policy plus the deferred expedited
   completion precheck.
2. All fifteen native entries, entry observation, and post-call state.
3. One entry failure for every production entry, with the expected error,
   entry count, zero complete count, and no retained selection.
4. One progress failure and rollback for every production entry, followed by
   a retry through the same entry. No test dereferences an uninitialized
   fixture or retains a node or expedited poll lock.
5. Four concurrent worker threads, four iterations per worker, and exact
   entry and completion counts for the ordinary polled start. The bypass is
   restricted to the ``rcu-gp-test-`` names and true task context.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4. The eight starts select 40 cases.
All 40 pass with no failure, skip, or diagnostic report.

The Native SMP4 adjacent matrix selects eight built suites covering RCU
callbacks, RCU wait, file-descriptor RCU state, per-CPU reference counts,
closures, worker-pool lifecycle, work-item lifecycle, and completions. The
eight starts select 60 cases. All 60 pass with no failure, skip, or diagnostic
report.

Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
SMP4 starts reach only the expected missing-root-filesystem panic. KUnit
stays disabled in those final images. The focused, adjacent, and diagnostic
final logs contain no unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, lock dependency complaint, or call trace.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production pass ``LLVM=1 W=1`` builds. KASAN and KASAN Native
build with ``KCFLAGS=-Wframe-larger-than=4096`` and add no package compiler
warning.

The object audit reports all fifteen production entries only in Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects. Their C objects
retain 37 matching helpers and zero production-entry definitions. Fallback,
KASAN, and C-only objects retain all fifteen C production definitions, zero
package helpers, and no Rust production entry.

All eight images preserve the original export classes. Every production
entry remains an ``EXPORT_SYMBOL_GPL`` export. Rust generates no automatic
export for an entry, helper, or KUnit control. KUnit builds expose nine Rust
test symbols under ``rust_rcu_gp_state_test_``; Production and the other
KUnit-disabled builds expose none. The KUnit object is present only in
Native, KASAN Native, KCSAN, and PREEMPT_RT.

An external GPL module references all fifteen production entries and builds
successfully against Native, Fallback, and Production. Modpost resolves all
fifteen symbols through their GPL exports. The temporary probe directory is
removed after the evidence logs are written.

Disassembly is nonempty for every entry. The Native instruction counts for
the fifteen entries in entry-list order are 58, 47, 51, 55, 67, 83, 66, 74,
52, 71, 71, 75, 94, 52, and 71. Native counts include KUnit
failure-injection hooks. Production counts are 20, 5, 5, 17, 21, 29, 15, 35,
27, 53, 36, 26, 39, 10, and 35. Fallback counts are 96, 5, 8, 14, 12, 13, 12,
24, 10, 21, 526, 45, 13, 10, and 21.

Scoped Rustfmt, Native and Production Clippy, Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, and ``git diff --check`` pass.
