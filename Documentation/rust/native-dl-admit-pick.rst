.. SPDX-License-Identifier: GPL-2.0

Native deadline admission, placement, and pickup
================================================

Status and scope
----------------

``CONFIG_RUST_SCHED_DL_ADMIT_PICK`` selects native Rust for the production
``sched_dl_overflow()``, ``select_task_rq_dl()``, and ``pick_task_dl()``
entries. The native build excludes the C definitions of all three state
machines. The complete C implementations remain available when this option is
disabled.

Admission starts when a policy change enters or leaves SCHED_DEADLINE. It ends
with acceptance, rejection, or the removal of the task's reservation at the
correct accounting point.

Wake placement starts after the generic wakeup path supplies a task, a
requested CPU, and wake flags. It ends with the requested CPU or a later
deadline destination accepted for migration.

Task pickup starts after the core scheduler admits the deadline class. It ends
with the earliest eligible task, the task selected by a deadline server, or no
task.

Rust owns these production decisions:

* Special-server and unchanged-bandwidth early acceptance.
* Enter, change, leave, and reject admission classification.
* Root-domain overflow rejection and bandwidth commit order.
* Inactive-reservation replacement for an entering task.
* Utilization update order for a changed task.
* Wake flags that require task-runqueue selection.
* Donor, affinity, preemption, and asymmetric-capacity placement tests.
* Acceptance of a later destination only when it has no earlier deadline.
* The deadline runnable gate.
* Deadline-server task selection and retry policy.
* Earliest-entity pickup boundary and terminal task return.

C retains task, runqueue, root-domain, bandwidth, and deadline-tree layout,
capacity and policy predicates, bandwidth counters, accounting primitives,
CPUDL and later-runqueue search, root-entity lookup, RCU, locks, server
callbacks, task conversion, balancing, scheduling-class registration, and the
fallback definitions.

Admission sequence
------------------

Rust first samples the requested policy, the task's current policy, the old
and new bandwidth values, and the special-server flag. A special server or an
unchanged deadline reservation returns success before it takes the bandwidth
lock.

For a normal change, C acquires the root-domain bandwidth lock and samples the
active CPU count, capacity, total bandwidth, and inactive timer state. Rust
then classifies the transition:

1. A non-deadline task that enters the class requires capacity and then adds
   its new reservation.
2. A deadline task that changes parameters requires capacity, replaces its old
   reservation, and updates utilization.
3. A deadline task that leaves the class succeeds without an immediate
   bandwidth subtraction.
4. Every other transition rejects the request.

An entering task subtracts its old inactive reservation before Rust adds the
new bandwidth. A changed task subtracts the old bandwidth before it adds the
new bandwidth and updates utilization. The bandwidth lock covers the complete
accepted transition. A rejected transition releases the lock before Rust
returns the compatible failure value.

Wake placement sequence
-----------------------

The placement entry continues only for ``WF_TTWU``. Other wake reasons keep
the requested CPU without taking runqueue topology state.

For a task wake, the state machine enters an RCU read-side section and samples
the requested runqueue's donor, current-task affinity, deadline preemption,
wakee affinity, asymmetric-capacity state, and capacity fit. A later-runqueue
search is required when either condition is true:

1. The donor has a deadline policy, the current task cannot move or the wakee
   does not preempt the donor, and the wakee can move.
2. Asymmetric CPU capacity is active and the wakee does not fit the requested
   CPU.

CPUDL supplies candidate CPUs. Rust accepts the selected destination only when
its current earliest deadline is later than the wakee deadline. A missing
candidate or a destination with an earlier or equal deadline keeps the
requested CPU. Rust closes the RCU section before it returns the selected CPU.

Task pickup sequence
--------------------

The pickup entry first checks whether the deadline class is runnable. A
non-runnable queue returns no task.

For a runnable queue, C selects the leftmost entity from the deadline tree.
Rust then decides whether the entity is a task or a deadline server:

1. A non-server entity is converted to its task.
2. A server callback selects a protected task.
3. A server with no task is stopped and Rust retries the root selection.

Rust records the selected server on the runqueue before it returns the server
task. The caller holds the runqueue lock across the complete pickup.

Failure and early-exit rules
----------------------------

A special server or an unchanged reservation accepts admission without a
capacity check. An overflowing entry or parameter change returns failure. A
leaving task accepts without immediate bandwidth subtraction.

A non-placement wake reason returns its input CPU unchanged. A missing later
destination or a destination with an earlier deadline keeps the requested
CPU. A non-runnable queue or a missing entity returns no task. An empty
deadline server stops before the pickup retries.

KUnit builds provide stage counters and failure injection for all three
production state machines. The production object contains no counters or
injection state.

Focused KUnit
-------------

``CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST`` registers these cases:

* Admit and run one real SCHED_DEADLINE task.
* Admit and run four concurrent SCHED_DEADLINE tasks.
* Repeat four create, set-policy, wake, and stop cycles.
* Verify enter, change, leave, and reject admission actions.
* Verify infinite, available, overflow, and equal-capacity boundaries.
* Verify donor, affinity, preemption, and asymmetric-capacity wake decisions.
* Verify idle, task, server, and retry pickup decisions.
* Verify failure injection at admission and pickup stages.

Native builds add the five decision and injection cases. Fallback and C-only
builds run the three real deadline task cases.

Validation record
-----------------

================  ==============================  =======  =======
Configuration     Features                        SMP4     SMP1
================  ==============================  =======  =======
Native            PREEMPT_RT, Rust entries        8 of 8   8 of 8
C fallback        Rust enabled, C entries         3 of 3   3 of 3
C-only            ``CONFIG_RUST=n``               3 of 3   3 of 3
KASAN             Rust entries, generic KASAN     8 of 8   8 of 8
Lockdep           PREEMPT_RT, PROVE_LOCKING       8 of 8   8 of 8
================  ==============================  =======  =======

Every successful focused run reached the expected missing-root-filesystem
panic. The KASAN runs produced no KASAN report.

The production image disables ``SCHED_DL_ADMIT_PICK_KUNIT_TEST``. SMP4 and
SMP1 startup both reached the expected missing-root-filesystem panic.

Symbol inspection shows all three production entries in native
``rust/kernel.o``. Native ``kernel/sched/build_policy.o`` contains the helper
boundary and undefined references to all three entries. Fallback and C-only
builds contain their C entries and expose no Rust production symbol. No
production entry, helper, or test symbol is exported.

Disassembly shows special and unchanged admission early exits, root-domain
overflow rejection, and accounting commits. It also shows wake sampling before
CPUDL search and the server retry loop around earliest-entity pickup.

Targeted Rustfmt, Clippy in production and KUnit configurations, rustdoc,
focused Sphinx, strict checkpatch, changed-hunk clang-format, and
``git diff --check`` pass. The repository-wide Rustfmt check retains
pre-existing formatting differences in unrelated Rust modules.

Risk and reopening conditions
-----------------------------

A wrong admission classification can admit an overloaded root domain or
subtract bandwidth for a task that has no reservation. Wrong accounting order
can expose a temporary overflow or corrupt a concurrent policy change. A wrong
wake decision can move a task behind an earlier deadline. A wrong pickup
decision can return a task from a non-runnable class or omit a deadline server.

Reopen this boundary if deadline policy classification, bandwidth accounting,
root-domain capacity, CPUDL candidate selection, later-runqueue search,
asymmetric capacity, deadline-server callbacks, deadline-tree layout, or
runnable state changes.
