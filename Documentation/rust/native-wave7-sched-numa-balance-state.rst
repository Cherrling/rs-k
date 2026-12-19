.. SPDX-License-Identifier: GPL-2.0

Wave 7 native scheduler NUMA balancing state
============================================

Scope
-----

This package closes NUMA fault admission and accounting, task and group
placement, preferred-node migration, memory-promotion decisions, scan-period
adaptation, periodic address-space scanning, task initialization, scheduler
tick handling, and the public no-NUMA fallback interface.
``CONFIG_RUST_SCHED_NUMA_BALANCE_STATE`` depends on ``RUST`` and ``SMP``.
It selects direct Rust definitions for 13 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 13 production entries:

* ``account_numa_enqueue()``
* ``account_numa_dequeue()``
* ``task_numa_group_id()``
* ``should_numa_migrate_memory()``
* ``task_numa_migrate()``
* ``numa_migrate_preferred()``
* ``task_numa_placement()``
* ``task_numa_free()``
* ``task_numa_fault()``
* ``task_numa_work()``
* ``init_numa_balancing()``
* ``task_tick_numa()``
* ``update_scan_period()``

When ``CONFIG_NUMA_BALANCING`` is disabled, Rust directly defines the same 13
entries with their normal no-op behavior.
The PREEMPT_RT configuration automatically disables NUMA balancing.
Rust therefore retains all 13 direct definitions while its NUMA helper
boundary is inactive.
All 13 entries remain unexported.
The package adds no module export.

Rust also directly defines two unexported adjacent load-balance policy entries
``rust_sched_numa_task_weight()`` and ``rust_sched_numa_group_weight()``.
The fair scheduler uses them during task migration selection.
Both entries remain unexported and stay outside the 13-entry gate count and
production helper count.

Rust ownership
--------------

``rust/kernel/sched_numa_balance_state.rs`` holds the direct implementations
with their original signatures.
Rust owns fault admission, fault accounting, task and group placement,
preferred-node migration, memory hint decisions, scan-period adaptation,
periodic VMA scanning, initialization, tick scheduling, failure injection,
rollback, and completion ordering.
No public C entry uses a tail call into Rust.

Entry admission and fallback order
----------------------------------

Every direct entry records admission before it consumes an armed failure
point.
An admission failure records rollback and returns the original safe value.
A progress failure records rollback before any caller state changes.
Successful work records completion separately from rollback.
Production and other non-KUnit builds compile the observation operations to
empty operations.

The complete no-NUMA fallback enters the same admission and progress order.
The fallback ignores its pointers and scalar arguments.
The 13 paired behavior groups are:

* Enqueue and dequeue runqueue accounting.
* Group identifier lookup.
* Memory-migration admission.
* Task migration and preferred-node retry.
* Placement and freeing.
* Fault accounting and periodic work.
* Initialization, tick handling, and scan-period update.

Fault accounting and NUMA-group lifecycle
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

``task_numa_fault()`` first checks the retained static branch and the current
task's address space.
It rejects non-top-tier memory when memory tiering is disabled, when the
encoded CPU prefix is invalid, and when the required condition does not hold.
It allocates the four-region, per-node fault array only after a valid fault
passes those checks.
Allocation initializes the task fault total and locality counters together.

Fault classification uses the first-CPU-prefix sentinel before it compares the
encoded CPU and PID with the current task.
A non-private fault without ``TNF_NO_GROUP`` can join or form a shared NUMA
group.
A shared group uses the helper's active-node predicate when both CPU and
memory nodes remain active.

Group creation computes the exact flexible-array size from the retained
``numa_group`` layout.
The allocator supplies zeroed storage.
Rust initializes the reference count, intrusive lock, active-node count,
generation identifier, member count, total fault count, and every fault slot.
It publishes the new group only after those fields are complete.

Group joining compares member counts and then group addresses to choose the
retained group when two equal-sized groups meet.
The operation enters scheduler RCU before it reads the destination task and
destination group.
The receiving group receives one reference only after validation succeeds.
The task address space and the ``TNF_SHARED`` flag determine whether a join
is allowed.
The caller receives the private-fault result even when the join does not
complete.

The group merge acquires both intrusive locks with interrupts disabled.
The lower group address receives the first lock.
The second lock uses the nested lock class.
Rust transfers every task fault slot, the total fault count, and one member
from the old group to the target group.
It releases the old group lock before the target group lock.
It publishes the target group pointer before it drops the old reference.
A zero reference schedules the retained RCU free operation.

``task_numa_free()`` subtracts the task's complete fault vector and total from
its group under the original interrupt-safe lock.
It clears and releases the group pointer before it drops the group reference.
Final task release clears the fault pointer and frees the array once.
Non-final release keeps the array and clears the total and every fault slot.

After classification, a due migration retry runs placement before it retries
preferred-node migration.
Migrated and failed-migration flags update their distinct counters.
The remaining page count updates the memory and CPU buffered fault slots.
It also updates the selected locality counter, which feeds scan-period
adaptation.

Placement and migration
~~~~~~~~~~~~~~~~~~~~~~~

Task placement returns when the address-space scan generation has not changed.
It publishes that generation, recomputes the maximum scan period, and
snapshots average runtime and period.
The current task's group lock protects every group-fault update.
Rust folds each buffered memory count into its stable half-corrected value.
It folds scaled CPU-buffer counts in the original integer width.
The buffers then clear in the same order as the reference implementation.
Every change updates the task and group totals and the retained footprint
operation.
The selected node is the maximum task or group fault count among online nodes.
Rust maps the result to a CPU node, updates group active-node state under the
group lock, unlocks the group, and maps the result to the group's preferred
node.
Rust publishes the preferred node only when faults exist and the selected
node changed.
Scan-period adaptation then consumes the two fault-type locality totals.

The two adjacent policy entries compute normalized task and group weights.
Direct topology returns a local-only result.
Glueless topology scales nearby-node faults by the configured distance ratio.
Backplane topology includes nodes below the supplied distance limit.
Both entries preserve the retained fault totals, distance rules, and integer
width.

``task_numa_migrate()`` builds one placement environment from the task CPU,
node, preferred node, and runqueue statistics.
It reads scheduler-domain imbalance policy under scheduler RCU.
A missing scheduler domain sets the preferred node to the source node and
returns ``-EINVAL``.
Rust scores the preferred node, then searches every possible node when the
preferred node has no usable CPU or the task group spans multiple active
nodes.
Backplane search refreshes source scores when distance changes.

For each candidate CPU, Rust rejects an active migration reservation and an
unrunnable task.
It excludes an exiting or kernel task from replacement.
An idle candidate can select a task-less move.
A replacement candidate compares group and task importance, load-balance
regret, idle CPU quality, preferred-node bias, and the original stop rules.
The search stores one task reference for a replacement task.
It clears the previous task reference and previous destination reservation
before it publishes the new destination.
Runqueue serialization prevents two searches from claiming the same
destination.

The final migration either moves the task to an idle CPU or swaps it with the
selected replacement task.
Rust clears the destination migration reservation after the retained
operation.
It emits the retained stick trace on failure and drops the replacement task
reference before returning.
The operation returns ``-EAGAIN`` when no destination CPU can make progress.

``numa_migrate_preferred()`` validates the preferred node and fault storage
first.
It sets the retry time to the minimum of one scheduler tick and one sixteenth
of the scan period in ticks.
It calls the complete migration search only when the task currently runs on a
different node.
The search repeats the same preference, task-reference, migration-reservation,
trace, and result ordering.

Memory-promotion decisions
~~~~~~~~~~~~~~~~~~~~~~~~~~

``should_numa_migrate_memory()`` rejects a destination node without memory.
For a folio with an access-time hint, Rust checks destination free space.
Sufficient space clears the adaptive threshold, increments the bypassed
rate-limit candidate counter, and admits migration.
Insufficient space adjusts the adaptive threshold, reads the folio access
latency, and applies the current threshold before the rate limit.
The configured page-width conversions preserve their original unsigned-width
evaluation before widening.

For an ordinary hint fault, Rust exchanges the folio CPU prefix with the
current destination prefix.
It rejects an invalid source prefix when tiering and top-tier memory do not
allow the fault.
The first fault and early scan cases admit a low-distance or current-task
fault.
A later fault requires a matching destination node.
A current-task prefix admits the fault.
A group fault decision compares destination and source CPU faults and then
the retained cross-products of CPU and memory faults.
The original active-node fraction and overflow semantics remain intact.

Scan-period and window selection
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

The scan-window calculation matches the original ``round_up()`` bit-mask
formula.
It preserves the unsigned-int page conversion width before it widens to
``unsigned long``.
The scan minimum combines the configured scan size, maximum window count,
and per-task memory-map RSS windows.
The scan maximum applies the group reference, shared, private, and total-fault
scaling rule before it clamps above the minimum.

Scan-period adaptation creates one complete plan before it updates the task.
Zero local and shared faults or any failed migration request a doubled period
limited by the task maximum, then update the address-space scan deadline.
Otherwise Rust computes local/remote and private/shared ratio slots from the
current period.
The selected slot lengthens or shortens the period and clamps it between the
task minimum and maximum.
The operation writes the new period, updates the address-space deadline only
when the plan requests it, and clears all three locality counters.

Periodic scanning and task lifecycle
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

``task_numa_work()`` snapshots ``jiffies``, execution runtime, and the task
address space before it runs callback checks.
It clears the intrusive callback work link and validates the task identity.
Rust exits for an exiting task and records the retained cpuset skip for a
single-node cpuset.
It installs an unset address-space scan deadline.
Rust returns until that deadline expires, installs a zero scan period from the
current address-space bounds, and advances the deadline with a compare-and-
exchange operation.
The node timestamp receives the retained two-tick staging amount.

The walk starts from the configured page budget and an eightfold virtual-page
budget.
It takes the address-space read trylock before it starts a VMA iterator from
the saved scan offset.
Rust increments and restarts the scan sequence when the first iterator pass
ends.
VMA state allocation uses compare-and-exchange ownership.
A losing allocation frees its candidate state before it advances the
iterator.
The winning state receives its scan start, next scan, active-PID reset time,
and previous scan sequence.

The walk records the retained skip traces for unsuitable, shared read-only,
inaccessible, delayed, inactive-PID, ignored-PID, and completed-sequence
VMAs.
It periodically shifts the active-PID pair under the read lock.
Rust protects each scan span through the retained page-table operation.
The page budget decreases only when the page-table operation reports updates.
The virtual-page budget always decreases by the scanned span.
Conditional rescheduling keeps long scans bounded.
If the first pass skips every VMA, Rust retries once with forced access before
it finishes.
The walk publishes the final offset or resets the scan sequence and offset.
It releases the address-space read lock and adds any accumulated runtime
delta to the node timestamp.

``init_numa_balancing()`` initializes a new task's timestamp, scan generation,
period, retry time, intrusive work callback, fault pointer, migrated-page
count, group pointer, placement timestamp, and execution snapshot.
A newly created address space resets its scan deadline and generation.
Tasks without a shared virtual address space receive no preferred node.
A ``CLONE_VM`` task derives its initial period from the parent period, shared
address-space user count, maximum scan period, and the original width rules.
It then stages the initial node timestamp with the retained tick conversion.

``task_tick_numa()`` exits for a missing address space, exiting or kernel
tasks, and an already queued work callback.
It compares accumulated runtime with the staged timestamp plus the configured
scan period.
Rust initializes an unset period before it advances the timestamp.
When the address-space deadline has passed, Rust queues the callback with
the retained task-work operation.

``update_scan_period()`` validates the static branch, address space, fault
storage, and exiting state.
It exits when the CPU stays on the same node.
Rust preserves the task period after placement unless the destination reaches
the preferred node or the source has already left the preferred node.
An eligible node change resets the period to its initial task value.

Scheduler accounting and adjacent selection
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

``account_numa_enqueue()`` adds one nonpreferred runqueue task when the task
has a preferred node.
It also adds one preferred runqueue task when that node equals the current
task node.
``account_numa_dequeue()`` applies the same decisions as wrapping
subtractions.
``task_numa_group_id()`` reads the group pointer and generation identifier
inside scheduler RCU.
The two adjacent policy entries use the current-task or RCU-safe group
accessor required by their callers.

Failure injection and ordering
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

Tests can arm admission or progress failures for all 13 entries.
The deterministic FAIL and CAPTURE controls bind to the current test task.
Failure consumption requires an isolated scope, the bound task, and enabled
interrupts.
Recording also requires an explicit capture window for isolated deterministic
calls.
Real-worker cases disable isolation and use production worker contexts.
Rollback consumes one armed failure without recording completion.
Stage-order observation records entry, progress, completion, and rollback at
separate positions.

Retained C boundary
-------------------

The package adds 155 narrow helper declarations in
``include/linux/sched-numa-balance-state-rust.h``.
The helper prefix is ``rust_helper_sched_numa_``.
The declarations are active only with ``CONFIG_RUST_SCHED_NUMA_BALANCE_STATE``
and ``CONFIG_NUMA_BALANCING``.
C retains shared task, address-space, VMA, runqueue, scheduler-domain, folio,
node, zone, CPU-prefix, NUMA-group, statistics, and environment layouts.
C also retains raw locks and scheduler RCU, reference counts, allocation,
task references, topology queries, clocks, task queries, scheduler
statistics, CPU migration, page-table protection, VMA iteration, callbacks,
diagnostics, tracepoints, and complete fallback bodies.
No helper selects a placement, migration, promotion, scan-period, scan-walk,
group-join, allocation, or release transition.

The complete C fallback remains compiled when the migration option is
disabled.
C-only builds retain that complete path with Rust disabled.
The C fallback entries use ``__used`` in non-direct builds so independent
audit symbols remain visible.
Native, KASAN Native, KCSAN, and Production Rust objects directly define all
13 NUMA entries.
Their C objects define none of the entries and exactly 155 helpers.
PREEMPT_RT disables NUMA balancing, so its Rust object defines the same 13
no-NUMA fallback entries while its C object defines no package helpers.
Fallback, non-direct KASAN, and C-only objects retain all 13 complete C
implementations and zero package helpers.

``CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST`` depends on ``KUNIT`` and ``SMP``.
It registers the ``sched_numa_balance_state`` suite.
Rust adds 19 test controls and observers under the prefix
``rust_sched_numa_test_`` for Native, KASAN Native, and KCSAN builds.
PREEMPT_RT retains the nine NUMA-independent controls and observers.
These symbols remain outside the 155-helper production boundary.
The C KUnit object holds the suite and shared real-worker cases.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared scheduler, task, memory-map, VMA, and NUMA layouts
     - C task, address-space, VMA, runqueue, scheduler-domain, NUMA-group,
       placement-statistics, placement-environment, callback, and generated
       binding layouts
     - Retained layouts preserve the shared kernel ABI and generated Rust
       bindings. Rust owns state decisions, lifetime transitions, publication
       order, and failure rollback.
     - fault, group, placement, migration, scan, four-worker, and object
       audits.
   * - Clock, topology, node, folio, and CPU-prefix state
     - C jiffies and tick conversions, node distances and online state, CPU
       masks, memory tiers, node zones, watermarks, folio access and CPU
       prefixes, and configured scheduler and NUMA bounds
     - Retained queries preserve rollover-safe time, NUMA topology, memory
       tiering, folio encoding, and allocator state. Rust owns scan windows,
       period decisions, promotion decisions, placement scores, and
       migration choices.
     - scan-window, scan-period, promotion, placement, migration, KASAN
       Native, KCSAN, PREEMPT_RT lockdep, and final startup.
   * - Locks, RCU, references, and allocation
     - C scheduler RCU, NUMA-group locks, reference counts, group and fault
       allocation, VMA-state allocation, RCU group release, and task
       references
     - Retained primitives preserve interrupt state, lock classes, RCU
       lifetime, zeroed allocation, overflow behavior, and reference balance.
       Rust owns acquisition order, release order, publication, and retry
       decisions.
     - group join and free, migration swap, direct rollback, failure matrix,
       four workers, KASAN Native, KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - Scheduler statistics and CPU migration
     - C runqueue counts, scheduler statistics, CPU capacity, idle and SMT
       state, migration reservations, scheduler-domain lookup, task migration,
       task swap, and current-task access
     - Retained operations preserve runqueue locking, topology, capacity,
       migration serialization, and scheduler-class state. Rust owns candidate
       scoring, stop conditions, migration reservations, and result order.
     - accounting, classify and load, CPU choice, migration, concurrent
       workers, KASAN Native, KCSAN, PREEMPT_RT lockdep, and final startup.
   * - Address-space scan, page table, VMA iterator, and callbacks
     - C address-space scanning fields, VMA links and NUMA state, iterators,
       page-table protection, scan-end calculation, task work, conditional
       rescheduling, and callback recovery
     - Retained MM primitives preserve address-space locks, VMA iteration,
       page-table updates, callback ABI, and work lifetime. Rust owns budgets,
       skip order, retry, sequence publication, offset publication, and task
       lifecycle state.
     - scan-window, scan-period, budget, real-worker, four-worker, KASAN
       Native, KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Diagnostics, tracepoints, fallbacks, helpers, and KUnit isolation
     - C warnings, interrupt queries, trace callbacks, complete fallback
       bodies, 155 narrow helpers, the static KUnit harness, and 19 Rust
       observers
     - Rust directly defines all 13 entries with no module export and also
       owns the two adjacent unexported policy entries. C retains complete
       fallback and C-only implementations, exactly 155 helpers, and isolated
       KUnit controls.
     - eight builds, strict frame-limit builds, object and helper audits,
       KUnit isolation, external-module probes, disassembly, focused tests,
       adjacent tests, and negative gate records.

Risk
----

A fault defect can double-count a buffered count, publish group state before
initialization, classify a private fault as shared, use stale active-node
state, or clear a buffer before its scaled value is read.
A placement defect can lock or unlock groups in the wrong order, choose an
offline node, use the wrong scan generation, or publish a preferred node
without sufficient faults.
A migration defect can drop a task reference, retain a destination
reservation, select an unrunnable CPU, or publish a destination before the
swap completes.
A memory-promotion defect can admit a node without memory, bypass an adaptive
threshold, ignore tiering, exchange the wrong CPU prefix, or use an inverted
fault ratio.
A scan defect can use the wrong integer width, lose the forced retry, clear
failed VMA state, consume the page budget without page updates, publish an
offset before the walk finishes, or omit the runtime timestamp adjustment.
A lifecycle defect can derive the wrong inherited scan period, queue a
duplicate callback, skip the preferred-node guard, leak a fault array, or
leave a freed task attached to a group.
A KUnit defect can consume a production failure point, count an unrelated
task, or publish completion after rollback.

Review conditions
-----------------

* Reopen this package when an upstream NUMA layout, group lifetime, fault
  array, scheduler-domain policy, CPU-prefix encoding, memory-tier rule,
  folio hint, VMA state, or task-work callback changes its ownership or
  ordering contract.
* Reopen the helper boundary when Rust can own a retained layout access, lock,
  RCU section, allocation, migration primitive, page-table operation, or
  diagnostic without an opaque projection or unguarded shared access.
* Reopen the direct-entry decision when a retained helper selects a placement,
  migration, memory-promotion, scan-period, scan-walk, group-join, or release
  transition.
* Reopen the configuration decision when any validated build class stops
  exposing all 13 direct entries, PREEMPT_RT loses its no-NUMA Rust fallback,
  or any fallback class loses one complete C implementation.
* Reopen the KUnit isolation when a real worker can consume a deterministic
  failure point or contaminate a scoped stage count.

Exit condition
--------------

This package exits when Native, KASAN Native, KCSAN, and Production directly
define all 13 NUMA entries, PREEMPT_RT directly defines all 13 no-NUMA
fallbacks, all 13 remain unexported, the 155 active helpers and documented
KUnit controls form the complete NUMA C boundary, Fallback, non-direct KASAN,
and C-only retain complete implementations, and focused, adjacent,
diagnostic, object, symbol, ABI, disassembly, documentation, lint, and
startup gates pass.

Testing
-------

``CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST`` registers the
``sched_numa_balance_state`` suite.
Every configuration contains three common cases:

1. A real fair kernel task initializes, enqueues, ticks, dequeues, and stops
   cleanly.
2. Four worker threads execute task lifecycle work concurrently.
3. Four repeated worker lifecycles create, run, and stop cleanly.

Native migration configurations with NUMA balancing add eight deterministic
cases:

1. Scan-window, non-power-of-two alignment, integer-width, and scan-period
   scaling rules.
2. Scan-period slowdown, ratio slots, clamps, and deadline publication.
3. Runqueue enqueue and dequeue accounting and scaled CPU faults.
4. NUMA node classification and capacity-adjusted load comparison.
5. Scanned page and virtual-page budget handling and idle-CPU correction.
6. Direct-entry exercise with admission and progress rollback.
7. Entry and progress failure injection for all 13 entries.
8. Entry, progress, completion, and rollback observation for all 13 entries.

The final focused matrix ran the eleven-case suite on Native, KASAN Native,
and KCSAN, and the three common cases on PREEMPT_RT with lockdep.
The eight starts ran at SMP1 and SMP4 and selected 72 cases.
All 72 passed with no failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.
Native, KASAN Native, and KCSAN used ``numa_balancing=enable`` because the
single-node QEMU test machine does not enable automatic NUMA balancing by
default.
The final Native repair validation also ran six consecutive SMP4 starts and
passed all 66 selected cases.

Temporary Fallback and C-only configurations ran the three common cases at
SMP1 and SMP4 through complete C paths.
The four starts selected 12 cases.
All 12 passed without a failure or runtime diagnostic.
A temporary KUnit configuration paired with KASAN's non-direct fallback C
path ran three cases at SMP1 and SMP4.
The two starts selected six cases.
All six passed without a failure or runtime diagnostic.
The final Fallback, C-only, and KASAN images disable KUnit again.

The adjacent Native matrix selects 22 scheduler suites on temporary Native
image ``#8`` at SMP4.
The suites are ``sched_loadavg``, ``sched_numa_hotplug``, ``sched_rq_lock``,
``sched_wake_proxy_queue``, ``sched_wake``, ``sched_fair_enqueue``,
``sched_fair_dequeue``, ``sched_fair_runtime``,
``sched_fair_entity_hierarchy``, ``sched_fair_wake``,
``sched_cfs_bandwidth``, ``sched_rt_group``, ``sched_uclamp``,
``sched_fair_tick``, ``sched_fair_idle``, ``sched_rt_place_pick``,
``sched_rt_dl_runtime``, ``sched_dl_admit_pick``,
``sched_pelt_state``, ``sched_idle_state``,
``sched_dl_bandwidth_state``, and ``sched_numa_balance_state``.
All 22 starts selected 238 cases.
All 238 passed with no failure, skip, or diagnostic report.
The NUMA suite runs with ``numa_balancing=enable`` because the single-node
QEMU test machine does not enable automatic NUMA balancing by default.
Native restores its final configuration and rebuilds the final image after
the temporary run.

All eight final configuration classes ran at SMP1 and SMP4 without KUnit
auto-run.
Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production therefore provide 16 final startup starts.
Every start reaches only the expected missing-root-filesystem panic.
No command line contains ``kunit.autorun``.
KCSAN startup uses ``nohz=off``.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, RCU stall, or lock dependency complaint.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production package objects pass their final ``LLVM=1 W=1`` builds.
Each final gate log compiles this package's C, Rust, and applicable KUnit
objects and reports zero package compiler warnings or errors.
Final images are Native ``#9``, Fallback ``#2``, C-only ``#2``,
KASAN ``#2``, KASAN Native ``#2``, KCSAN ``#2``, PREEMPT_RT ``#2``,
and Production ``#1``.
The final Native rebuild uses the restored configuration and replaces the
temporary adjacent-test image.

Package C, Rust, and applicable KUnit objects pass strict 2048-byte
frame-limit focused builds for KASAN and KASAN Native.

The final object audit reports all 13 production entries only in Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Native, KASAN Native, KCSAN, and Production C objects retain exactly 155
package helpers and zero production-entry definitions.
PREEMPT_RT disables NUMA balancing and retains the same 13 no-NUMA Rust
definitions with zero package helpers.
Fallback, non-direct KASAN, and C-only C objects retain all 13 complete C
production definitions and zero package helpers.
Fallback and KASAN Rust objects define none of the entries, and C-only has
no Rust object.
All 13 entries remain unexported.
Native, KASAN Native, KCSAN, and Production Rust objects also define the two
adjacent unexported policy entries.
PREEMPT_RT defines neither adjacent policy entry.
No production entry, helper, KUnit control, Rust observer, or adjacent
policy entry appears in any checked ``Module.symvers`` or
``vmlinux.symvers``.

KUnit builds expose 19 Rust test symbols under
``rust_sched_numa_test_`` in Native, KASAN Native, and KCSAN.
PREEMPT_RT retains nine NUMA-independent Rust test symbols.
Production, Fallback, C-only, and non-direct KASAN expose none.
The ``lib/tests/sched_numa_balance_state_kunit.o`` object is present only in
Native, KASAN Native, KCSAN, and PREEMPT_RT.

Independent GPL and proprietary external probes ran against Native,
Fallback, and Production.
Each probe object contains all 13 undefined entry references.
Modpost rejects every probe, reports ten unresolved entry symbols, and
suppresses the remaining three unresolved-symbol reports.
No entry, helper, or adjacent policy gains a module ABI or namespace.

Disassembly finds all 13 active function bodies in every configuration
class:

* Native Rust: 1804 instructions.
* Production Rust: 1469 instructions.
* KASAN Native Rust: 3183 instructions.
* KCSAN Rust: 1804 instructions.
* PREEMPT_RT Rust: 757 instructions.
* Fallback C: 2460 instructions.
* C-only C: 2481 instructions.
* KASAN C: 6963 instructions.

Seven negative gate variants reject wrong export class, wrong helper count
154, wrong helper prefix, a Fallback Rust definition, a missing Fallback C
object, a missing Native Rust object, and malformed JSON.
The precommit variants also report the expected missing package commit and
Stage F gate.

Package Rustfmt, Native/KUnit and Production Clippy, full Rustdoc, focused
Sphinx, changed-hunk and new-file ``clang-format``, strict checkpatch, and
``git diff --check`` pass.
Focused Sphinx reports only the existing unknown
``../process/kernel-docs`` document in ``Documentation/rust/index.rst``.
