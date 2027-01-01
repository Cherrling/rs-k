.. SPDX-License-Identifier: GPL-2.0

Wave 8 native scheduler autogroup state
=======================================

Scope
-----

This package owns the closed lifetime of a scheduler autogroup from creation
through signal attachment, thread migration, selection, reference transfer,
and final release. It covers the permanent default autogroup, dynamic
autogroup creation, the ``task_group`` link established by an autogroup,
signal ownership, fork and exit reference transfer, the ``noautogroup`` boot
switch, nice updates, proc display, path formatting, and the final storage
free.

Rust directly defines thirteen production entries in
``rust/kernel/sched_autogroup.rs`` and owns creation and publication order,
reference transfer and final-destroy decisions, signal-lock scope, movement of
every thread in a thread group, failure injection and rollback, nice-update
rollback, path and display decisions, and final release. The complete C
implementation remains guarded and independently buildable.

``CONFIG_RUST_SCHED_AUTOGROUP_STATE`` depends on ``RUST`` and
``SCHED_AUTOGROUP`` and defaults to enabled.
``CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST`` depends on ``KUNIT`` and
``SCHED_AUTOGROUP`` and defaults to ``KUNIT_ALL_TESTS``. The public lifecycle
case runs with both the native Rust and complete C implementations.

Production entries
------------------

Rust directly defines these thirteen production entries:

* ``autogroup_init()`` -- initializes the permanent default autogroup for the
  initial task; boot initialization, unexported.
* ``autogroup_free()`` -- final storage free after the frozen scheduler RCU
  lifecycle; unexported.
* ``task_wants_autogroup()`` -- root-group and ``PF_EXITING`` selection;
  unexported.
* ``autogroup_task_group()`` -- selects the autogroup task group for fork and
  scheduler-move callers; unexported.
* ``sched_autogroup_exit_task()`` -- enters the frozen scheduler move for a
  retiring task; unexported.
* ``sched_autogroup_create_attach()`` -- creates and publishes a fresh
  autogroup to every thread of a task; ordinary export.
* ``sched_autogroup_detach()`` -- attaches the permanent default autogroup;
  ordinary export.
* ``sched_autogroup_fork()`` -- transfers a pinned reference into a new
  signal; unexported.
* ``sched_autogroup_exit()`` -- drops the final-signal reference and makes
  the final-destroy decision; unexported.
* ``setup_autogroup()`` -- handles the boot-time ``noautogroup`` switch;
  unexported.
* ``proc_sched_autogroup_set_nice()`` -- validates authorization, rate
  limits, shares, and the transactional nice update; unexported.
* ``proc_sched_autogroup_show_task()`` -- pins, checks, reads, and formats
  the proc-visible autogroup state; unexported.
* ``autogroup_path()`` -- formats the path for a linked task group;
  unexported.

No selected C entry is a tail-call shell. The original C bodies for twelve
entries remain in the guarded fallback body of ``kernel/sched/autogroup.c``.
The original C-only selector body for ``autogroup_task_group()`` remains in
the fallback branch of ``kernel/sched/autogroup.h`` as a noinline object so
its ownership is observable. The two ordinary export records remain outside
both implementation branches.

``sched_autogroup_create_attach`` and ``sched_autogroup_detach`` retain their
ordinary export class in Native, Fallback, C-only, and Production. The other
eleven entries remain unexported. Rust's automatic exporter skips all
thirteen names; C supplies the two retained ordinary export records.

State transitions
-----------------

``autogroup_init()`` initializes the static default autogroup's task-group
link, reference, rwsem, and initial-task signal pointer, then enters the
original early sysctl registration boundary. ``autogroup_free()`` recognizes
a linked autogroup and performs the final storage free only from the frozen
scheduler's RCU free callback.

``task_wants_autogroup()`` selects only from the root task group and rejects a
task with ``PF_EXITING``. ``autogroup_task_group()`` first applies the
retained global enable policy, then the same eligibility rule, and projects
the selected signal-owned task group.

``sched_autogroup_create_attach()`` allocates an ``autogroup`` and a child
task group, initializes both retained layouts, links them in the original
order, online-publishes the task group, acquires the replacement signal
reference, publishes it while holding the task's signal-handler lock, moves
every thread in the locked thread list, and then releases the construction
reference. The initial default is returned with its own reference when
allocation or task-group creation fails.

Publication acquires the replacement reference before the signal pointer is
changed. A failed thread move restores the previous signal pointer, moves
every thread back while the same signal lock remains held, unlocks, and drops
the unpublished replacement reference. The old signal reference is not
released until the successful publication and thread movement have completed.
``sched_autogroup_detach()`` follows the same transaction with the permanent
default autogroup.

``sched_autogroup_fork()`` pins the current signal's autogroup through the
signal-handler lock, increments its reference before unlocking, and publishes
that owned reference into the newly constructed signal.
``sched_autogroup_exit()`` takes the pointer from a final signal and drops its
owned reference. The final decrement enters the Rust destroy sequence:
project the task group, clear RT aliases, release it through the frozen
scheduler, and request the frozen scheduler's delayed RCU group destroy.

``setup_autogroup()`` disables the global scheduler autogroup policy and
returns the original initcall value. ``proc_sched_autogroup_set_nice()``
checks niceness, security, capability and resource limits, and the
non-administrator throttle before updating the timestamp and pinning the
autogroup. It computes shares through the retained speculation and
scheduler-weight boundary, holds the autogroup rwsem across the frozen shares
transaction, publishes the nice field only after success, unlocks, and drops
its reference. A shares failure leaves both persisted nice state and
reference ownership unchanged.

``proc_sched_autogroup_show_task()`` pins the autogroup before confirming its
task-group link, holds the read rwsem only around id, nice, and seq-file
formatting, unlocks, and drops the reference on both empty and populated
paths. ``autogroup_path()`` returns zero for an unlinked task group and
otherwise formats only the stable published id.

Five Native failure points occur at:

1. autogroup allocation, before any object exists;
2. child task-group creation, after autogroup allocation but before linkage;
3. attach publication, after the replacement reference is acquired and before
   the signal pointer changes;
4. movement of a published thread group, after publication and a first move,
   requiring complete previous-pointer and thread-list rollback;
5. the nice shares transaction, after the write lock is acquired and before
   the nice field may change.

Each failure has a clean retry path. Production paths contain no artificial
failures.

Ownership and concurrency
-------------------------

The ``struct autogroup``, ``struct task_group``, ``struct signal_struct``, and
``struct task_struct`` layouts, reference and rwsem fields, task-group link,
and signal pointer stay in C because they cross scheduler, fork, exit, proc,
and group-scheduler users. C also retains the ``kref`` and ``rwsem``
primitives, signal-handler locks, thread-list traversal, frozen task-group
creation, online, release, destroy, movement, and shares transactions, RT
alias operations, the writable global policy and throttle timestamp, sysctl
and proc registration, security and capability checks, formatting, and RCU
free execution.

The signal owns one autogroup reference. The construction path owns another
until it releases that reference after publication. A read or display
operation owns an independent temporary reference. Rust makes every acquire,
transfer, drop, and final-destroy decision; C executes the retained atomic
reference, lock, and scheduler operations. Under the signal-handler lock the
signal pointer and locked thread list are stable. The new signal pointer
becomes visible only after its replacement reference exists. Rollback restores
the old pointer before returning every thread to its old group and only then
releases the unpublished replacement reference.

The autogroup write rwsem serializes the nice field against the frozen
task-group shares transaction. The read rwsem protects the matching display
snapshot. A task-group reference keeps the associated autogroup live through
selection, display, and path use. The final destroy makes the group
unreachable before the frozen scheduler release, and the frozen scheduler owns
delayed RCU retirement. Rust does not free storage before that callback.

Distinct signals, tasks, and autogroups can create, attach, detach, display,
and retire concurrently while sharing the global id sequence, policy,
throttle timestamp, and scheduler locks. Rust uses atomics only for the id,
test stages, and injected-failure selection, introduces no hidden lock, and
relies on the retained signal, autogroup, task, and scheduler serialization.
Reference and publication ownership prevent a distinct object from observing
a partially constructed or already retired autogroup.

Retained helpers
----------------

C retains exactly 54 helpers with the prefix
``rust_helper_sched_autogroup_``. Declarations are in
``include/linux/sched-autogroup-state-rust.h`` and definitions are in
``kernel/sched/autogroup.c``:

* default/root projection and autogroup/task-group layout field access;
* allocation, final storage free, identity and nice field operations;
* ``kref`` initialization, acquisition, decrement, rwsem initialization,
  read/write lock and unlock;
* signal-handler lock and unlock, current/task selection, signal pointer
  projection and publication, task-exit and thread-list projections;
* frozen task-group create, online, RT-resource attachment and clearing,
  link publication, release, destroy, task move, and shares update;
* policy get and disable, early sysctl registration, and retained warnings;
* security, capability, jiffies/HZ, throttle timestamp, and wrap-safe time
  comparisons;
* scheduler shares selection, seq-file formatting, and path formatting.

Each helper has one narrow owner boundary, is unexported, transfers no
control back into a selected production entry, and is disassembled as a
nonempty C object. The five Native test controls use the distinct prefix
``rust_sched_autogroup_test_`` and are not helpers.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, Native
adjacent, RT adjacent, and RT-group direct roles compile the Rust state
machine. Native, KASAN Native, KCSAN, Native adjacent, RT adjacent, and
RT-group KUnit roles contain the five Rust test controls.

With ``CONFIG_RUST_SCHED_AUTOGROUP_STATE`` disabled, all thirteen original C
definitions remain complete. C-only disables ``CONFIG_RUST`` and builds the
binary-tree task-group fallback independently. The disabled-autogroup branch
retains the original no-op inline behavior and exposes no package definition
or helper. Fallback and C-only objects contain no Rust production definition
or Rust control leakage.

Focused and adjacent tests
--------------------------

The focused suite is ``sched-autogroup-state`` in
``lib/tests/test_sched_autogroup_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=sched-autogroup-state
   kunit.filter_glob=sched-autogroup-state.sched_autogroup_test_public_lifecycle
   kunit.filter_glob=sched-autogroup-state.sched_autogroup_test_reference_state
   kunit.filter_glob=sched-autogroup-state.sched_autogroup_test_selection_state
   kunit.filter_glob=sched-autogroup-state.sched_autogroup_test_nice_update_state
   kunit.filter_glob=sched-autogroup-state.sched_autogroup_test_failure_rollback
   kunit.filter_glob=sched-autogroup-state.sched_autogroup_test_concurrent_four_workers

Direct roles run all six cases. Fallback-test, C-only-test, and KASAN-test run
the public real-lifecycle case through the complete C implementation. The
public case exercises the actual signal, task-group, shares, refcount, and RCU
paths. Native-only cases cover independent reference transfer and delayed
free, root and exiting selection, global policy changes, successful and rolled
back nice transactions, all five injected failures with retry, and four
isolated workers performing eight create/detach cycles each at SMP4. SMP1
skips only the four-worker case. In inverse roles, two RCU barriers establish
that the unobserved C release callbacks have drained.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=signal_struct_copy
   kunit.filter_glob=task_exit_orchestration
   kunit.filter_glob=cgroup_exit_sequence
   kunit.filter_glob=task_group_exit_sync
   kunit.filter_glob=sched_uclamp
   kunit.filter_glob=sched_cfs_bandwidth

They cover signal-structure construction, task-exit orchestration, cgroup exit
sequencing, task-group exit synchronization, utilization clamp, and CFS
bandwidth across the Native, Fallback, C-only, KASAN, and real PREEMPT_RT
adjacent roles.

Verification evidence
---------------------

The final matrices pass 15 ``LLVM=1 W=1`` roles with zero compiler diagnostics;
18 focused starts select 78 cases with 72 passes, six expected SMP1 skips,
and no failures; 13 exact-selector starts pass all 18 selected suite/case
results; 60 accepted adjacent starts select and pass all 286 effective cases
with no skip or fail; and ten startup-only SMP1/SMP4 frames contain only the
expected missing-root panic. Object ownership covers 15 roles, disassembly
covers eight direct roles, strict-frame restoration covers 11 roles and 38
objects with exact configuration and object restoration, all 48
external-module probes pass, and all seven negative gates reject their
intended mutations. Native and Production Clippy and rustdoc are clean;
restored objects after Clippy are byte-identical to the formatted final
builds.

Strict checkpatch reports zero findings with explicit project-policy ignores
for export metadata placement, cross-tree paths, open-ended continuations
shaped by clang-format, the already documented ``noautogroup`` boot
parameter, and the two original printk ratelimit forms. Those printk calls
retain the established process-global ratelimit state; replacing them with
per-callsite macros would change the retained failure-diagnostic contract.

One initial RT-adjacent SMP4 ``signal_struct_copy`` display returned before
the KTAP suite conclusion under twenty concurrent QEMU instances. A direct
replay completed all three cases, and the complete RT-adjacent role then
passed all 12 starts at lower concurrency. Both the truncated log and the
successful replays remain archived.

Two narrow support commits are part of the package baseline. The
``task_exit_orchestration`` adjacent suite on SMP1 could snapshot immediately
after ``kthread_stop_put()`` returned but before the final Rust exit counter
published. The first support commit waits for that final dead counter; the
second guards the wait in inverse builds where no observation field exists.
The production task-exit state machine is unchanged.

External-module ABI
-------------------

GPL and proprietary modules accept the shared task and signal layout
compilation and link the two ordinary exports
``sched_autogroup_create_attach()`` and ``sched_autogroup_detach()``. Both
license classes reject all eleven unexported production entries, all 54
helpers, and all five Native controls. The retained GPL-only ``flush_work()``
probe verifies that the module license classification mechanism is active.

Risk: A reference, signal-pointer, or thread-move defect can publish an
autogroup without an owned reference, free it while another signal still owns
it, leave a rolled-back thread in the new group, move a thread list in the
wrong order, or release the previous reference before publication is stable.
A nice or display defect can leak a reference, update shares without the nice
field, publish a partial snapshot without the autogroup rwsem, bypass the
throttle, or lose RT aliases before scheduler release. A configuration defect
can retain a C tail-call adapter, omit a direct definition, leak a helper or
control, lose the complete fallback, change an ordinary export category, or
make Native and inverse behavior diverge.

Exit condition: Remove a retained helper only when Rust can own its scheduler,
signal, reference, rwsem, task-group, policy, proc, security, formatting, or
export boundary without changing layout, lock scope, publication order,
thread movement, rollback, final release, concurrency, or external-module ABI.
The package exits only after all thirteen entries are direct Rust definitions,
the complete 54-helper boundary and 5 controls pass ownership and
disassembly checks, Fallback and C-only remain independently buildable, and
every required build, focused, failure, concurrency, adjacent, startup,
strict-frame, ABI, negative-gate, lint, documentation, and package check
passes.
