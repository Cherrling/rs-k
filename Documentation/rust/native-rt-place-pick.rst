.. SPDX-License-Identifier: GPL-2.0

Native real-time placement and pickup
=====================================

Status and scope
----------------

``CONFIG_RUST_SCHED_RT_PLACE_PICK`` selects native Rust for the production
``select_task_rq_rt()`` and ``pick_task_rt()`` entries. The native build
excludes the C definitions of both state machines. The complete C
implementations remain available when this option is disabled.

Wake placement starts after the generic wakeup path supplies a task, a
requested CPU, and wake flags. It ends with either the requested CPU or the
lowest-priority destination accepted for the RT task.

Task pickup starts after the core scheduler admits the RT class. It ends with
the selected RT task or no task when the runqueue or a nested entity queue is
not runnable.

Rust owns these production decisions:

* Wake flags that require task-runqueue selection.
* Current and donor state admission.
* The current affinity and donor-priority test for overloaded RT placement.
* Capacity-motivated lowest-priority destination search.
* Destination capacity rejection after a forced search.
* Destination current-priority admission.
* The RT runnable gate.
* Hierarchical RT entity-group traversal.
* Final task conversion and no-task return.

C retains scheduler layout, task affinity, RT capacity fitting, cpupri,
``find_lowest_rq()``, runqueue locks, RCU, priority bitmaps, RT queues,
entity lists, group topology, task conversion, accounting, push and pull
balancing, scheduling-class registration, and the fallback definitions.

Wake placement sequence
-----------------------

The entry first tests for ``WF_TTWU`` or ``WF_FORK``. Other wake reasons keep
the requested CPU without taking scheduler topology state.

For a task wake or fork, the state machine enters an RCU read-side section and
samples the requested runqueue's current task and donor. The placement search
is required when either condition is true:

1. The current task exists, the donor is an RT task, and the current task has
   one CPU or the donor priority is not higher than the wakee priority.
2. The wakee does not fit the requested CPU's RT capacity.

Cpupri supplies a set of lowest-priority destination CPUs. The topology path
prefers the wakee's previous CPU, then the current CPU, then the closest
scheduling-domain CPU. C keeps this search because it uses scheduler-domain
span, affinity, capacity fitting, and cpupri state.

After the search, an occupied-runqueue placement accepts the destination only
when the wakee priority is higher than the destination RT queue's current
priority. A capacity-only search returns to the requested CPU when the
destination does not fit. A missing destination also keeps the requested CPU.
The RCU section ends before the selected CPU is returned.

Task pickup sequence
--------------------

The pickup entry first checks whether the RT class is runnable. A non-runnable
queue returns no task.

For a runnable queue, Rust selects the first RT entity from the root RT
priority bitmap. It repeatedly examines the selected entity's group. A
non-empty group makes Rust descend into that nested RT queue. An empty group
ends the traversal, and the terminal entity is converted to its task. A
missing root or nested entity returns no task.

The caller holds the runqueue lock across the complete pickup. C retains the
priority-bitmap search, list-head lookup, group lookup, and entity-to-task
conversion. Rust owns when to descend, stop, or return no task.

Failure and early-exit rules
----------------------------

A non-placement wake reason returns its input CPU unchanged. A non-runnable RT
queue and a missing entity return no task. A destination that does not fit
after a capacity-only search is rejected. A destination whose current RT task
has equal or higher priority is rejected. The original requested CPU remains
the final placement fallback.

KUnit builds provide stage counters and failure injection for both production
state machines. Multi-CPU placement records the placement stages. Task pickup
records both CPU counts because a runnable RT task enters pickup on single-CPU
systems. A single-CPU placement failure uses the same Rust stage recorder
because the generic scheduler bypasses remote task-runqueue selection.

The production object contains no counters or injection state.

Focused KUnit
-------------

``CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST`` registers these cases:

* Wake one real SCHED_FIFO task.
* Wake four concurrent SCHED_FIFO tasks.
* Repeat four create, set-policy, wake, and stop cycles.
* Verify wake-flag, current, donor, affinity, capacity, and priority decisions.
* Verify destination capacity and priority fallback.
* Verify runnable, entity, group, and terminal-task pickup decisions.
* Verify failure injection at placement and pickup stages.

Native builds add the four decision and injection cases. Fallback and C-only
builds run the three real RT task cases.

Validation record
-----------------

================  ==============================  =======  =======
Configuration     Features                        SMP4     SMP1
================  ==============================  =======  =======
Native            PREEMPT_RT, Rust entries        7 of 7   7 of 7
C fallback        Rust enabled, C entries         3 of 3   3 of 3
C-only            ``CONFIG_RUST=n``               3 of 3   3 of 3
KASAN             Rust entries, generic KASAN     7 of 7   7 of 7
Lockdep           PREEMPT_RT, PROVE_LOCKING       7 of 7   7 of 7
================  ==============================  =======  =======

Every successful focused run reached the expected missing-root-filesystem
panic. The KASAN runs produced no KASAN report.

The production image disables ``SCHED_RT_PLACE_PICK_KUNIT_TEST``. SMP4 and
SMP1 startup both reached the expected missing-root-filesystem panic.

Symbol inspection shows both production entries in native ``rust/kernel.o``.
Native ``kernel/sched/build_policy.o`` contains the helper boundary and
undefined references to both entries. Fallback and C-only builds contain their
static C entries and expose no external symbol. No production entry, helper,
or test symbol is exported.

Disassembly shows wake validation, RCU sampling, occupied-runqueue and
capacity checks before destination search and priority admission. It also
shows the runnable gate and repeated entity-group descent before task
conversion.

Targeted Rustfmt, Clippy in production and KUnit configurations, rustdoc,
focused Sphinx, strict checkpatch, changed-hunk clang-format, and
``git diff --check`` pass. The repository-wide Rustfmt check still reports
pre-existing formatting differences in unrelated Rust modules.

Risk and reopening conditions
-----------------------------

A wrong wake flag test can move a task when only its CPU was requested. A
wrong current or donor decision can overload an RT runqueue. A wrong
destination capacity or priority check can place a task behind equal or higher
RT work. A wrong runnable gate can return a task from a throttled queue. A
wrong group traversal can return an ancestor group entity instead of the
terminal task.

Reopen this boundary if RT wake flags, current or donor semantics, cpupri,
lowest-priority CPU selection, RT capacity fitting, destination priority
admission, RT queue layout, group scheduling, runnable state, or task
conversion changes.
