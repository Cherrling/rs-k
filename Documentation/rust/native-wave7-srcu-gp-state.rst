.. SPDX-License-Identifier: GPL-2.0

Wave 7 native Tree SRCU grace-period state
==========================================

Scope
-----

This package closes the ordinary and expedited Tree SRCU grace-period
synchronize, snapshot, start, poll, expedited-current, and batch-query
boundary. ``CONFIG_RUST_SRCU_GP_STATE`` selects direct Rust definitions for a
Tree SRCU build. Disabling that option restores the complete C
implementations. C-only builds disable every Rust migration option.

Rust directly defines these seven production entries:

* ``synchronize_srcu_expedited()``
* ``synchronize_srcu()``
* ``get_state_synchronize_srcu()``
* ``start_poll_synchronize_srcu()``
* ``poll_state_synchronize_srcu()``
* ``srcu_expedite_current()``
* ``srcu_batches_completed()``

Rust ownership
--------------

``rust/kernel/srcu_gp_state.rs`` defines the production entries with their
original signatures. Rust owns read-side and scheduler checks, ordinary and
expedited policy selection, scheduler-inactive vacuous handling, sequence
snapshots, completed-cookie policy, completion decisions, barrier placement,
synchronous callback lifecycle selection, per-CPU requested-sequence update
and rollback, funnel handoff, expedited-current three-state transitions,
callback queue selection, migration-guard release order, and final results.

C retains SRCU reader-index counters and scans, sequence arithmetic, per-CPU
and node layouts, read-side guards, per-CPU locks and IRQ state, callback
lists, stack completion and RCU-head state, workqueues, timers, read-side lock
maps, lockdep diagnostics, memory barriers, kernel diagnostics, and the
complete fallback definitions.

Retained C boundary
-------------------

The C boundary contains 32 helpers in ``include/linux/srcu-gp-state-rust.h``.
The helper prefix is ``rust_helper_srcu_gp_``. Every helper is enabled only
with ``CONFIG_RUST_SRCU_GP_STATE`` and provides one layout operation, sequence
query, barrier, lock operation, reader guard, callback ABI, work primitive,
or diagnostic.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Policy, scheduler, initialization, and read-side checks
     - C normal and expedited policy, scheduler activation, SRCU
       initialization, and lockdep maps
     - Retained policy and lockdep state supply classification values. Rust
       owns ordinary-policy precedence, scheduler-inactive completion, the
       initialization call order, and the initial reader-side diagnostic.
     - policy, all entries, failure matrix, and PREEMPT_RT lockdep.
   * - Sequence snapshots, completion tests, barriers, and batch reads
     - C SRCU grace-period sequence storage, sequence arithmetic, RCU
       barriers, and read-once access
     - Sequence arithmetic, full memory barriers, and underlying sequence
       reads use retained ownership. Rust owns snapshot timing, completed
       cookie handling, completion decisions, barrier placement, and final
       result conversion.
     - policy, snapshots, polled entries, failure matrix, KASAN Native,
       KCSAN, and disassembly.
   * - Synchronous callback lifecycle and stack-head state
     - C completion and on-stack RCU-head layout, callback publication,
       callback wait, and stack-head lifetime
     - Completion initialization, callback enqueue, completion wait, and
       stack-head teardown use retained callback ownership. Rust owns when
       the lifecycle starts, failure cleanup before progress, callback
       execution policy, final barrier, and completion accounting.
     - synchronize entries, progress failure, rollback, four-worker
       concurrency, and PREEMPT_RT lockdep.
   * - Per-CPU request, node lock, reader guard, and funnel state
     - C SRCU per-CPU data, CPU readiness, boot-CPU selection, RCU-node lock
       and IRQ state, NMI-safe reader index, requested sequence, and funnel
       publication
     - Per-CPU selection, IRQ state, node locking, reader protection, and
       funnel publication use retained concurrency ownership. Rust owns the
       snapshot and compare order, whether the requested sequence changes,
       rollback restoration, unlock order, and funnel selection.
     - start-poll entry, failure matrix, rollback, four-worker concurrency,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Expedited-current state, migration guard, lock, and callback state
     - C per-CPU expedited-current field, migration guard, RCU-node lock and
       IRQ state, expedited callback publication, and unexpected-state
       diagnostic
     - The state field, per-CPU lock, migration guard, and callback ABI use
       retained per-CPU ownership. Rust owns IDLE, PENDING, and REPOST
       transitions, whether a callback is needed, unexpected-state handling,
       failure restoration, unlock order, and migration release.
     - expedited-current entry, failure matrix, rollback, four-worker
       concurrency, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Direct symbols, configuration, and test controls
     - Rust entry module with C declarations, metadata, fallback bodies, and
       KUnit controls
     - All seven production entries are defined in Rust. C retains complete
       fallback and C-only implementations, 32 helpers, and two KUnit-only
       controls. Every original GPL export remains unchanged.
     - eight builds, object and helper audits, three disassemblies, export
       checks, external-module probes, and KUnit process isolation.

Two KUnit-only C controls, ``rust_srcu_gp_state_test_active()`` and
``rust_srcu_gp_state_test_flush()``, use the test prefix but stay outside
the production helper prefix. The active selector requires true task context
and recognizes only ``kunit_try_catch`` and ``srcu-gp-test-`` worker names.

Risk: A policy defect can skip expedited selection or mis-handle a
scheduler-inactive caller. A sequence defect can read the snapshot after a
requested-sequence update, return a stale cookie, or omit a required barrier.
A synchronous callback defect can publish work before stack state is ready,
skip the final barrier, or retain stack state after failure. A start defect
can select the wrong per-CPU data, update the requested sequence out of
order, omit funnel publication, or leak a node lock or reader index on
rollback. An expedited-current defect can choose the wrong transition, queue
twice, leave migration disabled, or clear restored state. A test-control
defect can observe unrelated softirq or interrupt callers.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all seven entries, the 32
helpers and two KUnit controls are the complete new C boundary, all GPL
exports remain unchanged, Fallback and C-only retain complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Ordering and invariants
-----------------------

1. An entry failure returns before retained SRCU state, locks, barriers, or
   sequence comparisons are read. A progress failure performs its recorded
   rollback before the entry completes.
2. ``synchronize_srcu_expedited()`` checks the entry failure point, reads the
   retained normal-policy decision, and enters the shared synchronous core.
3. The synchronous core first checks the read-side contract. A
   scheduler-inactive caller completes without initialization, callback
   publication, waiting, or a final barrier.
4. An active synchronous caller permits sleeping, validates initialization,
   initializes completion and on-stack callback state, and tests its progress
   failure point before publication.
5. A synchronous progress failure tears down the unpublished stack state
   and records one rollback. The public entry records completion only when
   the core returns success.
6. A successful synchronous path publishes one retained callback, waits for
   completion, tears down the stack state, and emits the final full barrier.
7. ``synchronize_srcu()`` checks both early failure points, combines the
   retained idle heuristic with retained global expedited policy, and calls
   the public Rust expedited entry when either requests expedition.
8. The ordinary synchronization path uses the shared core with normal
   callback policy. Both public synchronize entries complete exactly once on
   their successful paths.
9. ``get_state_synchronize_srcu()`` emits a full barrier after its failure
   checks and before taking the retained sequence snapshot.
10. ``poll_state_synchronize_srcu()`` accepts the completed cookie without a
    retained sequence comparison. It compares any other cookie, emits a full
    barrier only after completion, and returns the final boolean result.
11. ``start_poll_synchronize_srcu()`` validates initialization, enters an
    NMI-safe reader context, reads acquired size state, and selects either
    the current CPU or the boot CPU for retained per-CPU locking.
12. While the retained per-CPU lock is held, Rust snapshots the grace-period
    sequence before comparing it with the requested sequence. It advances
    the requested sequence only for a lower prior value.
13. A start progress failure restores an advanced requested sequence,
    releases the per-CPU lock, releases the reader index, and records one
    rollback. The public entry returns zero and does not record completion.
14. A successful start releases the per-CPU lock, publishes funnel state only
    when the requested sequence advanced, releases the reader index, and
    returns the original snapshot.
15. ``srcu_expedite_current()`` first disables migration, selects and locks
    current per-CPU state, and reads the retained three-state field.
16. IDLE advances to PENDING and requests one callback. PENDING advances to
    REPOST without a callback. REPOST or another value emits the established
    unexpected-state diagnostic without changing state.
17. An expedited-current progress failure restores a changed IDLE or PENDING
    state, releases the per-CPU lock, enables migration, and records one
    rollback. Success releases the lock, queues the selected callback, and
    enables migration.
18. ``srcu_batches_completed()`` reads the retained sequence only after its
    failure checks. Failure returns zero without completion. Four workers may
    run start, expedite, and synchronize operations concurrently without
    corrupting controlled counts.

Testing
-------

``CONFIG_SRCU_GP_STATE_KUNIT_TEST`` registers the ``srcu-gp-state`` suite.
The Rust build contains five cases:

1. Completed-cookie policy and the Rust completed-state policy.
2. All seven native entries and controlled entry observation.
3. One entry failure for every production entry, with zero completion count
   and no retained failure selection.
4. One progress failure and rollback for every production entry, followed by
   a successful retry through the same entry.
5. Four concurrent workers, four iterations per worker, and exact entry and
   completion counts for the ordinary polled start. Task-name and true-task
   checks isolate controlled calls from unrelated softirq callers.

The focused Rust matrix selects this suite on Native, KASAN Native, KCSAN,
and PREEMPT_RT with lockdep at SMP1 and SMP4. The eight starts select 40
cases. All 40 pass with no failure, skip, or diagnostic report.

The temporary KUnit configurations for Fallback and C-only each run the
three applicable cases at SMP1 and SMP4. All 12 cases pass. The suite
verifies the retained C entry set, completed-cookie policy, and four-worker
concurrency on both C paths. The final Fallback and C-only images disable
KUnit again.

The Native SMP4 adjacent matrix selects eight built suites covering RCU
callbacks, RCU wait, file-descriptor RCU state, per-CPU reference counts,
closures, worker-pool lifecycle, work-item lifecycle, and completions. The
eight starts select 60 cases. All 60 pass with no failure, skip, or
diagnostic report.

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

The object audit reports all seven production entries only in Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production Rust objects. Their C objects
retain 32 matching helpers and zero production-entry definitions. Fallback,
KASAN, and C-only objects retain all seven C production definitions, zero
package helpers, and no Rust production entry. C-only has no Rust object.

All eight images preserve the original export classes. Every production
entry remains an ``EXPORT_SYMBOL_GPL`` export. Rust generates no automatic
export for an entry, helper, or KUnit control. KUnit builds expose nine Rust
test symbols under ``rust_srcu_gp_state_test_`` plus two C test controls.
Production and the other KUnit-disabled builds expose none. The KUnit object
is present only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

An external GPL module references all seven production entries and builds
successfully against Native, Fallback, and Production. Modpost resolves all
seven symbols through their GPL exports. The temporary probe directory is
removed after the evidence logs are written.

Disassembly is nonempty for every entry. Native instruction counts for the
seven entries in entry-list order are 40, 63, 59, 118, 74, 120, and 58.
Native counts include KUnit failure-injection hooks. Production counts are
9, 21, 8, 54, 15, 40, and 3. Fallback counts are 9, 84, 11, 5, 15, 91, and
5.

Scoped Rustfmt, Native and Production Clippy, Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, and ``git diff --check`` pass.
