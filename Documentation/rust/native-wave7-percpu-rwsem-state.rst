.. SPDX-License-Identifier: GPL-2.0

Wave 7 native per-CPU rwsem state
=================================

Scope
-----

This package closes the per-CPU reader-writer semaphore initialization, free,
slow-path reader, read-status, and writer boundary.
``CONFIG_RUST_PERCPU_RWSEM_STATE`` depends on ``RUST`` and selects direct
Rust definitions for the retained C entry set.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.
The public inline fast paths remain in C.

Rust directly defines these seven production entries:

* ``__percpu_init_rwsem()``
* ``percpu_free_rwsem()``
* ``__percpu_down_read()``
* ``percpu_is_read_locked()``
* ``percpu_down_write()``
* ``percpu_up_write()``
* ``__percpu_up_read()``

Rust ownership
--------------

``rust/kernel/percpu_rwsem_state.rs`` defines the production entries with
their original signatures.
Rust owns reader and writer admission, contention waits, waiter selection,
reader draining, release ordering, rollback, and final results.
Rust also owns the retained waitqueue callback policy in
``rust_percpu_rwsem_wake_function``.

The inline fast paths ``percpu_down_read()``,
``percpu_down_read_freezable()``, ``percpu_down_read_trylock()``,
``percpu_up_read()``, and ``percpu_is_write_locked()`` remain C-owned.
An out-of-line replacement would change the public header and module ABI.
These fast paths use the same retained semaphore state and per-CPU counters.

Retained C boundary
-------------------

The C boundary contains 48 helpers in
``include/linux/percpu-rwsem-state-rust.h``.
The helper prefix is ``rust_helper_percpu_rwsem_``.
Every helper is enabled only with ``CONFIG_RUST_PERCPU_RWSEM_STATE``.
Each helper provides one layout access, primitive operation, callback ABI
operation, or diagnostic operation.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Semaphore layout, per-CPU counters, atomics, and memory barriers
     - C ``percpu_rw_semaphore`` layout, per-CPU allocation, per-CPU
       increments and decrements, atomic block operations, and memory barriers
     - Retained state and atomic access preserve the public layout and
       architecture memory ordering. Rust owns reader and writer admission,
       count balancing, and ordering decisions.
     - all entries, failure matrix, rollback, four workers, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - RCU synchronization, rcuwait, and initialization/free lifetime
     - C ``rcu_sync`` operations, retained writer wait owner, allocation and
       free, and initialization and teardown primitives
     - The retained readers-slow synchronization and wait-owner lifetime
       preserve RCU and scheduler integration. Rust owns initialization
       order, teardown decisions, writer waits, retry decisions, and rollback.
     - initialization, free, writer, rollback, four workers, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and external-module ABI.
   * - Waitqueue layouts, waiter insertion, callback ABI, and task wakeup
     - C waitqueue head and entry layouts, list insertion, task references,
       waitqueue locking, wake selection, and scheduler wakeup
     - Retained waitqueue and task operations preserve the callback ABI and
       wake light-schedule publication. Rust owns FIFO admission, waiter kind,
       callback result, removal order, and wait-loop termination.
     - all entries, failure matrix, rollback, four workers, KASAN Native,
       KCSAN, and PREEMPT_RT lockdep.
   * - Scheduler state, scheduling, preemption, lockdep, and tracing
     - C task state, scheduling, preemption assertions, lockdep maps and
       acquisition records, and contention tracepoints
     - Retained scheduler and lockdep primitives preserve lock ownership and
       trace ABI. Rust owns when these primitives run, their order, and all
       corresponding rollback paths.
     - PREEMPT_RT lockdep, failure matrix, rollback, four workers, and
       disassembly.
   * - Writer admission, reader draining, release, and rollback transitions
     - Rust entry state machine over C ``rcu_sync``, atomic block, per-CPU
       counters, rcuwait, and waitqueue primitives
     - Rust owns writer serialization, reader draining, writer-writer
       contention, release order, rollback, and final results. The retained C
       primitives supply the observable state changes and wake effects.
     - initialization, free, reader, writer, release, failure matrix,
       rollback, four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Direct symbols, Kconfig, 48 helpers, wake callback, and KUnit controls
     - Rust entry module with C declarations, metadata, complete fallback
       bodies, one Rust callback entry, and two C KUnit-only controls
     - Rust directly defines all seven production entries. C keeps complete
       fallback and C-only implementations, 48 helpers, and two KUnit-only
       controls. All seven entries remain GPL exports.
     - eight builds, object and helper audits, disassembly, export checks,
       external-module probes, and KUnit isolation.

The retained Rust callback ``rust_percpu_rwsem_wake_function`` preserves the
retained ``wait_queue_entry::func`` ABI and stays outside the helper prefix.
Two C KUnit-only controls, ``rust_percpu_rwsem_state_test_active()`` and
``rust_percpu_rwsem_state_test_flush()``, use the test prefix but stay outside
the helper prefix and production entries.
The active selector requires true task context and recognizes only
``kunit_try_catch`` and ``percpu-rwsem-`` worker names.

Risk
----

An admission defect can publish a reader or writer without a balanced
counter, omit the block transition, or grant the wrong waiter kind.
A wait defect can corrupt the waitqueue order, pair the waiter store and load
incorrectly, or sleep after admission.
A writer defect can drain readers before RCU synchronization, wake a writer
before block release, or omit a matching ``rcu_sync`` exit.
A release defect can clear the block flag before a trace or lockdep action,
release a reader on the wrong CPU, or skip the writer wake.
A rollback defect can drop a reader contribution twice or clear writer
ownership without restoring lockdep, synchronization, and waitqueue state.
A test-control defect can observe unrelated task callers and corrupt failure
injection.

Exit condition
--------------

Remove a row when Rust can own the named layout or primitive without an opaque
projection or unguarded shared access.
This package exits only when Native and Production directly define all seven
entries.
C must retain exactly 48 helpers, one waitqueue callback entry, and two KUnit
controls as the complete new boundary.
All seven GPL exports must keep their original class.
Fallback and C-only must retain complete implementations.
The symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation,
and Production-boot gates must pass.

Ordering and invariants
-----------------------

1. An entry failure returns before retained semaphore state is read or
   changed.
2. Initialization allocates the per-CPU counter before publishing any retained
   synchronization, wait, or block state.
3. An initialization progress failure destroys the RCU synchronization state,
   frees the counter, clears the pointer, and restores empty retained fields.
4. Initialization publishes optional lockdep metadata only after all other
   state is valid.
5. A free on zero-initialized storage completes without touching the RCU
   synchronization state or counter.
6. A free progress failure preserves the allocated counter and initialized
   synchronization state for a retry.
7. A reader increments its per-CPU counter under disabled preemption, performs
   the retained full barrier, and observes the block flag with acquire order.
8. A failed reader fast admission decrements on the same CPU and wakes the
   retained writer wait owner.
9. A blocking reader disables the fast-path preemption, traces contention,
   waits through the retained queue, restores preemption, and closes tracing.
10. A reader progress failure releases one acquired reader contribution before
    recording rollback.
11. A read-status query observes the per-CPU sum and block flag before
    returning the retained combined result.
12. A writer enters retained RCU synchronization before setting the block
    flag, waits for writer exclusion, then drains active readers.
13. A writer progress failure restores synchronization and lockdep state
    before releasing the block flag and waking the retained queue.
14. Writer release records lockdep and contention decisions before clearing
    the block flag, waking the queue, and exiting RCU synchronization.
15. Reader release asserts disabled preemption, traces only for an active
    writer, orders the decrement before writer observation, and wakes the
    writer.
16. The retained callback grants a waiter only after its kind-specific
    acquisition, removes the entry, release-publishes its private field, and
    returns the retained reader-or-writer wake count.
17. Four workers can acquire and release writers and slow-path readers
    concurrently without corrupting controlled counts.

Testing
-------

``CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST`` registers the ``percpu-rwsem-state``
suite. The native Rust build contains five cases:

1. Read, write, status, and lifecycle policy.
2. All seven native entries and controlled entry observation.
3. One entry failure for every production entry, with zero completed entries
   and no retained state change.
4. One progress failure and rollback for every production entry, followed by
   a successful retry through the same entry.
5. Four concurrent workers, four iterations per worker, and exact slow-path
   reader and writer counts.

The failure and rollback cases pair direct slow-path reader operations with
direct read release. Matching low-level cleanup preserves the real lockdep
ownership and prevents an artificial unlock imbalance.

The focused Rust matrix selects this suite on Native, KASAN Native, KCSAN,
and PREEMPT_RT with lockdep at SMP1 and SMP4.
The eight starts select 40 cases.
All 40 pass with no failure, skip, or diagnostic report.

The temporary KUnit configurations for Fallback and C-only each run the three
applicable cases at SMP1 and SMP4.
All 12 cases pass.
The suite verifies the retained C entry set, policy, and four-worker
concurrency on both C paths.
The final Fallback and C-only images disable KUnit again.

The Native SMP4 adjacent matrix selects eight built suites covering RCU
callbacks, RCU wait, file-descriptor RCU state, per-CPU reference counts,
closures, worker-pool lifecycle, work-item lifecycle, and completions.
The eight starts select 60 cases.
All 60 pass with no failure, skip, or diagnostic report.

Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
SMP4 starts reach only the expected missing-root-filesystem panic.
KUnit stays disabled in those final images.
The focused, adjacent, and diagnostic final logs contain no unexpected
``BUG``, warning, Oops, KASAN report, KCSAN report, lock dependency complaint,
or call trace.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production pass ``LLVM=1 W=1`` builds.
The final build class images are Native ``#155``, Fallback ``#83``, C-only
``#78``, KASAN ``#71``, KASAN Native ``#77``, KCSAN ``#77``, PREEMPT_RT
``#76``, and Production ``#83``.
Final logs contain only the ignored generated
``Documentation/.renames.txt`` warning.

The object audit reports all seven production entries only in Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain 48 matching helpers and zero production-entry
definitions.
Fallback, KASAN, and C-only C objects retain all seven production definitions,
zero package helpers, and no Rust production entry.
C-only has no Rust object.

All eight images preserve the original export class.
All seven entries remain GPL exports.
Rust generates no automatic export for an entry, helper, callback, or KUnit
control.

KUnit builds expose eight Rust test symbols under
``rust_percpu_rwsem_state_test_`` plus two C test controls.
Production and the other KUnit-disabled builds expose no package test symbols.
The KUnit object is present only in Native, KASAN Native, KCSAN, and
PREEMPT_RT.

An external GPL module references all seven exported production entries and
builds successfully against Native, Fallback, and Production.
Modpost resolves all seven symbols through their GPL exports.
The temporary probe directory is removed after the evidence logs are written.

Disassembly is nonempty for every entry.
Native instruction counts for the seven entries in entry-list order are 92,
68, 88, 66, 134, 66, and 64.
Native counts include KUnit failure-injection hooks.
Production counts are 29, 15, 41, 18, 46, 20, and 19.
Fallback counts are 29, 12, 75, 34, 120, 39, and 34.

Scoped Rustfmt, Native and Production Clippy, explicit Rustdoc, focused
Sphinx, changed-hunk clang-format, strict checkpatch, and ``git diff --check``
pass.

Review conditions
-----------------

* Reopen when a direct caller needs a primitive outside the current 48-helper
  boundary. Update the record and rerun export, symbol, and ABI checks.
* Reopen when the inline fast paths, semaphore layout, per-CPU counters,
  ``rcu_sync``, ``rcuwait``, waitqueue ABI, scheduler state, lockdep, tracing,
  or export metadata change. Rerun all eight builds and the full KUnit
  matrices.
* Reopen when Kconfig dependencies, C fallback, C-only, PREEMPT_RT, KASAN, or
  KCSAN behavior changes. Prove that object ownership and export classes remain
  unchanged.
