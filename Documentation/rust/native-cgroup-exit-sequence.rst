.. SPDX-License-Identifier: GPL-2.0

Native Rust cgroup task exit sequence
=====================================

Status and scope
----------------

``CONFIG_RUST_CGROUP_EXIT_SEQUENCE`` selects native Rust for the production
``cgroup_task_exit()``, ``cgroup_task_dead()``, ``cgroup_task_release()``, and
``cgroup_task_free()`` entries. The native build excludes their C definitions.
The complete C implementation remains available when this option is disabled.

The boundary begins when a task commits to exit and enters cgroup accounting.
It continues through the final scheduler switch, deferred dead handling,
subsystem release callbacks, and the last css-set reference release.

Rust owns subsystem callback order, css-set task detachment, dying-leader
publication, deadline and freeze handling, the PREEMPT_RT deferred path,
release callback dispatch, final task-list removal, and css-set release. C
retains shared layouts, controller tables, locks, list operations, refcount
atomics, scheduler predicates, and lazy IRQ-work delivery.

Rust-owned sequence
-------------------

The implementation in ``rust/kernel/cgroup_exit_sequence.rs`` owns these
transitions:

1. Read the registered exit callback mask and run each selected controller in
   subsystem order.
2. Select synchronous dead handling or a PREEMPT_RT deferred handoff.
3. On PREEMPT_RT, acquire one task reference, enqueue the task, and queue lazy
   IRQ work.
4. Under the css-set IRQ-save lock, verify the task still has a linked cgroup
   list node.
5. Remove the task from the live css-set list and decrement the css-set task
   count.
6. Publish an exiting group leader on ``dying_tasks`` while another member of
   its signal group remains live.
7. Decrement deadline-cgroup accounting for a deadline task.
8. Preserve the frozen-task diagnostic and update a non-kthread default
   cgroup when required.
9. Run release callbacks selected by the registered release mask.
10. In final free, skip active css-task iterators, remove a linked list node,
    and release the task's css-set reference.

The exit and release masks select only registered callbacks. Rust preserves
the increasing subsystem identifier order used by the original iterator.
Null table entries are ignored.

Entry points and retained boundary
----------------------------------

Rust directly defines the four production entries. It also defines
``rust_cgroup_task_dead_sync()`` for the C lazy IRQ-work drainer to call one
deferred dead transition. Native ``rust/kernel.o`` contains the definitions.
Native ``kernel/cgroup/cgroup.o`` contains no C definition for the four public
entries.

The helper ABI is in ``include/linux/cgroup-exit-sequence-rust.h``. C keeps
these boundaries:

* Controller arrays, masks, and callback tables.
* CSS-set and list layouts and the ``css_set_lock`` region.
* Task, signal, scheduler, deadline, freeze, and thread-group predicates.
* Task reference acquisition and per-CPU deferred queues.
* ``put_css_set()`` and ordinary export metadata.

Each helper performs one primitive, predicate, lock operation, or existing
subsystem transition. No helper selects a Rust stage or changes callback
order.

Synchronous and deferred dead paths
-----------------------------------

The non-RT path executes the complete dead transition in the original
finish-task-switch context. The PREEMPT_RT path cannot take ``css_set_lock``
there. Rust therefore acquires a task reference, adds the task to the current
CPU's lockless list, and queues lazy IRQ work.

The C drainer removes a batch from the list. It calls the Rust synchronous
dead entry for each task and then drops the deferred task reference. Rust owns
the deferred decision and every state transition after the batch is drained.

The dead transition removes the task from the live list before it publishes a
dying leader or selects release state. The css-set count, populated state,
deadline accounting, and freeze update follow that removal under the same lock.

Thread groups and final release
-------------------------------

An exiting group leader can remain live from the signal-group perspective
while another thread still exists. Rust moves that leader to ``dying_tasks``.
The last group member then completes the normal dead transition.

Final free still handles a linked cgroup list node. Rust skips active css-task
iterators before removal so no iterator retains a task at zero references.
After the list operation it releases the css-set reference.

Focused KUnit
-------------

``CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST`` adds three cases:

* Stop one real kernel thread and verify exit, dead, release, and free.
* Stop four kernel threads concurrently.
* Exit a group leader while its worker remains alive. Verify the leader is
  published on ``dying_tasks``, exit the worker, reap the group, and verify the
  final free path removes the linked list node.

Native counters verify exit and release callbacks, synchronous or deferred
dead handling, dying publication, release, free, and final list removal.
Fallback and C-only configurations run the same real task lifecycle cases
without Rust counters.

There is no fallible allocation or user-copy step inside this irreversible
sequence. The concurrency and thread-group cases therefore provide the failure
and rollback coverage. They require the real scheduler, css-set, signal, and
release paths instead of simulated task state.

Validation record
-----------------

The focused matrix is complete:

===============  ==============================  =======  =======
Configuration    Features                        SMP4     SMP1
===============  ==============================  =======  =======
Native           PREEMPT_RT, Rust entry          3 of 3   3 of 3
C fallback       Rust enabled, C entry           3 of 3   3 of 3
C-only           ``CONFIG_RUST=n``               3 of 3   3 of 3
KASAN            Rust entry, generic KASAN       3 of 3   3 of 3
Lockdep          PREEMPT_RT, PROVE_LOCKING       3 of 3   3 of 3
===============  ==============================  =======  =======

The native SMP4 all-suite run passed 245 cases with one expected skip and no
failures. The native SMP1 all-suite run passed 232 cases and skipped 12
non-SMP cases. Two existing TCP listener ordering cases failed in that mixed
run. The isolated TCP suite then passed all 8 cases. No cgroup exit failure,
WARN, BUG, Oops, KASAN report, lockdep complaint, or refcount report occurred.

A native production build with this package's KUnit counters disabled passed
Clippy and Rustdoc. Its four-vCPU boot reached the expected missing root
filesystem panic and reported no other warning or diagnostic.

Symbol inspection shows one strong definition of each production entry in
native ``rust/kernel.o`` and one strong definition for each entry in fallback
and C-only ``kernel/cgroup/cgroup.o``. Each linked image has one strong
definition per entry and no unresolved symbol. No public entry, deferred sync
entry, helper, or test counter has a ``Module.symvers`` entry. The production
Rust object contains no test counter definition.

Risk and reopening conditions
-----------------------------

A wrong callback mask or order can violate subsystem teardown dependencies.
Moving a task without updating the css-set count or populated state can expose
an incorrect membership view. Publishing a dying leader too early or too late
can lose cgroup visibility for the remaining signal group.

A wrong PREEMPT_RT decision can sleep in finish-task-switch context or delay
the dead transition indefinitely. Missing task references can expose a freed
task to lazy IRQ work. A final free path that removes a list node after
iterator access or releases the css-set twice can cause use-after-free or
refcount failure.

Reopen this boundary if controller registration, css-set movement, dying-task
iteration, signal group accounting, deadline or freeze accounting,
finish-task-switch context, lazy IRQ work, task release, final task free, or
css-set reference rules change.
