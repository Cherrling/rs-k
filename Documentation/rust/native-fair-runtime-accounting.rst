.. SPDX-License-Identifier: GPL-2.0

Native fair-class runtime accounting
====================================

Status and scope
----------------

``CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING`` selects native Rust for the
production ``update_curr()`` and ``update_curr_fair()`` entries. The native
build excludes both C definitions. The complete C implementation remains
available when this option is disabled.

The package starts when the fair class updates its current entity. It ends
after task runtime accounting, EEVDF time advancement, fair-server accounting,
and deferred-reschedule selection.

Rust owns these production decisions:

* Runtime-delta admission.
* Current fair-entity lookup and update order.
* Root CFS runqueue transition.
* EEVDF virtual-runtime advancement.
* EEVDF deadline update and reschedule result.
* Fair-server runtime propagation.
* Single-queued-entity early return.
* Slice-protection and deferred-reschedule admission.
* Buddy cleanup selection.
* Donor hierarchy traversal.

C retains shared task, entity, and runqueue layouts. It also retains task
runtime, tracepoint, group, mm, and cgroup accounting. C keeps bandwidth
accounting, EEVDF arithmetic, runqueue notification, buddy cleanup, layout
access, and runqueue locks.

Production sequence
-------------------

The native transition performs these steps:

1. Load the current entity.
2. Return when no current entity exists.
3. Run task runtime accounting and obtain the admitted execution delta.
4. Return when the delta is not positive.
5. Account the delta on the fair runqueue.
6. Return after runtime accounting when the entity is not a task.
7. Select the root fair runqueue.
8. Advance the root task virtual runtime.
9. Update the EEVDF deadline and retain its reschedule result.
10. Propagate runtime to the fair server.
11. Return when the root runqueue contains one queued entity.
12. Request lazy rescheduling and clear buddies when the delay policy allows.

``update_curr_fair()`` starts with the donor task entity. It updates each
fair runqueue while it walks the parent entity chain.

The helper ABI is in ``include/linux/sched-rust.h``. Each helper performs one
layout access, predicate, or existing scheduler primitive. No helper selects
the runtime admission, EEVDF update order, reschedule policy, buddy cleanup,
or hierarchy traversal.

Failure and early-exit rules
----------------------------

Runtime accounting has no error return. It preserves the original early exits
for a missing current entity, a non-positive delta, a group entity, and a
single queued root entity.

The reschedule path is selected only when more than one root entity is queued.
It runs when the deadline update requests rescheduling or slice protection
does not apply. The buddy cleanup follows the reschedule request.

KUnit builds provide test-only stage counters and failure injection. A real
task must consume an entry-stage injection through the production path. The
test also verifies that the injection mechanism consumes only the selected
stage. The production object contains no counters or injection state.

Focused KUnit
-------------

``CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST`` registers these cases:

* Execute a real kernel-thread runtime update.
* Execute four concurrent kernel-thread runtime updates.
* Repeat real create, wake, and stop cycles four times.
* Verify runtime-delta admission.
* Verify root, vruntime, deadline, fair-server, queue, reschedule, and buddy
  planning.
* Verify failure injection at production runtime stages.

Native builds add the three decision and injection cases. Fallback and C-only
builds run the three real task cases.

Validation record
-----------------

================  ==============================  =======  =======
Configuration     Features                        SMP4     SMP1
================  ==============================  =======  =======
Native            PREEMPT_RT, Rust entry          6 of 6   6 of 6
C fallback        Rust enabled, C entry           3 of 3   3 of 3
C-only            ``CONFIG_RUST=n``               3 of 3   3 of 3
KASAN             Rust entry, generic KASAN       6 of 6   6 of 6
Lockdep           PREEMPT_RT, PROVE_LOCKING       6 of 6   6 of 6
================  ==============================  =======  =======

Native SMP4 and SMP1 also execute the integrated all-suite image. SMP4 passed
all 34 top-level suites. SMP1 had only the existing TCP receive-entry listener
and request-retransmit ordering failures. The isolated TCP suite passed 8 of
8. The new ``sched_fair_runtime`` suite passed 6 of 6 in both CPU counts.

The production image disables ``SCHED_FAIR_RUNTIME_KUNIT_TEST`` and completes a
``W=1`` build. Its repository-wide diagnostics are outside this package.
Startup reaches the expected missing-root-filesystem panic. The production
Rust object contains native entries and no test symbols.

Symbol inspection shows the two production definitions in native
``rust/kernel.o``. Native ``kernel/sched/fair.o`` contains the primitive
helpers and undefined references to both entries. Fallback and C-only
``kernel/sched/fair.o`` objects define the C entries. No production entry,
helper, or test symbol is exported.

Disassembly shows the runtime helper order: current lookup, runqueue lookup,
runtime update, runtime accounting, task test, root selection, vruntime,
deadline, fair server, queue count, slice protection, reschedule, and buddy
cleanup. The hierarchy entry calls the same runtime update for each live
parent relationship.

Risk and reopening conditions
-----------------------------

A wrong delta decision can account stale or negative runtime. A wrong root
selection can update another runqueue. A wrong EEVDF order can publish a
deadline before virtual runtime or omit the fair server. A wrong queue test can
request a needless reschedule. A wrong buddy decision can retain a stale
pick candidate. A wrong hierarchy walk can skip an ancestor or continue after
the parent relationship ends.

Reopen this boundary if task runtime accounting, cgroup or tracepoint
accounting, EEVDF deadlines, fair-server state, lazy rescheduling, slice
protection, buddy cleanup, or donor hierarchy traversal changes.
