.. SPDX-License-Identifier: GPL-2.0

Wave 8 native scheduler affinity-change state
=============================================

Scope
-----

This package owns the complete CPU-affinity change producer through mask
publication, destination selection, pending request installation or reuse,
CPU-stopper reservation, synchronous completion, reference release, injected
failure rollback, and final scheduler-lock release. The accepted Wave 7 task
migration package remains the frozen consumer: it interprets the installed
pending and performs the CPU-stopper move or wake action. This package does
not reopen ``migration_cpu_stop()`` or ``select_fallback_rq()``.

Rust directly defines four production entries in
``rust/kernel/sched_affinity_change.rs``. The complete original C bodies
remain guarded and independently buildable.

``CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE`` depends on ``RUST``,
``SMP``, and the frozen scheduler priority-change implementation, and
defaults to enabled. ``CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST``
depends on ``KUNIT`` and defaults to ``KUNIT_ALL_TESTS``.

Production entries
------------------

Rust directly defines these four production entries:

* ``__set_cpus_allowed_ptr()`` -- acquires the task pi lock and matching
  runqueue lock, intersects an ordinary request with the task's user-mask
  restriction when required, and enters the locked transaction. It is
  unexported.
* ``__set_cpus_allowed_ptr_locked()`` -- selects the possible, active, or
  online CPU mask from the stable task type and migrate-disable state;
  validates possible CPUs and ``SCA_CHECK`` restrictions; handles equal-mask
  and migrate-disabled no-op or busy paths; chooses the distributed
  destination; snapshots and publishes the mask through the scheduler-class
  callback and frozen scheduler-change adapter; and owns failure rollback.
  It is unexported.
* ``set_cpus_allowed_ptr()`` -- constructs the ordinary zero-flag affinity
  context and enters the public internal transaction. It retains the
  GPL-only external-module export class.
* ``set_cpus_allowed_common()`` -- publishes a migration-pointer mask or an
  ordinary mask, allowed-CPU count, memory-manager affinity, and user-mask
  exchange through the scheduling-class callback contract. It is
  unexported.

No selected C entry tail-calls Rust. The complete C implementations in
``kernel/sched/core.c`` remain in guarded fallback regions. The
``EXPORT_SYMBOL_GPL(set_cpus_allowed_ptr)`` metadata remains outside those
regions. Rust export suppression prevents a duplicate GPL metadata record
while preserving the direct production definition.

State transitions
-----------------

``__set_cpus_allowed_ptr()`` locks the task and its current runqueue. When a
user CPU mask exists and the request carries neither ``SCA_USER`` nor either
migration flag, it intersects the requested mask with that user mask in the
runqueue scratch storage and substitutes the intersection for the context
mask. It then transfers both locks and their exact C storage to the direct
locked transaction.

The locked transaction samples the task and context once under both locks.
Kernel threads and migration-disabled tasks validate and choose destinations
from online CPUs; other tasks use active CPUs. A non-kernel request must be a
subset of the task's possible-CPU mask. ``SCA_CHECK`` rejects
``PF_NO_SETAFFINITY``. An ordinary equal mask returns after the required
user-mask exchange, and a migration-disabled current task requesting a mask
that excludes its running CPU reports ``-EBUSY`` without publishing.
The distributed destination choice must name a CPU below ``nr_cpu_ids``.

Rust snapshots the current mask, pointer choices, user-mask pointer, and
allowed-CPU count before publishing. Publication enters the C
``do_set_cpus_allowed()`` adapter, which invokes the selected scheduling
class and therefore the frozen priority-change transaction and the direct
``set_cpus_allowed_common()`` entry. Rust confirms the context state still
held by the original caller and then owns every producer action until both
locks are released.

When the published mask still permits the task's current CPU, or a task is
the current donor without being current, the transaction reaches its
immediate path. A matching push marker and available push slot retain one
task reference and queue the frozen push stopper after unlock. An existing
pending without stop work is removed and completed after the locks drop.

Otherwise, an ordinary or migrate-disable request creates the first pending
or reuses the installed one. Creation initializes one reference, completion
state, task, destination, and self pointer, then installs the pending under
the task pi lock. Reuse increments its reference and publishes the latest
destination. Both fields cross the same task pi lock, so a frozen
CPU-stopper consumer observes only stable pending content.

If the task is on CPU or is waking, the producer reserves the single
CPU-stopper slot, clears a migration-enable push marker when present, drops
both locks under the original stop-machine sequencing, and queues the frozen
``migration_cpu_stop()`` entry only when this transaction owns the
reservation. Migration-enable callers return after delivery. Other callers
wait for completion.

For a non-running, non-waking task that is not migration-disabled, Rust moves
a queued task to the destination through the retained runqueue-lock-transfer
primitive, removes pending state when no stop is reserved, drops the
transferred locks, and completes the pending. A sleeping or unqueued task
keeps its pending for the frozen wake consumer to interpret. Every caller
that acquired a reference observes completion and decrements that reference.
The owner that created the stack-owned pending then waits until all later
callers have released their references before returning. The original
missing-pending and retained-stop diagnostics remain one-shot C boundaries.

Three Native-only failure points occur:

1. after validation and destination choice but before any affinity field is
   published;
2. after mask publication but before pending installation or immediate
   action;
3. after creating and installing a new pending but before any stopper can
   observe it.

Admission failure changes no visible affinity state and performs no rollback.
Publication and pending-installation failure restore the snapshot through
the same scheduler-class callback contract, clear pending state while both
locks still serialize it, and release both locks. A clean retry succeeds
after each failure. Production paths compile out the failure selectors and
counters.

Ownership and concurrency
-------------------------

C retains ``task_struct``, ``rq``, private ``rq_flags``,
``affinity_context``, ``gtask`` migration fields, ``set_affinity_pending``,
``migration_arg``, completion, refcount, CPU-stopper, and cpumask storage.
The package header defines complete Rust-visible bridge layouts for private
runqueue flags, affinity context, pending storage, and snapshots. The
scheduler core verifies total size and every published field offset against
the corresponding private C types with compile-time assertions.

The task pi lock serializes one task's installed pending pointer, destination
updates, retirement, and completion window. The matching task runqueue lock
stabilizes task type, CPU location, on-CPU, waking, queued, donor, push, and
migration state. Only the runqueue move primitive transfers the held lock
from the source runqueue to the destination; Rust passes its exact storage
through the complete bridge and releases the final transferred lock.

The installed pending is shared by later affinity requests. Its reference
count owns the lifetime of the first caller's Rust stack storage until all
later callers have observed completion and decremented. The completion waits
until stop, move, wake, and lock release ordering has reached the same point
as the original scheduler. Distinct tasks in distinct pi/runqueue lock
domains can execute affinity changes concurrently while sharing read-only CPU
masks, callbacks, and diagnostics.

Rust introduces no hidden lock, atomic publication, CPU-stopper sequencing,
or extended critical section. It uses atomics only for Native KUnit stage
counters, failure selection, and observation. The bridge layouts have no
field access beyond the statically verified projection helpers.

The frozen Wave 7 migration consumer remains unchanged. It owns selection of
the queued-move, waking, retry, completion, and fallback actions, the
interpretation of the pending request, and the frozen
``select_fallback_rq()`` entry. The producer owns when a valid production
request installs, updates, reserves, completes, or removes that shared ABI;
it does not reinterpret or execute the migration-stop action.

Retained helpers
----------------

C retains exactly 35 helpers with the prefix
``rust_helper_sched_affinity_``. Declarations are in
``include/linux/sched-affinity-change-state-rust.h`` and definitions are in
``kernel/sched/core.c``:

* task, context, valid-mask-source, task-state, snapshot, affinity-context,
  mask, and migration-flag projections or publication operations (10
  helpers);
* user-mask intersection, mask subset and equality predicates, task-mask CPU
  membership, and distributed destination choice (5 helpers);
* task/runqueue lock and unlock plus the queued-task lock-transfer move
  (3 helpers);
* push-reference entry, immediate unlock/push delivery, and reserved stop
  unlock/delivery (3 helpers);
* pending initialization, installation, destination update, stop-reservation
  inspection and setting, removal, completion, wait, reference decrement,
  reference wake, and owner reference wait (11 helpers);
* the original migrate-disabled, missing-pending, and retained-stop
  diagnostics (3 helpers).

Each helper has one narrow retained owner, is unexported, performs no
selected producer decision, and contains no tail-call into a selected entry.
The five Native controls use the distinct prefix
``rust_sched_affinity_test_`` and are not helpers.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, Native
adjacent, RT adjacent, and RT-group direct roles compile the Rust producer.
Native, KASAN Native, KCSAN, Native adjacent, RT adjacent, and RT-group
KUnit roles contain the five Rust controls. Those test-enabled direct roles
reference all 35 retained helpers. Production and the formal RT non-test
role compile out the failure-only rollback path, so their Rust objects
reference 34 helpers while their C objects still declare and define all 35.

With ``CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE`` disabled, all four original
C bodies remain complete. C-only disables ``CONFIG_RUST`` and builds the same
implementations independently. The no-affinity-change role keeps the frozen
Rust kernel and earlier scheduler natives, disables this package, and proves
that no selected production definition, helper, or control leaks into Rust.
Fallback, C-only, KASAN fallback, and the focused inverse roles execute the
complete C implementation.

Focused and adjacent tests
--------------------------

The focused suite is ``sched-affinity-change-state`` in
``lib/tests/test_sched_affinity_change.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=sched-affinity-change-state
   kunit.filter_glob=sched-affinity-change-state.sched_affinity_test_public_lifecycle
   kunit.filter_glob=sched-affinity-change-state.sched_affinity_test_validation_state
   kunit.filter_glob=sched-affinity-change-state.sched_affinity_test_migration_disable_state
   kunit.filter_glob=sched-affinity-change-state.sched_affinity_test_sleeping_target_state
   kunit.filter_glob=sched-affinity-change-state.sched_affinity_test_failure_rollback
   kunit.filter_glob=sched-affinity-change-state.sched_affinity_test_concurrent_four_workers

Direct roles run all six cases. Fallback-test, C-only-test, and KASAN-test
run the four shared cases through the complete C implementation. The public
case changes the current task to its current CPU and back, checks the mask,
allowed-CPU count, and pointer class, and restores its original mask. The
validation case rejects an empty mask without changing the current task's
mask, pointer, or count.

The migration-disable case exercises the pointer form of the update while
migration is disabled and verifies restoration after the outer
migrate-enable. The sleeping-target case starts a real kthread, moves its
affinity to another online CPU while it sleeps, restores the original mask,
and checks the queued direct-move, completion, and release sequence in Native
roles. On SMP1, requests that stay on the only online CPU correctly take the
validated no-op path; the migration-dependent failure and four-worker cases
skip.

The Native-only rollback case selects a requested one-CPU mask that excludes
the task's current CPU separately for each admitted failure point. Admission
failure verifies unchanged visible state and no rollback. Publication and
pending-installation failures verify unchanged mask, pointer, count, and
current CPU, exactly one consumed failure, one rollback stage, a clean retry,
and restoration of the original mask.

The Native-only concurrency case starts four isolated worker threads. Each
performs eight affinity changes on the same sleeping target, records any
negative return code and failed CPU, and releases the target before stopping
all threads. The case passes only at SMP4 and skips at SMP1, where four
concurrent workers are unavailable.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=sched_wake
   kunit.filter_glob=sched_uclamp
   kunit.filter_glob=sched_cfs_bandwidth
   kunit.filter_glob=sched_rt_place_pick
   kunit.filter_glob=sched_numa_hotplug
   kunit.filter_glob=sched_stop_state

They cover wake and migration placement, utilization clamping, CFS bandwidth,
real-time placement and pickup, NUMA hotplug masks and worker queries, and
the stop-task state machine that consumes CPU affinity. The adjacent matrix
runs active suites through Native, Fallback, C-only, KASAN, and real
PREEMPT_RT with lockdep at SMP1 and SMP4.

Exports and external-module ABI
-------------------------------

``set_cpus_allowed_ptr`` retains its GPL-only export class in Native,
Fallback, C-only, and Production. ``__set_cpus_allowed_ptr``,
``__set_cpus_allowed_ptr_locked``, ``set_cpus_allowed_common``, all 35
helpers, and all five Native controls remain unexported. The retained
ordinary ``set_user_nice`` and GPL-only ``set_cpus_allowed_ptr`` symbols
independently check both external-module license classes.

External GPL and proprietary module probes cover ordinary access, GPL-only
rejection, unresolved references to all three selected internal entries,
every retained helper, every Native control, and compilation of the shared
scheduler and bridge layouts. The probes pass in Native, Fallback, C-only,
and Production.

Validation
----------

All 15 build roles pass ``LLVM=1 W=1`` with zero compiler diagnostics.
The focused matrix passes 18 starts, selecting 96 cases with 84 passes and
12 expected SMP1 skips. The exact-selector matrix passes 22 starts and
36 selected-case instances. All 60 adjacent SMP1/SMP4 starts pass, ten
startup frames reach only the expected missing-root panic, and strict frame
restoration passes 11 roles and 27 objects with configuration and object
bytes identical to the archive. Ownership and helper/adapter audits, linked
disassembly of the eight direct roles, 48 external-module ABI probes, and all
seven negative package gates pass.

Native and Production Clippy and rustdoc are clean, with restored Rust
objects byte-identical. Rustfmt, changed-hunk formatting, strict checkpatch,
``git diff --check``, and commit-email checks pass. Focused Sphinx runs with
``SPHINXDIRS=rust`` and ``-W --keep-going``; only the two pre-existing
cross-subproject ``ref.doc`` and ``ref.ref`` warnings for
``../process/kernel-docs`` and ``getting_llvm`` are suppressed, so any new
warning in this package remains fatal. The complete results are recorded in
the E3 package checkpoint and gate evidence.

Risk: Treating private ``rq_flags`` or stack-owned pending storage as an
incomplete Rust type can overwrite stack state, corrupt saved interrupt or
lockdep state, queue a dangling completion, or make a waiter hang. A lock or
publish-order defect can change affinity without both scheduler locks,
intersect a user mask in the wrong place, publish a partial mask, or release
the wrong runqueue after a lock transfer. A pending defect can install twice,
lose a later destination update, complete before stop work, decrement the
wrong reference, or return while another caller still uses stack storage.
An export or fallback defect can expose an entry, helper, or control, change
the GPL-only class, omit a C body, or reintroduce a C tail-call adapter.

Exit condition: Remove a retained boundary only when Rust can own its named
scheduler layout, pi or runqueue lock state, mask source or predicate,
completion or reference lifetime, CPU-stopper contract, frozen consumer ABI,
or export metadata without changing layout, lock order, interrupt and lockdep
restoration, publication order, stop reservation, completion, rollback,
concurrency, or external-module ABI. The package exits only after all four
entries are direct Rust definitions, C retains exactly 35 narrow helpers,
complete Fallback and C-only paths remain, and every build, focused,
failure, concurrency, adjacent, startup, strict-frame, ownership,
disassembly, external-module ABI, negative-gate, lint, documentation, and
package check passes.
