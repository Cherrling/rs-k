.. SPDX-License-Identifier: GPL-2.0

Native fair-class wake affinity
===============================

Status and scope
----------------

``CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE`` selects native Rust for the production
``wake_wide()`` and ``wake_affine()`` entries. The native build excludes both
C definitions. The complete C implementation remains available when this
option is disabled.

The package starts when task wakeup selection evaluates the waker and wakee
relationship. It ends after an eligible affine CPU or the previous CPU is
selected.

Rust owns these production decisions:

* M:N wake-relationship detection.
* Waker and wakee switching-frequency comparison.
* Idle, cache-sharing, and synchronous placement.
* Wake-affine idle and weighted-feature precedence.
* Capacity-biased load comparison.
* Synchronous current-task load adjustment.
* This-CPU versus previous-CPU target fallback.
* Affine-attempt and affine-move statistics selection.

C retains shared task, runqueue, and scheduler-domain layouts. It also retains
scheduling features, load and capacity reads, idle and cache predicates,
runqueue counts, statistics updates, CPU identifiers, the wakee ``pi_lock``,
and runqueue locks.

Production sequence
-------------------

``wake_wide()`` loads the waker and wakee switching frequencies and the local
last-level-cache size. It orders the two frequencies, compares the lower
frequency with the cache size, and compares the higher frequency with the
frequency product.

``wake_affine()`` starts with the CPU-mask sentinel. The sequence is:

1. Read the ``WA_IDLE`` feature.
2. Read this-CPU and previous-CPU idle state and their cache relationship.
3. Return the previous CPU when both CPUs are idle and share cache.
4. Return this CPU when it is idle and shares cache with the previous CPU.
5. Return this CPU when a synchronous wakeup leaves only one runnable task.
6. Return the previous CPU when it is idle.
7. Evaluate the ``WA_WEIGHT`` feature only when the idle decision did not
   select a CPU.
8. Read both CPU loads, the current task load for synchronous wakeup, the
   wakee load, both CPU capacities, and the domain imbalance percentage.
9. Apply the current-task load, wakee load, capacity, imbalance bias, and
   synchronous tie adjustment.
10. Select this CPU when its effective load is lower.
11. Publish this CPU or the previous CPU from the affine result.

The wakee affinity mask and scheduler-domain checks remain at the C call site.
The C caller invokes ``wake_affine()`` only when this CPU is allowed by the
wakee affinity mask and both CPUs belong to a domain with
``SD_WAKE_AFFINE``.

Failure and early-exit rules
----------------------------

Wake placement has no error return. The CPU-mask sentinel represents an idle
decision that did not select a CPU. The weighted decision runs only after that
sentinel remains.

The affine entry returns the previous CPU whenever the selected target is not
this CPU. It records the move statistic only when this CPU remains selected.
The previous CPU is an eligible wakee CPU through the C call-site affinity
contract.

KUnit builds provide test-only stage counters and failure injection. A real
multi-CPU wakeup must consume the entry-stage injection through the production
path. A single-CPU run uses the same Rust stage recorder because the scheduler
does not enter wake-affine selection when no peer CPU exists. The test also
verifies that the injection mechanism consumes only the selected stage. The
production object contains no counters or injection state.

Focused KUnit
-------------

``CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST`` registers these cases:

* Execute a real kernel-thread wakeup.
* Execute four concurrent kernel-thread wakeups.
* Repeat real create, wake, and stop cycles four times.
* Verify M:N frequency detection.
* Verify idle, cache, synchronous, and sentinel placement.
* Verify capacity-biased weighted comparison and synchronous adjustment.
* Verify this-CPU, previous-CPU, and sentinel result publication.
* Verify failure injection at production or single-CPU stage recording.

Native builds add the five decision and injection cases. Fallback and C-only
builds run the three real task cases.

Validation record
-----------------

================  ==============================  =======  =======
Configuration     Features                        SMP4     SMP1
================  ==============================  =======  =======
Native            PREEMPT_RT, Rust entries        8 of 8   8 of 8
C fallback        Rust enabled, C entries         3 of 3   3 of 3
C-only            ``CONFIG_RUST=n``               3 of 3   3 of 3
KASAN             Rust entries, generic KASAN     8 of 8   8 of 8
Lockdep           PREEMPT_RT, PROVE_LOCKING       8 of 8   8 of 8
================  ==============================  =======  =======

The production image disables ``SCHED_FAIR_WAKE_KUNIT_TEST`` and completes a
``W=1`` build. Startup reaches the expected missing-root-filesystem panic.
The production Rust object contains native entries and no test symbols.

Symbol inspection shows the two production definitions in native
``rust/kernel.o``. Native ``kernel/sched/fair.o`` contains the primitive
helpers and undefined references to both entries. Fallback and C-only focused
tests exercise the C implementation, whose static entries the compiler inlines
into the caller. No production entry, helper, or test symbol is exported.

Disassembly shows the wide helper order: waker frequency, wakee frequency,
last-level-cache size, and the frequency decision. The affine helper order
shows idle and cache predicates before synchronous runqueue counts, then loads,
capacities, imbalance, bias, and statistics.

Risk and reopening conditions
-----------------------------

A wrong wide threshold can disable useful affine placement or keep a
many-to-many wake relationship pinned. A wrong idle decision can migrate a
wakee away from cache-hot data or overload the waker CPU. A wrong weighted
comparison can select the slower CPU for an overloaded runqueue. A wrong
target publication can return an ineligible CPU.

Reopen this boundary if wake-affine scheduling features, idle and cache
predicates, task and CPU load accounting, CPU capacity, scheduler-domain
imbalance policy, wakee affinity checks, or affine statistics change.
