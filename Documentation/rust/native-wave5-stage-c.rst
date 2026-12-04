.. SPDX-License-Identifier: GPL-2.0

Wave 5 stage C checkpoint
=========================

Scope
-----

Stage C establishes native Rust ownership for time state, IRQ delivery state,
and tasklet state above the timer, clock-event, interrupt, and softirq
primitives.

The roadmap baseline is
``da37dc518535144d3533231bd1beca8b874f7872``. Stage C starts after the Stage B
checkpoint and contains seven production packages.

Each package defines its selected production entries directly in Rust. Each
package keeps complete C fallback and C-only behavior.

Package record
--------------

================  ==================================  ======================
Order             Package                             Commit
================  ==================================  ======================
C1                ``timer-wheel-state-hotplug``       ``27bc07e52b66``
C2                ``hrtimer-clockevent-state``        ``d57939a702d2``
C3                ``posix-itimer-state``              ``6b457c7a768a``
C4                ``irq-work-delivery-state``         ``03ec4e93df19``
C5                ``irq-descriptor-action-state``     ``3e1a6b1a8cd4``
C6                ``irq-resend-spurious-state``       ``74b02ebca75d``
C7                ``tasklet-softirq-state``           ``c370774c6452``
================  ==================================  ======================

The stage adds 40 direct production entries. Rust now owns these production
decisions:

* Timer pending reads, stack timer debug lifetime, and jiffy rounding.
* High-resolution timer expiry transitions and queued-state queries.
* POSIX and real interval timer teardown and expiry dispatch.
* IRQ work PENDING, BUSY, and HARD state decoding.
* IRQ descriptor action-state classification.
* IRQ resend injection admission, descriptor lock release, and spurious
  diagnostics configuration.
* Tasklet SCHED and RUN admission, disable-count ordering, memory barriers,
  and disable wait selection.

C retains timer and hrtimer layouts, raw locks, clock events, timekeeping,
CPU hotplug, interrupt descriptors and action layouts, irqchip callbacks,
per-CPU IRQ work lists, tasklet layouts and queues, architecture atomics,
barriers, callbacks, tracing, and complete fallback implementations.

Integrated runtime gate
-----------------------

The final ten-boot matrix used exact suite filters. The Native run covered
the seven Stage C main suites plus ``timerqueue`` and ``signal_delivery``.
The other four configurations covered every available main suite and
``signal_delivery``.

================  =============  =============
Configuration     SMP1            SMP4
================  =============  =============
Native            97, 5 skip     102 of 102
Fallback          91, 7 skip     96, 2 skip
C-only            71, 7 skip     76, 2 skip
KASAN             91, 7 skip     96, 2 skip
Lockdep           93, 6 skip     99 of 99
================  =============  =============

The ten boots executed 950 selected cases. The matrix passed 912 cases and
skipped 38 cases. No case failed.

The suite results were:

* ``timer_wheel``: 8 cases on every boot.
* ``hrtimer_core``: 26 cases on every boot except C-only, which has 6.
* ``itimer``: 8 cases on every boot.
* ``irq_work``: 8 cases on every boot and 9 with PREEMPT_RT.
* ``irq_test_cases``: 30 cases on every boot.
* ``tasklet_lifecycle``: 10 cases on every boot.
* ``timerqueue``: 4 Native cases on SMP1 and SMP4.
* ``signal_delivery``: 8 cases on every boot.

The expected misses are topology or context cases. They cover one-vCPU
concurrency, remote CPU injection, CPU hotplug, and contended wait paths.
Each skipped case reports the required multi-CPU or PREEMPT_RT condition.

Diagnostic matrix
-----------------

All five configurations used ``LLVM=1`` and the same suite names:

* Native Rust with every Stage C state option enabled.
* Matching package fallbacks with the selected state options disabled.
* C-only with ``CONFIG_RUST=n``.
* Generic inline KASAN with every Stage C state option enabled.
* PREEMPT_RT with lockdep and every Stage C state option enabled.

No Stage C log contains a KASAN report, lockdep complaint, ``BUG``, warning,
Oops, RCU stall, or unexpected panic. The KASAN and lockdep logs identify
their instrumentation.

The KASAN vmlinux build still reports the existing maple-tree objtool warning
for ``rust_maple_tree_store_complex()``. This warning is outside the Stage C
entry set.

Cross-package invariants
------------------------

The integrated matrix checks these Stage C contracts:

* Timer expiry and hrtimer expiry keep their historical time ordering.
* Expiry callbacks run after the required base state and lock transitions.
* POSIX itimer teardown preserves the signal-delivery handoff.
* IRQ work state changes remain ordered with per-CPU delivery and RT workers.
* Descriptor state classification agrees with IRQ enable, mask, and wakeup
  transitions.
* Resend injection selects hardware or software retrigger in the historical
  order.
* Tasklet SCHED, RUN, and disable-count changes preserve queue and wait order.
* Fallback and C-only builds retain the complete historical behavior.

Static and ABI gate
-------------------

Every Stage C package passed targeted ``W=1`` builds for Native, fallback,
C-only, KASAN, and PREEMPT_RT with lockdep. Every package also passed
targeted rustfmt, Clippy, Rustdoc, focused Sphinx, changed-line
clang-format, strict checkpatch, and ``git diff --check``.

All packages checked symbol ownership, export class, duplicate exports, and
unresolved symbols. Native, KASAN, and PREEMPT_RT external module probes
resolved the ordinary and GPL-only entries with their historical visibility.

Disassembly checks confirmed direct Rust bodies for each migrated entry.
Retained C helpers expose timer, IRQ, tasklet, atomic, barrier, wait,
interrupt, and callback primitives. No Stage C production entry uses a C
adapter or forwarding wrapper.

Gate decision
-------------

Stage C passes. All seven packages are complete. The ten-boot matrix passed
912 of 950 selected cases and skipped 38 expected context cases. No Stage C
package remains pending in the roadmap.

Stage D may start with ``sched-rq-lock-preemption-state``. Stage D must
preserve the timer ordering, interrupt context, IRQ delivery, and tasklet
serialization contracts recorded here.
