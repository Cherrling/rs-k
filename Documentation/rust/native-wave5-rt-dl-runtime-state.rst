.. SPDX-License-Identifier: GPL-2.0

Wave 5 real-time and deadline runtime state ownership
=====================================================

Scope
-----

This package moves real-time and deadline task classification into the native
Rust scheduler state machine.

The package adds ``CONFIG_RUST_SCHED_RT_DL_RUNTIME_STATE`` as a Rust
suboption. The suboption depends on ``CONFIG_RUST`` and defaults to enabled.
The original C inline definitions remain complete when the suboption is
disabled.

Direct entries
--------------

The package moves these production entries:

* ``rt_prio()``.
* ``rt_or_dl_prio()``.
* ``rt_task()``.
* ``rt_or_dl_task()``.
* ``rt_or_dl_task_policy()``.
* ``dl_prio()``.
* ``dl_task()``.
* ``dl_time_before()``.

C callers enter the Rust bodies directly when the suboption is enabled.
Fallback and C-only configurations retain the original static inline
definitions.

Rust ownership
--------------

Rust owns these production decisions:

* Real-time priority lower and upper range membership.
* Combined real-time and deadline priority admission.
* Deadline priority range membership.
* Task priority classification for RT, RT-or-DL, and DL queries.
* Normal, FIFO, round-robin, and deadline policy classification.
* Distinction between policy identity and priority-boosted task state.
* Wrapping deadline subtraction.
* Signed deadline ordering.

``rt_or_dl_task()`` uses task priority and therefore includes RT-mutex
priority boosting. ``rt_or_dl_task_policy()`` reads the task policy and
therefore excludes priority boosting.

``dl_time_before()`` subtracts the second deadline from the first as an
unsigned value, reinterprets the delta as signed, and reports a negative
delta. This preserves ordering across the wrapping deadline domain.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* ``MAX_DL_PRIO``, ``MAX_RT_PRIO``, and scheduler policy constants.
* Task priority and policy storage.
* Scheduler-class tables and callbacks.
* RT and DL runqueues, trees, timers, and bandwidth state.
* RT-mutex and PI storage.
* The complete C fallback.

This package adds zero C helper functions. Rust reads the named task fields
directly. The scheduler headers expose direct declarations only when the
Rust option is enabled.

Failure behavior
----------------

The eight entries have no allocation and no recoverable error return. Their
results depend only on the supplied priority, the task priority or policy,
or the two deadline values. Deadline comparison uses wrapping arithmetic.

The Rust tests use one-shot atomic failure injection at any declared stage.
They also run normal, RT, and DL task classification, repeated task cycles,
and four concurrent workers with mixed RT and DL policies.

Focused KUnit
-------------

``CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST`` registers the
``sched_rt_dl_runtime`` suite. Native builds add eight cases. Fallback and
C-only builds add five behavior cases.

The common cases cover:

* Priority boundaries below DL, at DL, inside RT, and at the RT limit.
* Wrapping, reversed, and equal deadline order.
* Current, FIFO, and deadline task classification.
* Four concurrent mixed RT and DL workers.
* Four repeated task cycles.

The native cases also cover:

* All eight production stage counters.
* Failure injection and failure consumption.
* Production stage observation during a real task cycle.

ABI behavior
------------

All eight entries were previously static inline functions. Native builds now
define all eight in Rust and emit one ordinary ``EXPORT_SYMBOL`` record for
each entry. C emits the export records. The Rust automatic GPL exporter
skips the same entries.

All Rust test controls remain unexported. Fallback and C-only
configurations retain inline functions and add no new export record.

GPL and proprietary external modules import all eight entries from Native,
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
     - 8 of 8
     - 8 of 8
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
     - 8 of 8
     - 8 of 8
   * - Lockdep
     - Rust state, PREEMPT_RT, and lockdep
     - 8 of 8
     - 8 of 8

The ten boots complete 68 cases. No case fails and no case skips. The KASAN
logs contain no KASAN report. The lockdep logs contain no lock dependency
complaint. No boot contains a ``BUG``, warning, Oops, RCU stall, or unexpected
panic.

The KASAN full build may retain the existing
``rust_maple_tree_store_complex()`` objtool warning outside this package.

Diagnostics
-----------

Targeted ``W=1`` builds for the scheduler, Rust, and KUnit objects pass in
all five configurations. Forced Clippy, Rustdoc, targeted rustfmt,
changed-line clang-format, and ``git diff --check`` pass.

Focused Sphinx completes. It may retain existing cross-document warnings
outside this package.

Strict checkpatch reports no errors, warnings, or checks after excluding the
new-file maintainer probe, ordinary export metadata, and required conditional
header formatting.

Disassembly shows direct Rust bodies for all eight entries. RT and deadline
scheduler objects contain undefined references to these names. No C helper is
present for priority, policy, task, or deadline classification.
