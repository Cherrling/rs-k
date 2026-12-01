.. SPDX-License-Identifier: GPL-2.0

Wave 4 stage B checkpoint
=========================

Scope
-----

Stage B moves scheduler-class state transitions into Rust. It covers fair
enqueue and dequeue, runtime accounting, wake placement, idle sibling
selection, real-time placement and pickup, and deadline admission and pickup.

The baseline is ``78251788d7f4c820c9851c7785591f2267d7f007``. Each package
defines its production entries in Rust. Each package keeps complete C
fallback and C-only implementations.

The roadmap has 42 mandatory packages, with seven packages in each stage. The
Stage B package list is complete.

Package record
--------------

================  ============================  ==========================================
Order             Package                       Commit
================  ============================  ==========================================
B8                ``fair-enqueue-state``        ``88865536c327``
B9                ``fair-dequeue-state``        ``fc7d972c21ac``
B10               ``fair-runtime-accounting``   ``c01d7893df55``
B11               ``fair-wake-affine``          ``9a072ddc09dc``
B12               ``fair-idle-sibling``         ``3b926d6465a1``
B13               ``rt-place-pick``             ``b933db1950ac``
B14               ``deadline-admit-pick``       ``3c010b83bf1d``
================  ============================  ==========================================

Rust now owns these production decisions:

* Fair enqueue, dequeue, delay, hierarchy, and post-operation state.
* Runtime delta, clock, load, and utilization accounting order.
* Fair wake affinity, idle CPU, sibling, capacity, and fallback selection.
* Real-time wake placement, priority, group, and terminal pickup decisions.
* Deadline admission, bandwidth accounting order, wake placement, runnable
  gating, deadline-server retry, and terminal pickup decisions.

C retains scheduler and runqueue layout, policy predicates, clock and load
primitives, affinity and capacity helpers, priority and deadline trees,
root-domain bandwidth storage, CPUDL and later-runqueue search, locks, RCU,
server callbacks, balancing, and complete fallback definitions.

Integrated runtime gate
-----------------------

The final native image enabled all seven Stage B KUnit suites. It ran the full
KUnit set at SMP4 and SMP1:

====================  ===========  ===========  ===========
Suite                 SMP4 result  SMP1 result  Total cases
====================  ===========  ===========  ===========
sched_fair_enqueue    8 of 8       8 of 8       8
sched_fair_dequeue    8 of 8       8 of 8       8
sched_fair_runtime    6 of 6       6 of 6       6
sched_fair_wake       8 of 8       8 of 8       8
sched_fair_idle       9 of 9       9 of 9       9
sched_rt_place_pick   7 of 7       7 of 7       7
sched_dl_admit_pick   8 of 8       8 of 8       8
====================  ===========  ===========  ===========

SMP4 passed all 38 top-level suites. SMP1 passed 37 suites and had two
failures in the existing ``tcp_v4_receive_entry`` suite. The isolated TCP
suite passed 8 of 8 at SMP4 and SMP1. These failures do not block Stage B.

Diagnostic matrix
-----------------

The Stage B deadline package ran the complete final matrix after its last
code change:

================  ==============================  =======  =======
Configuration     Features                        SMP4     SMP1
================  ==============================  =======  =======
Native            PREEMPT_RT, Rust entries        8 of 8   8 of 8
C fallback        Rust enabled, C entries         3 of 3   3 of 3
C-only            ``CONFIG_RUST=n``               3 of 3   3 of 3
KASAN             Rust entry, generic KASAN       8 of 8   8 of 8
Lockdep           PREEMPT_RT, PROVE_LOCKING       8 of 8   8 of 8
================  ==============================  =======  =======

Every run reached the expected missing-root-filesystem panic. The KASAN runs
produced no KASAN report.

The production image disables the deadline KUnit test. Its ``W=1`` build has
no warnings. Production Rust defines ``sched_dl_overflow()``,
``select_task_rq_dl()``, and ``pick_task_dl()``. Native
``kernel/sched/build_policy.o`` keeps the helper boundary and undefined
references to all three entries. Fallback and C-only objects define their C
entries and expose no Rust production symbol. Helper and test symbols remain
unexported. Production SMP4 and SMP1 startup reached the expected
missing-root-filesystem panic.

Static gate
-----------

The final staged B14 tree passed strict checkpatch, targeted Rustfmt,
changed-hunk clang-format, production and KUnit Clippy, Rustdoc, focused
Sphinx, and ``git diff --check``. The only final Sphinx warning is the existing
unknown ``../process/kernel-docs`` reference.

Cross-package invariants
------------------------

The integrated matrix checks these Stage B contracts:

* Fair enqueue and dequeue preserve task state before scheduler-tree updates
  and after rollback.
* Runtime accounting applies delta, clock, load, and utilization changes in a
  consistent order.
* Wake placement preserves affinity, idle-capacity, group, and fallback rules.
* Real-time placement never moves a task behind a higher-priority real-time
  task.
* Deadline admission rejects overflow before accounting. Deadline pickup
  retries an empty server and returns only an eligible task.
* Fallback and C-only builds retain complete historical behavior.

Gate decision
-------------

Stage B passes. All seven packages are complete. All Stage B suites pass at
SMP4 and SMP1. The isolated existing TCP regression passes at both CPU counts.
No Stage B package remains pending in the roadmap.

Stage C may start with ``futex-wait-wake``. Stage C must preserve the task
state, wake placement, priority, deadline, and accounting contracts recorded
here.
