.. SPDX-License-Identifier: GPL-2.0

Wave 7 native block-throttle state
==================================

Scope
-----

This package moves block-throttle group lifecycle, limit carryover,
configuration updates, queue initialization and teardown, bio admission,
rate charging, slice replenishment, hierarchical dispatch, timer and
workqueue progression, cancellation, and final release into native Rust.
``CONFIG_RUST_BLOCK_THROTTLE_STATE`` depends on ``RUST``, ``BLOCK``,
``BLK_DEV_THROTTLING``, and ``RUST_REQUEST_TIMEOUT_STATE``.
It is enabled by default when those dependencies exist.
Disabling the option restores complete C implementations.
C-only builds disable Rust migration.

Rust directly defines these fourteen production entries:

* ``throtl_pd_alloc()``
* ``throtl_pd_init()``
* ``throtl_pd_online()``
* ``throtl_pd_offline()``
* ``throtl_pd_free()``
* ``tg_release()``
* ``tg_update_carryover()``
* ``tg_conf_updated()``
* ``blk_throtl_init()``
* ``throtl_pending_timer_fn()``
* ``blk_throtl_dispatch_work_fn()``
* ``blk_throtl_cancel_bios()``
* ``__blk_throtl_bio()``
* ``blk_throtl_exit()``

All fourteen entries remain unexported.

Rust owns policy allocation and rollback, policy initialization and online
state, offline draining, timer removal and RCU release, carryover calculation,
configuration publication, queue activation rollback, service-tree ordering,
round-robin queue selection, read/write quota, slice accounting and
replenishment, bio charging, hierarchical transfer, dispatch timing,
round-robin cancellation order, and final queue teardown.
C retains group, policy, service-queue, qnode, bio-list, queue, timer, work,
reference, list, tree, lock, RCU, timer, workqueue, allocator, bio, time,
arithmetic, and diagnostic layouts and primitives.
C also retains complete fallback and C-only implementations.

Call composition
----------------

``throtl_pd_alloc()`` allocates one zeroed throttle group at the disk NUMA
node. It initializes byte and I/O statistics in order, unwinds a second
statistic failure through the first, and frees the partial allocation.
It then initializes the service queue, four qnodes, the red-black node, and
direct byte and I/O limits.

``throtl_pd_init()`` assigns the top-level throttle data and selects the
hierarchical parent service queue only when the default cgroup hierarchy has
a parent. Flat-hierarchy groups attach directly to throttle data.
``throtl_pd_online()`` refreshes inherited rule flags.
``throtl_pd_offline()`` marks a group as canceling and forces pending dispatch.
``throtl_pd_free()`` synchronously removes the pending timer and publishes an
RCU release. ``tg_release()`` releases both aggregated statistics and the
group allocation.

``tg_update_carryover()`` converts bytes and I/O already allowed in the prior
slice into negative debt for the new limit. Empty directions reset to zero.
``tg_conf_updated()`` walks the affected subtree under RCU, refreshes rule
flags, restarts both slices without clearing current debt, and updates the
pending tree and timer when the group is active.

``blk_throtl_init()`` allocates and initializes throttle data and its dispatch
work. It freezes and quiesces the request queue, publishes queue state, and
activates the cgroup policy. Activation failure removes the published queue
pointer before releasing throttle data. Every path unquiesces and unfreezes
the queue in reverse order.

``throtl_pending_timer_fn()`` resolves the request queue from throttle data or
the group policy, takes the queue lock, and repeatedly selects ready groups.
Rust dispatches up to the read/write group quantum, chooses the next pending
group, updates its deadline, and either arms the timer or releases and
reacquires the lock while the dispatch window remains open. Progress reaches
the parent timer or top-level dispatch work.

``blk_throtl_dispatch_work_fn()`` drains both top-level directions under the
queue lock, starts one retained block plug, submits each ready bio in order,
and finishes the plug.

``blk_throtl_cancel_bios()`` visits groups in descendant-post order, marks
each canceling once, removes every qnode and queued bio under the queue lock,
updates top-level queued counts, and completes all collected bios with I/O
errors after lock release.

``__blk_throtl_bio()`` admits a bio from its cgroup group toward throttle
data. At each active group, Rust tests BPS first, charges bytes, tests IOPS,
charges I/Os, or applies root-bypass charging. The first limiting group owns
the queue entry. Rust reserves one queue reference, appends the bio to the
correct BPS or IOPS list, preserves FIFO order, enqueues the group, and
forces timer publication when a direction became active.

``blk_throtl_exit()`` removes the top-level timer, waits for dispatch work,
and releases throttle data.

Retained helpers
----------------

The package adds 86 unexported helpers with the
``rust_helper_block_throttle_`` prefix. All helpers are local to
``block/blk-throttle.o``.

The helpers retain group, queue, policy, service-queue, qnode, timer, work,
RCU, and bio-list conversions. They retain allocation, initialization,
red-black insertion and removal, list operations, queue references, lock and
RCU sections, timer operations, work publication, queue freeze and quiesce,
policy activation, bio fields and flags, bio completion and submission, plug
operations, time comparisons and rounding, overflow-preserving arithmetic,
trace formatting, and diagnostics.

The helpers do not choose BPS versus IOPS queues, service-tree insertion
order, dispatch order or quantum, slice policy, carryover signs, cancellation
order, rollback, or final ownership. They remain behind the native C objects.

Failure behavior
----------------

The native failure case injects one stop at each of thirteen observed
production stages:
policy allocation, policy initialization, online update, offline drain,
policy release, queue initialization, queue exit, carryover, configuration
update, bio admission, pending timer, dispatch work, and bio cancellation.

Each stop occurs before the stage changes its owned state. The test verifies
that the stop is consumed once, that the remaining stages do not run, and
that the controls can reset observation and failure state.
The same control set drives valid lifecycle, carryover, direct-admission, and
pending-timer recovery paths.

The controls report thirteen consumed stage observations.
They can reset all counters and trace state.

KUnit isolation
---------------

The ``block_throttle_state`` suite has six common cases in
``lib/tests/test_block_throttle_state.c``:

* Unlimited admission covers direct pass without queue state.
* BPS admission covers queued bytes, qnode activation, cancellation, and
  rollback to empty state.
* IOPS admission covers the separate I/O queue and cancellation.
* Root bypass covers direct charging for priority-inversion traffic.
* FIFO covers two ordered BPS bios and cancellation completion order.
* Four coordinated workers cover concurrent admission and cancellation under
  the retained queue lock.

Four native-only cases cover:

* Failure recovery covers all thirteen observed stages and their recovery
  paths.
* Lifecycle covers policy allocation, initialization, online state, offline
  draining, RCU release, queue activation, policy publication, and teardown.
* Carryover and configuration cover negative BPS and IOPS debt, slice restart,
  and direct admission under carryover credit.
* Pending timer covers timer selection, dispatch transfer, work publication,
  completion, and queue release.

The KUnit object is ``lib/tests/test_block_throttle_state.o``.
The seven controls use the ``rust_block_throttle_state_test_`` prefix.
The controls exist only with the native Rust implementation and focused KUnit
option.
Formal Fallback, non-direct KASAN, and C-only builds disable this option.
Their behavior runs use auxiliary ``fallback-test``, ``conly-test``, and
``kasan-test`` configurations.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all fourteen selected entries.
Their C objects contain no package helper.
C-only has no Rust migration object.
Fallback and non-direct KASAN Rust objects define no package production entry,
helper, or test control.

All fourteen production entries, all 86 helpers, and all seven controls
remain unexported.
No package symbol appears in any formal ``vmlinux.symvers``.
Modpost rejects module probes for every entry, helper, and control.

Build and runtime evidence
--------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT
with lockdep, and Production builds use ``LLVM=1 W=1``.
Their final logs report no compiler warning or error in changed files.
Final formal images are Native ``#53``, Fallback ``#12``, C-only ``#12``,
KASAN ``#12``, KASAN Native ``#19``, KCSAN ``#18``, PREEMPT_RT ``#17``,
and Production ``#14``.
Auxiliary Fallback, C-only, and KASAN test images are ``#14``, ``#14``, and
``#13``.

Native, KASAN Native, KCSAN, and PREEMPT_RT pass all ten cases at SMP1 and
SMP4.
Auxiliary Fallback, C-only, and KASAN test configurations pass all six common
cases at SMP1 and SMP4.
SMP1 skips only the four-worker concurrency case.
KCSAN uses ``nohz=off``.
The 14 focused runs cover 116 selected cases.
They pass 109 cases, skip seven expected SMP1 cases, and report no failure.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Each check reaches only the expected missing-root panic and reports no other
runtime diagnostic.

An adjacent Native SMP4 image ``#11`` passes five existing block suites:
``elevator_switch_state`` passes 16 of 16,
``blk_mq_scheduler_state`` passes 12 of 12,
``blk_mq_request_timeout_state`` passes 10 of 10,
``blk_mq_request_state`` passes 8 of 8, and
``block_request_queue_state`` passes 4 of 4.

KASAN, KASAN Native, and the KASAN test configuration pass strict 2048-byte
frame checks for eight object instances.
Every object restores byte for byte under default compilation.

Object and ABI evidence
-----------------------

The object audit covers 112 non-empty production-entry definitions across
the eight formal classes with 14564 combined disassembled instructions.
It also covers 430 helper definitions with 10760 instructions and 28 isolated
control definitions with 485 instructions.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all fourteen production entries.
Their C objects define none of the entries and retain exactly 86 helpers in
each direct C class.
Native, KASAN Native, KCSAN, and PREEMPT_RT Rust objects also define the seven
isolated controls.
Production Rust defines no control.
Fallback, non-direct KASAN, and C-only C objects retain all fourteen complete
entry bodies and no package helper or control.
Their Rust objects define no package production entry, helper, or control.
C-only has no Rust migration object.

Every helper, control, and production entry is unexported.
External-module probes reject all fourteen entries, all 86 helpers, and all
seven controls.
Clippy passes Native and Production.
After restoring standard compilation, every Rust object matches its standard
baseline byte for byte.
Focused Sphinx completes with only the existing cross-directory
``kernel-docs`` and ``getting_llvm`` reference warnings.
Neither warning refers to this package.
Rustdoc, strict checkpatch, changed-hunk formatting, ``git diff --check``,
and seven negative package gates pass.

Risk
----

A lifecycle defect can leak a qnode reference, release a group before its
timer stops, reuse throttle data after activation failure, or move work
ownership while the queue lock is held.
A tree or queue defect can break round-robin fairness, dispatch from the wrong
direction, corrupt a pending tree, or retain a timer for an empty group.
A rate defect can apply the wrong carryover sign, use mismatched overflow
semantics, overcharge a limit, or resume too early.
A cancellation or helper defect can release a bio before removal, stop before
draining descendants, or move throttle policy into C.

Exit condition: Rust directly defines all fourteen production entries and
owns allocation, lifecycle, carryover, configuration, service-tree, rate,
dispatch, timer, work, cancellation, rollback, and cleanup policy, while C
retains only the named layouts and primitives with complete Fallback,
non-direct KASAN, and C-only implementations.
Native, KASAN Native, KCSAN, PREEMPT_RT, and the auxiliary configurations must
pass the symbol, focused, fallback, adjacent, strict-frame, startup,
disassembly, lint, documentation, external-module, and package gates.
