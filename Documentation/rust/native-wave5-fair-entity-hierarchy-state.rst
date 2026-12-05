.. SPDX-License-Identifier: GPL-2.0

Wave 5 fair-entity hierarchy state ownership
============================================

Scope
-----

This package moves fair-entity virtual-time, eligibility, and lag decisions
into the native Rust scheduler state machine.

The package adds ``CONFIG_RUST_SCHED_FAIR_ENTITY_HIERARCHY_STATE`` as a Rust
suboption. The suboption depends on ``CONFIG_RUST`` and defaults to enabled.
The original C implementations remain complete when the suboption is
disabled.

Direct entries
--------------

The package moves these production entries:

* ``avg_vruntime()``.
* ``update_zero_vruntime()``.
* ``entity_eligible()``.
* ``update_entity_lag()``.

C callers enter the Rust bodies directly when the suboption is enabled.
Fallback and C-only configurations retain the original C functions and
inline helpers.

Rust also defines the internal
``rust_sched_fair_entity_vruntime_eligible()`` body. The C entity-tree search
calls this body directly for subtree minimum virtual runtimes. The internal
entry remains unexported.

Rust ownership
--------------

Rust owns these production decisions:

* Whether the current entity participates in the weighted average.
* Weighted current-entity admission.
* Negative weighted-sum floor selection.
* Signed division and truncation.
* Zero-vruntime sum preservation and rollover.
* Single-current fallback when the queued sum has no weight.
* Eligibility key construction.
* Signed multiplication and overflow classification.
* Weighted eligibility comparison.
* Entity virtual-lag construction and clamping.
* Delayed-entity lag preservation.
* ``DELAY_ZERO`` admission.
* Entity-vlag storage order and inverse-lag change reporting.

``avg_vruntime()`` includes the current entity only when it remains on the
runqueue. It applies the historical left bias for a negative weighted sum
before division. It then moves ``zero_vruntime`` by the computed delta.

``entity_eligible()`` compares the weighted average with the entity key and
load. A signed multiplication overflow is resolved from the sign of the key.

``update_entity_lag()`` takes the current average, clamps lag to the EEVDF
slice bound, applies delayed-dequeue preservation, stores ``vlag``, and
reports whether the inverse lag differs from the entity virtual runtime.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Fair runqueue and scheduler-entity storage.
* Current-entity pointer storage.
* Zero-vruntime and weighted-sum storage.
* Sum-shift storage and EEVDF weight scaling.
* Entity high-load weight storage.
* Maximum slice selection.
* Fair runtime to virtual-time conversion.
* ``DELAY_ZERO`` scheduler-feature query.
* Runqueue locking and task lifetime.
* The complete C fallback.

The helper ABI is in ``include/linux/sched-rust.h``. The helpers read or
write one named storage field or apply one EEVDF conversion primitive. They
do not choose a current entity, average a weighted sum, classify
eligibility, clamp lag, apply delayed policy, or select the final result.

Failure behavior
----------------

The four entries have no allocation and no recoverable error return. The
weight round and clamp operations use wrapping semantics where the original
C state machine relies on modular arithmetic. A delayed entity preserves its
old lag when the new lag would decrease it. ``DELAY_ZERO`` prevents a delayed
entity from gaining positive lag.

The Rust tests use one-shot atomic failure injection at any declared stage.
The tests also run real fair tasks, repeated scheduling, and four concurrent
workers.

Focused KUnit
-------------

``CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST`` registers the
``sched_fair_entity_hierarchy`` suite. Native builds add nine cases. Fallback
and C-only builds add three behavior cases.

The common cases cover:

* Real fair-task scheduling.
* Four repeated task cycles.
* Four concurrent workers.

The native cases also cover:

* Weighted, unweighted, current-only, negative-floor, and empty averages.
* Zero-vruntime and weighted-sum preservation.
* Eligible and ineligible keys.
* Positive and negative signed-multiplication overflow.
* Positive, negative, and delayed lag clamping.
* ``DELAY_ZERO`` and inverse-lag change reporting.
* All twenty production stage counters.
* Failure injection and failure consumption.

ABI behavior
------------

All four entries were previously C symbols or inline helpers. Native builds
now define all four in Rust and emit one ordinary ``EXPORT_SYMBOL`` record
for each entry. C emits the export records. The Rust automatic GPL exporter
skips the same entries.

The Rust internal subtree-eligibility body and all Rust test controls remain
unexported. Fallback and C-only configurations add no new export record.

GPL and proprietary external modules import all four entries from Native,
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
     - 9 of 9
     - 9 of 9
   * - Fallback
     - Matching option off
     - 3 of 3
     - 3 of 3
   * - C-only
     - ``CONFIG_RUST=n``
     - 3 of 3
     - 3 of 3
   * - KASAN
     - Rust state and generic KASAN
     - 9 of 9
     - 9 of 9
   * - Lockdep
     - Rust state, PREEMPT_RT, and lockdep
     - 9 of 9
     - 9 of 9

The ten boots complete 66 cases. No case fails and no case skips. The KASAN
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
new-file maintainer probe, Rust definition export metadata, and required
conditional call-site formatting.

Disassembly shows direct Rust bodies for all four entries and the internal
subtree-eligibility body. C fair-scheduler objects contain undefined
references to these names. The helpers expose only runqueue storage,
weight scaling, slice conversion, scheduler-feature state, and EEVDF
primitives.
