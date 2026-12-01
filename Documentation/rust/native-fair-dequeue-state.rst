.. SPDX-License-Identifier: GPL-2.0

Native fair dequeue state
=========================

Status and scope
----------------

``CONFIG_RUST_SCHED_FAIR_DEQUEUE`` selects native Rust for the production
``dequeue_task_fair()`` entry and its internal ``__dequeue_task()``
reconciliation entry. The native build excludes both C definitions. The
complete C implementation remains available when this option is disabled.

The package starts when the core scheduler or the throttle-unthrottle path
requests fair-class removal. It ends after hierarchy counter rollback, root
entity removal, runqueue accounting, idle-balance admission, and delayed-task
block publication.

Rust owns these production decisions:

* Throttled-task removal.
* Estimated-utilization removal eligibility.
* Sleeping, special, and throttled delayed-dequeue policy.
* Entity eligibility and delayed-state retention.
* Current-entity update and lag update order.
* Bottom-up hierarchy removal versus parent update.
* Runnable, queued, and idle counter rollback.
* Throttle-clock recording admission.
* Relative-deadline preservation.
* Root current-entity exclusion and rbtree removal.
* Idle-balance admission after running-count rollback.
* Delayed-state clearing and final task block handoff.

C retains shared task, entity, and runqueue layouts. It also retains EEVDF
dequeue operations, load and runnable updates, rbtree removal, throttle-clock
writes, runqueue counters, task blocking, and runqueue locks.

Production sequence
-------------------

The native transition performs these steps:

1. Select the existing throttled-task removal path when required.
2. Remove estimated utilization unless the entity is already delayed.
3. Capture scheduler-idle state and clear root buddies.
4. Update the root current EEVDF state and entity lag.
5. Select delayed requeue, deferred removal, or immediate removal.
6. Walk from the task entity to the root parent.
7. Dequeue each removable level and stop when a parent retains load.
8. Update existing parent entities after a lower-level removal.
9. Roll back runnable, queued, and idle counters.
10. Record throttle-clock state when the hierarchy and request require it.
11. Preserve a non-sleeping entity's relative deadline.
12. Remove the root entity unless it is current.
13. Roll back the runqueue running count.
14. Request immediate balance on a transition to scheduler-idle.
15. Clear delayed state for a delayed request.
16. Verify delayed sleep and queued state through warning boundaries.
17. Publish the final task block transition.
18. Return whether the dequeue completed or remains delayed.

The helper ABI is in ``include/linux/sched-rust.h``. Each helper performs one
layout access, predicate, warning boundary, or existing scheduler primitive.
No helper selects delayed policy, hierarchy continuation, or post-hierarchy
ordering.

Failure and early-exit rules
----------------------------

A delayed dequeue returns false after retaining the entity. A throttled or
completed dequeue returns true. The internal ``__dequeue_task()`` entry uses
the same Rust state machine for the C throttle-unthrottle reconciliation call.

KUnit builds provide a test-only stage plan and failure injection. A real task
dequeue must consume an injected entry-stage failure through the production
state machine. The test also verifies that another stage does not consume it.
The production object contains no counters or injection state.

Focused KUnit
-------------

``CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST`` registers these cases:

* Execute real kernel-thread dequeue.
* Execute four concurrent kernel-thread dequeue paths.
* Repeat real create, wake, sleep, and stop cycles four times.
* Verify sleeping and restricted delayed-dequeue candidates.
* Verify feature and eligibility delayed policy.
* Verify hierarchy continuation and parent update selection.
* Verify relative-deadline and idle-balance planning.
* Verify failure injection at a production entry stage.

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

The production image disables ``SCHED_FAIR_DEQUEUE_KUNIT_TEST`` and passes a
``W=1`` build. Startup reaches the expected missing-root-filesystem panic.
The production Rust object contains the native entries and no test symbols.

Symbol inspection shows the native ``dequeue_task_fair`` and
``__dequeue_task`` definitions in ``rust/kernel.o``. Native
``kernel/sched/fair.o`` references both entries and contains no duplicate
definition. Fallback and C-only ``kernel/sched/fair.o`` objects define both
entries. No production entry, helper, or test symbol is exported.

Risk and reopening conditions
-----------------------------

A wrong delayed decision can retain an ineligible task or remove a delayed
task. A wrong hierarchy continuation can remove a shared parent. A wrong
counter rollback can corrupt load balancing. A wrong current-entity decision
can remove an active rbtree member or leave a stale root entity. A wrong block
order can reference a released task.

Reopen this boundary if delayed-dequeue policy, EEVDF eligibility, entity lag,
group hierarchy removal, counter rollback, relative deadlines, runqueue
balance, task blocking, or throttle-clock recording changes.
