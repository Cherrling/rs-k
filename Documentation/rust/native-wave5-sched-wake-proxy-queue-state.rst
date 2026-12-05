.. SPDX-License-Identifier: GPL-2.0

Wave 5 scheduler wake, owner, and proxy state ownership
=======================================================

Scope
-----

This package moves task need-reschedule, current-task reschedule, optimistic
spin owner, and proxy-execution decisions into the native Rust scheduler
state machine.

The package adds ``CONFIG_RUST_SCHED_WAKE_PROXY_QUEUE_STATE`` as a Rust
suboption. The suboption depends on ``CONFIG_RUST`` and defaults to enabled.
The original C implementations remain complete when the suboption is
disabled.

Direct entries
--------------

The package moves these production entries:

* ``set_tsk_need_resched()``.
* ``clear_tsk_need_resched()``.
* ``test_tsk_need_resched()``.
* ``set_need_resched_current()``.
* ``owner_on_cpu()``.
* ``sched_proxy_exec()``.

C callers enter the Rust bodies directly when the suboption is enabled.
Fallback and C-only configurations retain the original inline
implementations.

Rust ownership
--------------

Rust owns these production decisions:

* Tracepoint-enabled and existing-flag checks.
* Trace-before-set ordering.
* Normal need-reschedule set results.
* Normal and lazy need-reschedule clear requests.
* Need-reschedule test results.
* Current-task interrupt and lockdep assertion order.
* Current-task need-reschedule and preempt-flag order.
* Owner-on-CPU short-circuit order.
* Owner task CPU and vCPU preemption classification.
* Proxy-execution visibility.

``set_tsk_need_resched()`` requests a trace only when the tracepoint is
enabled and the normal flag is clear. It sets the flag after the trace.

``clear_tsk_need_resched()`` requests the atomic clear of both normal and
lazy flags.

``set_need_resched_current()`` asserts the interrupt and lockdep context,
takes the current task, sets its need-reschedule state, and then sets the
preempt need-reschedule state.

``owner_on_cpu()`` returns false before it reads the CPU when the owner is
not on a CPU. For an on-CPU owner, Rust rejects a preempted vCPU.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Thread-info and thread-flag storage.
* Normal and lazy thread-flag bit encodings.
* Thread-flag test and set operations.
* Atomic long clear operations.
* Scheduler need-reschedule tracepoints.
* Interrupt-disable and lockdep assertions.
* Preempt need-reschedule storage.
* Current-task access.
* Task CPU and on-CPU storage.
* Architecture vCPU preemption queries.
* Proxy-execution static-key storage and setup.
* The complete C fallback.

The helper ABI is in ``include/linux/sched-rust.h``. The helpers inspect or
change one named primitive. They do not select tracing, order current-task
state, classify an owner, or select the proxy result.

Failure behavior
----------------

The six entries have no allocation and no recoverable error return. A failed
trace condition skips tracing and still sets the flag. A non-running owner
returns false before the vCPU query. A preempted owner returns false.

The Rust tests use atomic failure injection at the flag-set stage. The test
checks that the checkpoint fires once and that later queries do not consume
it again.

Focused KUnit
-------------

``CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST`` registers the
``sched_wake_proxy_queue`` suite. Native builds add ten cases. Fallback and
C-only builds add five behavior cases.

The common cases cover:

* Clear, set, duplicate set, test, and clear on the current task.
* Current-task need-reschedule setting with interrupts disabled.
* Current and sleeping owner-on-CPU results.
* Proxy-execution visibility.
* Four concurrent workers.

The native cases also cover:

* Every trace and flag plan.
* Every owner-on-CPU plan.
* Both proxy results.
* All eight production stage counters.
* Failure injection and failure consumption.

ABI behavior
------------

All six entries were formerly inline. Native builds now define all six in
Rust and emit one ordinary ``EXPORT_SYMBOL`` record for each entry. C emits
the export records. The Rust automatic GPL exporter skips the same entries.

Fallback and C-only configurations retain the inline functions and add no
new symbol or export record. Rust test controls remain unexported.

GPL and proprietary external modules import all six entries from Native,
KASAN, and lockdep builds. Modpost accepts both modules.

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
     - 5 of 5
     - 5 of 5
   * - C-only
     - ``CONFIG_RUST=n``
     - 5 of 5
     - 5 of 5
   * - KASAN
     - Rust state and generic KASAN
     - 10 of 10
     - 10 of 10
   * - Lockdep
     - Rust state, PREEMPT_RT, and lockdep
     - 10 of 10
     - 10 of 10

The ten boots completed 80 cases. No case failed and no case skipped. The
KASAN logs contain no KASAN report. The lockdep logs contain no lock
dependency complaint. No boot contains a ``BUG``, warning, Oops, RCU stall,
or unexpected panic.

The KASAN full build retains the existing
``rust_maple_tree_store_complex()`` objtool warning outside this package.

Diagnostics
-----------

Targeted ``W=1`` builds for the scheduler, Rust, and KUnit objects pass in
all five configurations. Forced Clippy, Rustdoc, targeted rustfmt,
changed-line clang-format, and ``git diff --check`` pass.

Focused Sphinx completes. It may retain existing cross-document warnings
outside this package.

Strict checkpatch reports no errors, warnings, or checks after excluding
the new-file maintainer probe, Rust definition export metadata, and the
clang-format line break for one long call.

Disassembly shows direct Rust bodies for all six entries. C scheduler and
locking objects contain undefined references to these names. The helpers
expose only thread flags, tracepoints, interrupt and lockdep checks, task
state, CPU state, vCPU state, and static-key primitives.
