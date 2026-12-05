.. SPDX-License-Identifier: GPL-2.0

Wave 5 stage D checkpoint
=========================

Scope
-----

Stage D establishes native Rust ownership for scheduler runqueue lifecycle,
reschedule state, fair-entity arithmetic, real-time and deadline
classification, CPU-priority topology, global load accounting, and NUMA
hotplug and isolation state.

The roadmap baseline is
``da37dc518535144d3533231bd1beca8b874f7872``. Stage D starts after the Stage C
checkpoint and contains seven production packages.

Each package defines its selected production entries directly in Rust. Each
package keeps complete C fallback and C-only behavior.

Package record
--------------

================  ===================================  ======================
Order             Package                              Commit
================  ===================================  ======================
D1                ``sched-rq-lock-preemption-state``   ``d2e02b039885``
D2                ``sched-wake-proxy-queue-state``     ``06b232d2e080``
D3                ``fair-entity-hierarchy-state``      ``4d481ed05acd``
D4                ``rt-dl-runtime-state``              ``b867f21a5197``
D5                ``cpupri-topology-mask-state``       ``c664bc161af9``
D6                ``load-idle-balance-state``          ``9dc41e34e903``
D7                ``sched-hotplug-isolation-state``    ``381d1156c7d0``
================  ===================================  ======================

The stage adds 36 direct production entries. Rust now owns these production
decisions:

* Task CPU placement, runnable and current-task classification, migration
  callback order, and idle CPU selection.
* Reschedule-flag transitions, owner-on-CPU classification, and proxy
  execution visibility.
* Weighted fair-entity average admission, eligibility, lag preservation, and
  virtual-time update decisions.
* Real-time, deadline, and policy range classification with wrapping
  deadline order.
* CPU-priority vector construction, partial-allocation rollback, and teardown.
* Active and global load folding, sample-window selection, and NO_HZ
  catch-up arithmetic.
* NUMA hotplug refresh admission, mask visibility, closest-hop selection,
  nth-CPU ordering, and LLC identifier release.

C retains task, runqueue, fair-entity, scheduler-class, cpumask, domain, and
load-state layouts. C also retains raw locks, lockdep, RCU, atomics, CPU
topology, clock reads, tracepoints, scheduler callbacks, migration counters,
timers, bandwidth state, and complete fallback implementations.

Integrated runtime gate
-----------------------

The final sixteen-boot matrix used two exact filters. The ``sched_*`` filter
selected all 15 Stage D scheduler suites. The ``cpupri`` filter selected the
remaining Stage D suite. Every configuration ran both filters at SMP1 and
SMP4 with 4 GiB of guest memory.

================  =============  =============
Configuration     SMP1            SMP4
================  =============  =============
Native            161, 11 skip   172 of 172
Fallback          132, 11 skip   143 of 143
C-only            54, 7 skip     61 of 61
KASAN             161, 11 skip   172 of 172
Lockdep           161, 11 skip   172 of 172
================  =============  =============

The sixteen boots executed 1,440 selected cases. The matrix passed 1,389
cases and skipped 51 cases. No case failed.

The Native and KASAN SMP4 suites had these case counts:

================================  =============
Suite                             SMP4 result
================================  =============
``sched_loadavg``                 9 of 9
``sched_numa_hotplug``            9 of 9
``sched_wake``                    49 of 49
``sched_rq_lock``                 8 of 8
``sched_wake_proxy_queue``        10 of 10
``sched_rt_dl_runtime``           8 of 8
``sched_fair_enqueue``            8 of 8
``sched_fair_dequeue``            8 of 8
``sched_fair_runtime``            6 of 6
``sched_fair_entity_hierarchy``   9 of 9
``sched_fair_wake``               8 of 8
``sched_fair_tick``               8 of 8
``sched_fair_idle``               9 of 9
``sched_rt_place_pick``           7 of 7
``sched_dl_admit_pick``           8 of 8
``cpupri``                        8 of 8
================================  =============

The expected SMP1 misses cover multi-CPU concurrency, NUMA hotplug, topology
refresh, and remote-CPU wake cases. Fallback and C-only expose fewer cases
because Native-only state and failure-injection cases are not built.

The gate includes test lifecycle stabilization in ``e192a6266842``. The fair
tick workers use a one-jiffy preemptible busy loop and a bounded start window.
The fair dequeue failure test uses a private out-of-range sentinel. NUMA
hotplug workers remain alive until ``kthread_stop()``. These changes are
limited to tests and do not alter Stage D production behavior.

Diagnostic matrix
-----------------

All five configurations used ``LLVM=1`` and every Stage D state option:

* Native Rust with the seven Stage D state options enabled.
* Matching package fallbacks with the selected state options disabled.
* C-only with ``CONFIG_RUST=n``.
* Generic inline KASAN with every Stage D state option enabled.
* PREEMPT_RT with lockdep and every Stage D state option enabled.

No Stage D log contains a KASAN report, lockdep complaint, ``BUG``, warning,
Oops, RCU stall, or unexpected panic. The KASAN and lockdep builds identify
their instrumentation.

The KASAN vmlinux build still reports the existing maple-tree objtool warning
for ``rust_maple_tree_store_complex()``. This warning is outside the Stage D
entry set.

Cross-package invariants
------------------------

The integrated matrix checks these Stage D contracts:

* Runqueue lock, migration, current-task, and reschedule transitions keep
  their historical order.
* Reschedule-flag changes remain visible to the owning task and current CPU.
* Fair-entity averages, lag, eligibility, and zero-point rollover preserve
  signed arithmetic and runqueue lock ordering.
* Real-time and deadline classification agrees across priority, policy, and
  deadline-order entries.
* CPU-priority initialization releases every partial allocation and cleanup
  preserves topology ownership.
* Active load folding, global load changes, and NO_HZ catch-up preserve
  sample-window and tick ordering.
* NUMA refresh, mask visibility, closest-CPU search, and LLC release preserve
  hotplug and RCU order.
* Fallback and C-only builds retain the complete historical behavior.

Static and ABI gate
-------------------

Every Stage D package passed targeted ``W=1`` builds for Native, fallback,
C-only, KASAN, and PREEMPT_RT with lockdep. Every package also passed
targeted rustfmt, Clippy, Rustdoc, focused Sphinx, changed-line
clang-format, strict checkpatch, and ``git diff --check``.

All packages checked symbol ownership, export class, duplicate exports, and
unresolved symbols. Native, KASAN, and PREEMPT_RT external module probes
resolved the ordinary and GPL-only entries with their historical visibility.

Disassembly checks confirmed direct Rust bodies for each migrated entry.
Retained C helpers expose scheduler layouts, runqueue and topology locks,
atomics, RCU, CPU maps, clock reads, tracepoints, and scheduler callbacks.
No Stage D production entry uses a C adapter or forwarding wrapper.

Gate decision
-------------

Stage D passes. All seven packages are complete. The sixteen-boot matrix
passed 1,389 of 1,440 selected cases and skipped 51 expected context cases.
No Stage D package remains pending in the roadmap.

Stage E may start with ``mm-lifetime-state-ownership``. Stage E must preserve
the task CPU visibility, runqueue ordering, scheduler classification, load
accounting, and NUMA hotplug contracts recorded here.
