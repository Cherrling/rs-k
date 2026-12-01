.. SPDX-License-Identifier: GPL-2.0

Native fair enqueue state
=========================

Status and scope
----------------

``CONFIG_RUST_SCHED_FAIR_ENQUEUE`` selects native Rust for the production
``enqueue_task_fair()`` entry. The native build excludes the original C entry.
The complete C implementation remains available when this option is disabled.

The package starts when the core scheduler calls the fair-class enqueue
method. It ends after root entity insertion, runqueue accounting, deferred
server activation, overutilization admission, and tick update.

Rust owns these production decisions:

* Throttled task admission and limbo-list selection.
* Estimated-utilization update eligibility.
* Delayed-requeue early return and existing-entity requeue.
* Current-entity placement before hierarchy traversal.
* Bottom-up entity hierarchy traversal.
* New-entity and existing-entity action selection at each hierarchy level.
* Runnable, queued, and idle counter propagation.
* Propagated weight updates.
* Root reweight, queued placement, and rbtree insertion selection.
* Fair deferred-server activation.
* New-task overutilization exemption.
* Final leaf-list and high-resolution tick update order.

C retains shared task, entity, and runqueue layouts. It also retains EEVDF
placement and reweight operations, utilization-estimation accounting,
existing-entity load updates, counter writes, rbtree insertion, cpufreq
updates, deferred-server startup, tick updates, and runqueue locks.

Production sequence
-------------------

The native transition performs these steps:

1. Capture the root queued count and whether the request is a wakeup.
2. Resolve the task entity and root fair runqueue.
3. Reject or retain a throttled task through the existing admission policy.
4. Publish estimated utilization when the delayed policy requires it.
5. Update the root current EEVDF state and select the delayed early return.
6. Report I/O-wait frequency demand.
7. Place the entity when it is the current root entity.
8. Requeue an existing delayed root entity.
9. Walk from the task entity to the root parent.
10. Enqueue a new entity or update an existing entity at each level.
11. Propagate runnable, queued, idle, and weight state upward.
12. Reweight, place, and insert the root entity when it is not current.
13. Start the fair deferred server on an empty-to-nonempty transition.
14. Add the runqueue running count.
15. Update overutilization state for non-new tasks.
16. Verify the leaf-list state and update the high-resolution tick.

The helper ABI is in ``include/linux/sched-rust.h``. Each helper performs one
layout access, predicate, or existing scheduler primitive. No helper selects
the hierarchy order or post-hierarchy action sequence.

Failure and early-exit rules
----------------------------

Fair enqueue has no error return. Its valid early exits are throttled
admission and delayed requeue. The native state machine preserves both exits
before runqueue count increase or root insertion.

KUnit builds provide a test-only stage plan and failure injection. A real task
enqueue must consume an injected hierarchy-stage failure through the production
state machine. The test also verifies that no other stage consumes it. The
production object contains no counters or injection state.

Focused KUnit
-------------

``CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST`` registers these cases:

* Execute a real kernel-thread enqueue.
* Execute four concurrent kernel-thread enqueues.
* Repeat real create, wake, and stop cycles four times.
* Verify throttled and delayed top-level choices.
* Verify estimated-utilization eligibility.
* Verify new, existing, and delayed entity choices.
* Verify root insertion, deferred-server, and overutilization choices.
* Verify failure injection at a production hierarchy stage.

Native builds add the five decision and injection cases. Fallback and C-only
builds run the three real task cases.

Validation record
-----------------

================  ==============================  =======  =======
Configuration     Features                        SMP4     SMP1
================  ==============================  =======  =======
Native            PREEMPT_RT, Rust entry          8 of 8   8 of 8
C fallback        Rust enabled, C entry           3 of 3   3 of 3
C-only            ``CONFIG_RUST=n``               3 of 3   3 of 3
KASAN             Rust entry, generic KASAN       8 of 8   8 of 8
Lockdep           PREEMPT_RT, PROVE_LOCKING       8 of 8   8 of 8
================  ==============================  =======  =======

Native SMP4 and SMP1 also execute the integrated all-suite image. The known
TCP receive-entry ordering tests are isolated from this package and pass when
run alone.

The production image disables ``SCHED_FAIR_ENQUEUE_KUNIT_TEST`` and passes a
``W=1`` build. Startup reaches the expected missing-root-filesystem panic.
The production Rust object contains the native entry and no test symbols.

Symbol inspection shows one production definition in native
``rust/kernel.o``. Native ``kernel/sched/fair.o`` contains the primitive
helpers and no duplicate public entry. Fallback and C-only
``kernel/sched/fair.o`` objects define the C entry. ``enqueue_task_fair``,
helper, and test symbols are not exported.

Risk and reopening conditions
-----------------------------

A wrong throttled decision can add a task to a blocked hierarchy. A wrong
delayed decision can violate EEVDF eligibility or leave stale delayed state.
A wrong counter update can corrupt load balancing and runnable accounting. A
wrong hierarchy order can enqueue a child without connecting its ancestors. A
wrong root insertion can duplicate an entity in the rbtree or omit the
current entity.

Reopen this boundary if task throttle state, EEVDF placement, estimated
utilization, delayed requeue, group hierarchy, counter propagation, root
insertion, deferred-server startup, overutilization admission, or tick update
changes.
