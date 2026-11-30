.. SPDX-License-Identifier: GPL-2.0-only

Native scheduler load-balance control
=====================================

Introduction
------------

``CONFIG_RUST_SCHED_LOAD_BALANCE`` selects native Rust for the periodic and
new-idle scheduler balancing control state machines. Rust directly defines
``sched_balance_domains()`` and ``sched_balance_newidle()``.

Rust owns these decisions:

* Scheduling-domain traversal order for periodic and new-idle balancing.
* New-idle maximum-cost decay and the runqueue-wide decayed cost floor.
* Balance intervals, last-balance updates, and earliest next deadlines.
* Idle and busy state refresh after a successful periodic pass.
* Task-wakeup, CPU-active, root-domain overload, and average-idle new-idle
  admission.
* ``SD_BALANCE_NEWIDLE`` and randomized new-idle domain admission.
* The retained runqueue lock unpin, raw unlock, raw relock, and repin order.
* Per-domain timing, current-cost accumulation, and new-idle success weight.
* The final pulled-task result, higher-class retry result, queued fair work
  interpretation, idle-stamp completion, and NOHZ new-idle selection.

C retains these primitives:

* Runqueue, fair-runqueue, scheduling-domain, and root-domain layouts.
* Task search, selection, detach, attach, and migration in
  ``sched_balance_rq()``.
* Topology iteration primitives and scheduling-domain parent links.
* Runqueue and raw runqueue locks, lock pinning, RCU, and preemption context.
* Jiffies, wrapping time comparisons, scheduler clocks, and balance intervals.
* New-idle statistics, cost decay storage, randomness, and blocked averages.
* CPU activity, idle-state, special-idle, root-overload, and modification
  queries.
* Complete periodic and new-idle fallback implementations.

The helper ABI is in ``include/linux/sched-load-balance-rust.h``. The complete
C implementations compile only when the Rust option is disabled.

Periodic state machine
----------------------

Rust reads the CPU, busy state, and a 60-second next-balance horizon. It then
acquires RCU and walks the scheduling domains from the runqueue's first domain
to its highest parent.

For each domain, Rust updates new-idle cost decay and accumulates the maximum
domain cost. If a retained balance pass cleared continuation, Rust continues
only when the current domain needs decay. Otherwise it stops the traversal.

For a continuing domain, Rust computes the balance interval from the busy
state and compares the current time with the last balance plus that interval.
A due domain calls ``sched_balance_rq()`` with the original idle type and
continuation pointer. A nonzero pull refreshes the local idle and busy state.
Rust then records the balance time and recomputes the interval.

The earliest domain deadline updates the local next balance. After traversal,
Rust publishes the runqueue-wide maximum idle cost when decay occurred and
advances ``rq->next_balance`` only when at least one domain contributed a
deadline.

New-idle state machine
----------------------

Rust first updates misfit state and reads the task-wakeup-pending flag. A
pending wakeup returns without idle balancing. Rust records the idle stamp
before checking CPU activity, then returns for an inactive CPU.

Rust unpins the runqueue lock and reads the first scheduling domain. With no
domain, it completes the deadline, idle-stamp, NOHZ, and repin sequence.
Otherwise, Rust leaves early when the root domain is not overloaded, or when
average idle time is shorter than the first domain's maximum new-idle cost.

The full path updates blocked averages, marks fair modifications, releases the
raw runqueue lock, and walks all domains. Rust advances the earliest deadline,
checks the accumulated cost against average idle time, and applies
``SD_BALANCE_NEWIDLE``.

The randomized policy uses a 1024-sided roll. A disabled feature, or a
saturated ratio, runs the domain with weight one. A lower ratio can skip the
domain. An admitted domain receives the original inverse-ratio success
weight. Each retained balance call uses ``CPU_NEWLY_IDLE`` and the same
continuation pointer.

Rust accumulates the clock cost and records it against the domain. Traversal
stops after a pull or a cleared continuation flag. Rust then reacquires the
raw runqueue lock and updates the runqueue maximum idle cost.

Fair work queued during the unlocked interval becomes a successful pull. A
higher-priority class modification returns the retry value. Finally, Rust
advances ``rq->next_balance``, clears the idle stamp on progress, calls NOHZ
new-idle handling only on failure, and repins the runqueue lock.

Focused KUnit
-------------

The scheduler KUnit suite gains two native cases:

* ``sched_wake_test_load_balance_plan`` covers periodic stop, decay, advance,
  run, new-idle entry, throttle, final pull result, and randomized admission.
* ``sched_wake_test_load_balance_moves_load`` starts two cpu-bound workers on
  one CPU and then widens both affinities to an online CPU pair. The SMP4 case
  requires observed movement to the second CPU. SMP1 skips this topology
  case.

The load-balance plan also runs in the C fallback configuration. The complete
scheduler suite exercises real blocking, wakeup, new-idle, and migration
traffic.

Validation
----------

====================  ==========================  =============  =============
Configuration         Features                    SMP4           SMP1
====================  ==========================  =============  =============
Native                Native Rust, lockdep        47 of 48       44, 4 skipped
C fallback            Rust fair pick, lockdep     45 of 46       43, 3 skipped
C-only                C fair pick and balance     43 of 44       41, 3 skipped
KASAN                 Native Rust, lockdep        47 of 48       44, 4 skipped
PREEMPT_RT            Native Rust                 47 of 48       44, 4 skipped
RT + DEBUG_VM         Native Rust                 9 of 9         7, 2 skipped
RT + DEBUG_VFS        Native Rust                 9 of 9         7, 2 skipped
====================  ==========================  =============  =============

The Native ``hrtimer_core`` suite passes 25 of 25 cases at SMP1 and SMP4. The
CPU-priority suite passes 6 of 6 cases at SMP4 and 3 of 3 runnable cases at
SMP1 with 3 topology-dependent skips.

The DEBUG_VM and DEBUG_VFS configurations expose nine applicable scheduler
cases. All nine pass at SMP4. Seven pass and two topology-dependent cases skip
at SMP1.

Native ``rust/kernel.o`` defines both production entries. Native
``kernel/sched/fair.o`` defines the narrow helper ABI and retains undefined
calls to both Rust entries. The final ``vmlinux`` has one definition of each.
Neither entry has module export or automatic Rust export metadata. The C
fallback and C-only objects retain the original C definitions.

Reverse disassembly of the Rust object shows periodic domain traversal,
decay and continuation branches, earliest-deadline updates, new-idle entry and
throttle branches, randomized admission, lock release and reacquisition,
per-domain cost updates, final queued-work and higher-class interpretation,
and deadline publication.

The final source passes Rustfmt, production Clippy, Rustdoc, a ``W=1`` build,
focused Rust Sphinx generation, strict checkpatch, changed-hunk
clang-format, and ``git diff --check``.

Risk and reopening conditions
-----------------------------

A wrong continuation decision can balance a lower domain after a higher
domain already found work. A wrong deadline update can delay balancing or
cause excess passes. A wrong lock sequence can corrupt runqueue ownership. A
wrong randomized weight can bias new-idle statistics. A wrong final result can
strand an idle CPU or restart task selection without fair work.

Reopen this boundary if scheduling-domain traversal, balance intervals,
new-idle decay, randomized admission, runqueue lock pinning, raw-lock release,
blocked averages, CPU activity, root overload, idle stamping, NOHZ handling,
or ``sched_balance_rq()`` semantics changes.
