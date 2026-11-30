.. SPDX-License-Identifier: GPL-2.0

Native Rust task fork control
=============================

Status and scope
----------------

``CONFIG_RUST_TASK_FORK_CONTROL`` selects native Rust for the production
``copy_process()`` control flow. The native build excludes the original C
entry. The complete C implementation remains available when this option is
disabled.

This package covers validation, subsystem construction order, failure depth,
rollback order, and task publication order for a new process or thread. It
starts after the caller enters ``copy_process()`` and ends when the unpublished
task has become visible with the caller's ownership reference intact.

The package excludes the implementation details of credentials, namespaces,
address spaces, signal structures, scheduler state, PID allocation, pidfds,
cgroups, tracepoints, and architecture thread setup. Those operations remain
C primitives. Rust decides when to call them, whether their result advances the
state machine, and which earlier resources to release on failure.

Rust-owned state machine
------------------------

The implementation in ``rust/kernel/task_fork_control.rs`` owns these
decisions:

1. Reject invalid clone flag combinations before state is acquired.
2. Install the delayed multiprocess-signal node and stop on a pending parent
   signal.
3. Duplicate the task and advance through execution state, credentials,
   accounting, policy, scheduling, performance, audit, security, file,
   filesystem, signal, memory, namespace, I/O, and architecture stages.
4. Reserve a PID, then prepare and publish a pidfd when requested.
5. Call cgroup admission and scheduler cgroup placement.
6. Take the task-list and signal-handler locks in the original order.
7. Publish parent, PID, signal group, thread group, child, and task-list state.
8. Open the final non-fallible callback, trace, performance, and OOM section
   only after the publication locks are released.
9. Select the exact cleanup depth when any fallible operation fails.
10. Remove the delayed signal node and convert every failure to an error
    pointer with the original error code.

The cleanup state records the last successful stage. A failure after a later
stage unwinds in reverse order through scheduler core state, cgroup admission,
pidfd reservation, PID ownership, architecture thread state, I/O context,
namespaces, address space, signal state, signal handlers, filesystem state,
semaphore undo state, security state, audit state, performance state,
scheduler state, policy state, delay accounting, credentials, and task memory.

The two publication-lock failure checks keep a distinct path. Rust releases
scheduler core state and both locks before entering the ordinary cgroup and
lower cleanup depth. This preserves the original rule that no failure path
exists after the final seccomp, PID-link, and task-list publication section.

Entry point and retained boundary
---------------------------------

Rust directly defines the production ``copy_process()`` entry. Native
``rust/kernel.o`` contains the definition. Native ``kernel/fork.o`` contains
only direct calls to that symbol from ``create_io_thread()``,
``kernel_clone()``, and ``fork_idle()``.

C retains the shared layouts and these primitive or subsystem boundaries:

* Task duplication and architecture thread setup.
* Signal, PID, namespace, cgroup, and pidfd layouts and allocation primitives.
* Credential, filesystem, file-table, signal-handler, memory, namespace, I/O,
  scheduler, security, audit, performance, and accounting operations.
* Task-list and signal-handler locks.
* RCU, user copy, topology, tracing, callbacks, and final task release.
* The complete C fallback entry.

The helper ABI is in ``include/linux/task-fork-control-rust.h``. Each helper
performs one layout-sensitive operation or one configuration boundary. Helpers
do not select the construction order or cleanup depth.

Construction and rollback
-------------------------

Rust snapshots the clone flags, validates the current task's signal and
namespace conditions, and creates the delayed signal node before task
duplication. The parent signal check runs before any task resource is
allocated.

Rust initializes execution state before transient task state. Credentials are
acquired before the resource-limit and thread-limit decisions. Delay
accounting, io_uring, kthread-private state, memory policy, scheduler policy,
performance events, audit state, security state, semaphore undo state, file
table, filesystem state, signal handlers, signal structure, address space,
namespaces, I/O context, and architecture thread state follow in dependency
order.

PID allocation follows architecture thread setup because the PID namespace is
copied with the address-space and namespace state. A pidfd is prepared before
the PID is attached to a task. Cgroup admission follows the pidfd because the
cgroup hook must see the final process identity.

Scheduler cgroup placement follows cgroup admission. Futex-hash ownership,
start times, and task-list insertion then make the task ready for publication.
Parent selection uses the original ``CLONE_PARENT`` and ``CLONE_THREAD``
rules. Group leaders publish children, PIDs, process counts, terminal state,
subreaper state, autoreap state, and delayed signals. Threads publish thread
counts, group-stop state, and thread-list membership.

Focused KUnit
-------------

``CONFIG_TASK_FORK_CONTROL_KUNIT_TEST`` adds six cases:

* Reject eleven deterministic invalid clone flag combinations.
* Create and stop a real kernel thread.
* Create a real ``CLONE_THREAD`` child, start it, and wait for its exit.
* Fail the pidfd user copy after a pidfd and file are reserved.
* Inject failures after task, credentials, scheduler, security, address-space,
  namespace, and PID acquisition.
* Create four kernel threads concurrently.

The failure cases verify one failure record and one cleanup record per
injected failure. Native success and concurrency cases also verify production
entry and completion counters. The failure matrix also verifies that the three
post-security failures after semaphore-undo acquisition release that state.
Fallback and C-only runs exercise the same flag, kernel-thread, thread-group,
and concurrency paths without reading Rust-only test counters.

Validation record
-----------------

The following focused results are complete:

===============  ==============================  =======  =======
Configuration    Features                        SMP4     SMP1
===============  ==============================  =======  =======
Native           PREEMPT_RT, Rust entry          6 of 6   6 of 6
C fallback       Rust enabled, C entry           5 of 5   5 of 5
C-only           ``CONFIG_RUST=n``               5 of 5   5 of 5
KASAN            Rust entry, generic KASAN       6 of 6   6 of 6
Lockdep          PREEMPT_RT, PROVE_LOCKING       6 of 6   6 of 6
===============  ==============================  =======  =======

The final native SMP4 all-suite run passed 229 cases with one skip and no
failures after a focused retry of the existing TCP listener queue case.
Clippy, Rustdoc, focused Sphinx, focused ``W=1``, Rustfmt, clang-format,
strict checkpatch, and ``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong validation decision can create a namespace or signal configuration
that later code cannot support. A wrong rollback depth can leak a resource,
release a shared resource twice, or expose a partially initialized task. A
wrong publication order can let another CPU observe a task without a parent,
PID, signal group, cgroup, or scheduler placement.

A wrong cgroup or futex-hash failure decision can retain admission state after
a failed fork. A wrong pidfd cleanup can leak a file or reserved descriptor. A
wrong thread-group decision can corrupt PID or signal reference counts.

Reopen this boundary if task duplication, signal construction, PID allocation,
pidfd preparation, cgroup admission, scheduler placement, task-list locking,
PID attachment, process publication, or any failure cleanup contract changes.
