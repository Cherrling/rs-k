.. SPDX-License-Identifier: GPL-2.0

Native Rust task exit orchestration
===================================

Status and scope
----------------

``CONFIG_RUST_TASK_EXIT_ORCHESTRATION`` selects native Rust for the production
``do_exit()`` control flow. The native build excludes the original C entry.
The complete C implementation remains available when this option is disabled.

This package starts after a task has committed to exit. It ends when the task
has released its exit-time resources and handed its final state to the
scheduler. The boundary connects the existing native Rust task group
synchronization, signal exit, address-space exit, parent notification, and
task-work entries into one production control flow.

Rust owns the irreversible order, group-death decisions, optional resource
selection, and final scheduling handoff. C owns diagnostic checks, subsystem
locks, shared layouts, and cleanup primitives.

The package excludes kthread metadata, signal state algorithms, accounting,
file and namespace descriptors, task work, parent notification, RCU policy,
cgroup and architecture hooks, optional resources, and final context switch.
Each retained helper performs one primitive, predicate, or subsystem callback.

Rust-owned state machine
------------------------

The implementation in ``rust/kernel/task_exit_orchestration.rs`` owns these
decisions and transitions:

1. Check interrupt and block-plug context with the original diagnostics.
2. Notify the kthread metadata only when the task is a kernel thread.
3. Enter KCOV and KMSAN exit handling.
4. Synchronize the thread group and publish the ptrace exit event.
5. Retire user events, io_uring files, and MM CID state.
6. Enter signal exit and release seccomp state.
7. Flush task accounting and decrement the live-thread count.
8. Select final-group timer, global-init, and RSS handling.
9. Select process accounting, tty audit, and controlling-tty teardown.
10. Publish the exit code before task statistics and trace events.
11. Stop sampling, flush deferred unwinds, and destroy the address space.
12. Retire System V semaphore and shared-memory state.
13. Retire files, fs context, namespaces, task work, and architecture state.
14. Retire autogroup, cgroup, and hardware-breakpoint state.
15. Start Tasks-RCU exit protection.
16. Reparent children and notify the parent.
17. Notify the process connector and release the memory policy.
18. Select optional futex, I/O context, splice-pipe, and page-fragment release.
19. Flush stack accounting and diagnostics.
20. Move leaked dirty-page accounting with preemption disabled.
21. Leave RCU, finish Tasks-RCU exit, and release lockdep task state.
22. Hand the task to ``do_task_dead()`` without returning.

There are no fallible operations after the exit commitment. Failure injection
would require returning to a partially destroyed task, which has no recovery
contract. The tests therefore use real terminal exits, concurrent exits, and
stage counters that require every mandatory transition.

Entry point and retained boundary
---------------------------------

Rust directly defines the production ``do_exit()`` entry. Native
``rust/kernel.o`` contains the definition and preserves the original
``EXPORT_SYMBOL(do_exit)``. Native ``kernel/exit.o`` contains only an undefined
reference. Fallback and C-only objects define the C entry.

C retains the shared layouts and these primitive or subsystem boundaries:

* Context diagnostics and kthread metadata.
* KCOV, KMSAN, ptrace, user-event, io_uring, and MM CID transitions.
* Signal, seccomp, accounting, timer, audit, taskstats, trace, and perf hooks.
* Address-space, semaphore, shared-memory, file, fs, namespace, and task-work
  teardown.
* Autogroup, cgroup, hardware-breakpoint, memory-policy, cgroup page-fragment,
  stack, RCU, lockdep, and scheduler hooks.
* Group-death detection and the global-init panic.
* The complete C fallback entry.

The helper ABI is in ``include/linux/task-exit-orchestration-rust.h``. The
helpers do not select stages, combine optional resources, or change the final
order. No helper or native test counter has a ``Module.symvers`` entry.

Terminal ordering
-----------------

The task publishes ``PF_EXITING`` and retires signal delivery before it
destroys the address space. Accounting and trace hooks run after the exit code
is fixed. Perf and deferred unwinds stop before address-space teardown.

Parent notification runs after file, namespace, task-work, cgroup, and RCU
state are ready for release. Child reparenting therefore cannot observe a
task that still owns incompatible exit-time resources.

Preemption remains disabled while Rust transfers dirty-page accounting to the
per-CPU leak counter. RCU and Tasks-RCU finish after that transfer. The final
lockdep release is the last operation before ``do_task_dead()``.

Focused KUnit
-------------

``CONFIG_TASK_EXIT_ORCHESTRATION_KUNIT_TEST`` adds two cases:

* Stop a real kernel thread and verify its exit code and every mandatory Rust
  stage.
* Stop four kernel threads concurrently and verify all exits and stage counts.

The tests run with native Rust, C fallback, and C-only configurations. The
native cases also verify entry and final-death counters. Existing signal exit,
thread-group exit, parent notification, and task-release suites provide the
adjacent cross-layer coverage.

Validation record
-----------------

The following focused and adjacent results are complete:

===============  ==============================  =======  =======
Configuration    Features                        SMP4     SMP1
===============  ==============================  =======  =======
Native           PREEMPT_RT, Rust entry          2 of 2   2 of 2
C fallback       Rust enabled, C entry           2 of 2   2 of 2
C-only           ``CONFIG_RUST=n``               2 of 2   2 of 2
KASAN            Rust entry, generic KASAN       2 of 2   2 of 2
Lockdep          PREEMPT_RT, PROVE_LOCKING       2 of 2   2 of 2
===============  ==============================  =======  =======

The native ``*exit*`` adjacent filter passed all 10 cases at SMP4 and SMP1.
The filter covers exit orchestration, group synchronization, signal exit, and
parent notification. Fallback passed the same 10 cases at both CPU counts.
KASAN passed all 9 applicable cases at both CPU counts.

Lockdep passed all 10 adjacent cases at SMP4. Its SMP1 run missed one existing
``task_exit_notify_reparent`` counter sample. An isolated SMP1 rerun passed all
four notification cases. No lockdep report, BUG, Oops, or refcount report
occurred.

The native SMP4 all-suite run passed 242 cases with one expected skip and no
failures. A native SMP1 all-suite rerun reproduced the existing TCP receive
listener queue ordering issue. The TCP suite passed all 8 cases when run alone.

A native production build with this package's KUnit counters disabled passed
Clippy and Rustdoc. The four-vCPU boot reached the expected missing root
filesystem panic and reported no scheduler warning, BUG, Oops, KASAN report,
lockdep complaint, or refcount report.

Risk and reopening conditions
-----------------------------

A wrong ordering can destroy an address space before sampling or unwind exit
finishes. It can notify a parent before task resources are release-safe.
A wrong group-death decision can skip final accounting, tty, timer, or
global-init handling.

A missed optional resource can leak a futex cache, I/O context, splice pipe, or
page-fragment reference. A wrong RCU transition can free task state while a
reader still observes it. A missing final lockdep release can retain stale lock
dependency state.

Reopen this boundary if context validation, kthread handling, group-death
selection, accounting, signal and address-space order, parent notification,
task-work, cgroup, autogroup, optional resource release, RCU, lockdep, or the
final scheduler handoff changes.
