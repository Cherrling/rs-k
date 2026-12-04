.. SPDX-License-Identifier: GPL-2.0

Wave 5 tasklet softirq state ownership
======================================

Scope
-----

This package moves tasklet scheduling admission, RUN serialization, and
disable and enable state transitions into the native Rust tasklet state
machine.

The package adds ``CONFIG_RUST_TASKLET_SOFTIRQ_STATE`` as a Rust suboption.
The suboption depends on ``CONFIG_RUST_TASKLET_LIFECYCLE`` and defaults to
enabled. The original C inline implementations remain complete when the
suboption is disabled.

Direct entries
--------------

The package moves these production entries:

* ``tasklet_trylock()``.
* ``tasklet_schedule()``.
* ``tasklet_hi_schedule()``.
* ``tasklet_disable_nosync()``.
* ``tasklet_disable_in_atomic()``.
* ``tasklet_disable()``.
* ``tasklet_enable()``.

C callers enter the Rust bodies directly when the suboption is enabled.
C-only and fallback configurations retain the original inline definitions.

Rust ownership
--------------

Rust owns these production decisions:

* Normal and high-priority SCHED claim ordering.
* Admission of one queue request for each SCHED transition.
* RUN test-and-set serialization.
* Increment and decrement ordering for the disable count.
* Memory-barrier order before and after count changes.
* Wait selection for process and atomic disable callers.
* Final ordering of each enable transition.

``tasklet_schedule()`` and ``tasklet_hi_schedule()`` claim SCHED before they
call the Rust queue entries. A duplicate call returns without queueing the
tasklet again.

``tasklet_trylock()`` delegates the RUN bit operation to a narrow C helper.
The helper performs the historical test-and-set or returns success on builds
without SMP or PREEMPT_RT.

The three disable paths use the same count increment order. The atomic and
process-context paths then select their original wait primitive. Rust calls
the full memory barrier after the wait. The enable path calls the pre-atomic
barrier before it decrements the count.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The tasklet layout and SCHED and RUN bit encoding.
* Atomic count operations.
* Architecture bit operations.
* Memory barriers.
* Process-context and atomic wait operations.
* Per-CPU tasklet queues and softirq vectors.
* IRQ masking and restore primitives.
* The tasklet lifecycle state machine and callback ABI.
* Complete inline implementations of all seven entries.

The helper ABI is in ``include/linux/tasklet-rust.h``. The helpers expose one
state claim, count operations, barriers, and the existing wait primitives.
They do not define a second scheduling or disable state machine.

Failure behavior
----------------

A failed SCHED claim is the duplicate-queue admission path. Rust checks the
claim result before it calls a queue entry.

A failed RUN claim is the concurrent-execution rejection path. The Rust
action state machine requeues the tasklet through its existing execution
policy.

The disable paths have no allocation or recoverable error return. A nonzero
count delays execution. The wait paths return only after the RUN owner
releases the bit or the atomic spin observes no owner.

Focused KUnit
-------------

``CONFIG_TASKLET_LIFECYCLE_KUNIT_TEST`` now registers ten real tasklet cases.
This package adds these three cases:

* Normal scheduling, duplicate admission rejection, and eventual execution.
* First and second RUN claims followed by unlock.
* All three disable paths and their enable transitions.

The existing seven cases continue to cover callback and legacy modes,
self-requeueing, concurrent scheduling, high priority, and kill and restart.

ABI behavior
------------

The seven entries were formerly inline C functions. Native builds now define
the selected bodies in Rust and retain ordinary ``EXPORT_SYMBOL`` metadata in
the C object.

Native, KASAN, and lockdep have exactly seven export records. Each record
resolves to one Rust definition in ``rust/kernel.o``. Native
``kernel/softirq.o`` contains undefined references and the export records,
not duplicate production definitions.

Fallback and C-only configurations retain the inline functions and add no new
symbol or export record. Callers in those configurations continue to
inline the historical implementation.

GPL and proprietary external modules built against Native, KASAN, and
lockdep import all seven ordinary symbols. Modpost accepts the proprietary
modules without a GPL-only rejection.

Validation record
-----------------

The package was validated on 2026-12-05 with x86_64 ``LLVM=1`` builds,
Clang and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3. The focused results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP1
     - SMP4
   * - Native
     - Rust state
     - 10 of 10
     - 10 of 10
   * - Fallback
     - Matching option off
     - 10 of 10
     - 10 of 10
   * - C-only
     - ``CONFIG_RUST=n``
     - 10 of 10
     - 10 of 10
   * - KASAN
     - Rust state and generic KASAN
     - 10 of 10
     - 10 of 10
   * - Lockdep
     - Rust state, PREEMPT_RT, and lockdep
     - 10 of 10
     - 10 of 10

The ten boots completed 100 cases. No case failed and no case skipped. The
KASAN logs contain no KASAN report. The lockdep logs contain no lock
dependency complaint. No boot contains a ``BUG``, warning, Oops, RCU stall,
or unexpected panic.

Diagnostics
-----------

Targeted ``W=1`` builds for the changed tasklet, Rust, and KUnit objects pass
in all five configurations. Clippy, Rustdoc, focused Sphinx, targeted
rustfmt, changed-line clang-format, and ``git diff --check`` pass.

Disassembly shows direct Rust bodies for all seven entries. C callers branch
or jump directly to the exported names. The helpers expose only bit, atomic,
barrier, wait, and spin-relax operations.

Strict checkpatch reports no errors or checks. It reports the generic
new-file MAINTAINERS prompt and five export-placement warnings because Rust
owns the function definitions.

Risk and reopening conditions
-----------------------------

A wrong SCHED claim can lose or duplicate queue work. A wrong RUN claim can
allow concurrent callback execution. A count-order error can permit a
disabled callback to run.

A wrong barrier can publish queue or count state out of order. A wrong wait
selection can deadlock an atomic caller or return before a process-context
callback completes.

Reopen this boundary if the tasklet layout, SCHED or RUN encoding, count
semantics, queue ownership, wait behavior, barrier order, softirq vector, or
module export class changes.
