.. SPDX-License-Identifier: GPL-2.0

Native fair-class idle sibling selection
=========================================

Status and scope
----------------

``CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING`` selects native Rust for the production
``select_idle_sibling()`` entry. The native build excludes the C definition.
The complete C implementation remains available when this option is disabled.

The package starts after fair wake-affine selection supplies the previous CPU
and target CPU. It ends when the target, an affine idle CPU, an idle SMT
sibling, or the best capacity candidate is selected.

Rust owns these production decisions:

* Target, previous-CPU, stacked-kthread, and recent-CPU precedence.
* Cache-sharing, resource-sharing, affinity, idle, cookie, and fit admission.
* Recent-CPU publication.
* Asymmetric-capacity preference ranking and candidate replacement.
* LLC, cluster-group, idle-core, SMT-sibling, and idle-CPU scan order.
* Scan-budget use and scan-mask pruning.
* Previous-CPU, recent-CPU, and target fallback ordering.

C retains scheduler-domain, scheduler-group, SMT, cache, and CPU topology
layout. It also retains cpumask primitives, idle and cookie predicates,
capacity and utilization fits, runqueue reads, idle-core shared state,
per-CPU scan-mask storage, RCU protection, CPU identifiers, and the wakee
``pi_lock``.

Production sequence
-------------------

The entry first asserts that interrupts are disabled because it uses the
per-CPU scan mask. It reads the live CPU-mask bound and prepares asymmetry
state only when asymmetric CPU capacity is active.

The candidate sequence is:

1. Return the target when it is idle and fits the wakee.
2. Test the previous CPU for cache affinity, idle state, and fit.
3. Return the previous CPU when its resources also match the target.
4. Keep the previous CPU as a fallback when only its cache level matches.
5. Return the previous CPU for stacked per-CPU kthread wakeup when it is the
   current CPU, has at most one runnable task, and fits.
6. Publish the previous CPU as the recent CPU.
7. Test the recorded recent CPU and return it when cache, idle, affinity, fit,
   and resource checks pass.
8. Use an asymmetric-capacity domain when one exists. Return the target when
   the scan result is not a valid live CPU.
9. Use the LLC domain. Return the target when no LLC domain exists.
10. Scan the previous CPU's SMT siblings when no idle core is known and the
    previous CPU shares cache with the target.
11. Scan the LLC domain, with the target cluster first, for an idle core or an
    idle CPU.
12. Select the previous CPU, recent CPU, or target in that order when no scan
    candidate remains.

The idle-core and idle-CPU scans preserve scheduler scan order. A cluster scan
uses one idle-CPU candidate across every cluster group. The later LLC scan
continues with that candidate. A fully idle SMT core returns its core leader.
A partially idle core removes all of its SMT siblings from the scan mask and
records one eligible idle sibling.

The scan budget is ``nr_idle_scan + 1`` when ``SIS_UTIL`` and shared domain
state exist. The increment uses wrapping integer behavior. A budget of one
means the LLC is overloaded and returns no scan candidate. The cluster and LLC
loops use the same budget.

Failure and early-exit rules
----------------------------

Idle-sibling selection has no error return. The CPU ``-1`` value represents a
missing candidate. A negative, sentinel, or out-of-range CPU cannot be
published by the final fallback. Valid previous and recent candidates precede
the target. A valid target remains the final fallback.

The prepared scan mask is the LLC domain intersect the wakee affinity mask.
An empty mask returns no scan candidate. A missing asymmetric or LLC domain
returns the target. The code clears the shared idle-core hint after it exhausts
a scan for a core when no full idle core exists.

KUnit builds provide test-only stage counters and failure injection. A real
multi-CPU wakeup must consume the entry-stage injection through the production
path. A single-CPU run uses the same Rust stage recorder because the scheduler
does not enter idle-sibling selection. The production object contains no
counters or injection state.

Focused KUnit
-------------

``CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST`` registers these cases:

* Execute a real kernel-thread wakeup.
* Execute four concurrent kernel-thread wakeups.
* Repeat real create, wake, and stop cycles four times.
* Verify previous-CPU, stacked-kthread, and recent-CPU candidate precedence.
* Verify asymmetric-capacity ranks and candidate replacement.
* Verify scan-budget calculation and integer wrap behavior.
* Verify ascending and single-wrap CPU-mask iteration.
* Verify previous, recent, and target fallback bounds.
* Verify failure injection at production or single-CPU stage recording.

Native builds add the six decision and injection cases. Fallback and C-only
builds run the three real task cases.

Validation record
-----------------

================  ==============================  =======  =======
Configuration     Features                        SMP4     SMP1
================  ==============================  =======  =======
Native            PREEMPT_RT, Rust entry          9 of 9   9 of 9
C fallback        Rust enabled, C entry           3 of 3   3 of 3
C-only            ``CONFIG_RUST=n``               3 of 3   3 of 3
KASAN             Rust entry, generic KASAN       9 of 9   9 of 9
Lockdep           PREEMPT_RT, PROVE_LOCKING       9 of 9   9 of 9
================  ==============================  =======  =======

Every successful focused run reached the expected missing-root-filesystem
panic. The KASAN runs produced no KASAN report.

The production image disables ``SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST``. SMP4 and
SMP1 startup both reached the expected missing-root-filesystem panic.

Symbol inspection shows the production definition in native
``rust/kernel.o``. Native ``kernel/sched/fair.o`` contains the primitive
helpers and an undefined reference to the entry. Fallback and C-only builds
inline the C entry and have no external symbol for it. No production entry,
helper, or test symbol is exported.

Disassembly shows target, previous-CPU, recent-CPU, and stacked-kthread checks
before the asymmetric, LLC, SMT, cluster, and idle-CPU scans. The final call
sequence includes the one-pass wrapping mask helper and bounded fallback.

Targeted Rustfmt, Clippy in production and KUnit configurations, rustdoc,
focused Sphinx, strict checkpatch, changed-hunk clang-format, and
``git diff --check`` pass. The repository-wide Rustfmt check still reports
pre-existing formatting differences in unrelated Rust modules.

Risk and reopening conditions
-----------------------------

A wrong target or previous-CPU decision can migrate a wakee away from
cache-hot data. A wrong recent-CPU publication can preserve an ineligible
candidate. A wrong capacity rank can select a slower CPU. A wrong cluster scan
can reset a partial candidate, duplicate a scan, or exceed the budget. A wrong
SMT core scan can publish a busy sibling or erase an untouched cluster. A
wrong final bound can publish a value outside the live CPU mask.

Reopen this boundary if wake-affine inputs, CPU affinity, cache or resource
sharing, scheduler-domain layout, cluster groups, idle-core shared state,
capacity and utilization fits, scan budget policy, cpumask storage, or
idle-sibling fallback order change.
