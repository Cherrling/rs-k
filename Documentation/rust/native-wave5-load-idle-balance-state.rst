.. SPDX-License-Identifier: GPL-2.0

Wave 5 global scheduler load state ownership
============================================

Scope
-----

This package moves the global scheduler load-average state machine into
native Rust.

The package adds ``CONFIG_RUST_SCHED_LOAD_IDLE_BALANCE_STATE`` as a Rust
suboption. The option depends on ``CONFIG_RUST`` and defaults to enabled.
The original C definitions remain complete when the option is disabled.

Direct entries
--------------

The package moves these production entries:

* ``get_avenrun()``.
* ``calc_load_fold_active()``.
* ``calc_global_load()``.
* ``calc_global_load_tick()``.

Callers enter the Rust bodies directly when the option is enabled. Fallback
and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Runqueue load folding and the active-count migration delta.
* Conditional update of the per-CPU active sample.
* Fixed-point load and exponential decay arithmetic.
* Sample-window threshold checks with wrapping jiffy order.
* Removal and accumulation of completed NO_HZ contributions.
* The three global exponential load transitions.
* Sample-window publication order.
* NO_HZ multi-period catch-up and adjusted exponential weights.
* The final NO_HZ index flip decision.
* Per-CPU tick folding, global accumulation, and next-window selection.

The four entries use the same Rust plan functions for production and focused
KUnit state transitions. Tests therefore exercise the ownership code rather
than a separate model.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* ``struct rq`` and its runqueue counters.
* ``calc_load_tasks``, ``calc_load_update``, and ``avenrun`` storage.
* The two NO_HZ delta counters and the NO_HZ read index.
* Jiffy reads and the configured ``LOAD_FREQ`` value.
* Atomic long operations and memory barriers.
* CPU topology and scheduler tick call sites.
* The complete C fallback.

The C helpers expose one storage field, one atomic operation, one time read,
or one NO_HZ primitive. They do not calculate a load delta, select a sample
window, perform exponential decay, or choose catch-up weights.

State transitions
-----------------

``calc_load_fold_active()`` reads one runqueue sample, computes
``nr_running - adjust + nr_uninterruptible``, stores the new active value
only when it changes, and returns the migration delta.

``calc_global_load_tick()`` applies the same fold to one CPU. It adds a
non-zero delta to the global task accumulator and advances the CPU sample
window by one ``LOAD_FREQ`` interval.

``calc_global_load()`` waits for the ten-jiffy sample delay. It then removes
the completed NO_HZ contribution, updates all three decayed load averages,
publishes the next sample window, and performs multi-period catch-up. Rust
writes the new update time before it flips the NO_HZ index.

``get_avenrun()`` reads the three global values before scaling. It adds the
requested offset and applies the requested shift to each value.

Failure behavior
----------------

The production entries allocate no memory and have no recoverable error
return. An early threshold failure leaves all load state unchanged. A zero
fold leaves the per-CPU sample unchanged. A zero NO_HZ contribution does not
touch the global task accumulator.

Focused tests use one-shot stage failure injection to observe a failed global
catch-up stage without changing shared production state. Failure controls
exist only when ``CONFIG_SCHED_LOADAVG_KUNIT_TEST`` is enabled.

Focused KUnit
-------------

``CONFIG_SCHED_LOADAVG_KUNIT_TEST`` adds the
``sched_loadavg`` suite. Common cases cover direct folding, global reads,
four concurrent workers, and repeated worker lifecycles.

Native cases add:

* Fixed-point load decay and multi-period power arithmetic.
* Wrapping sample-window comparisons.
* Positive, negative, and zero fold deltas.
* Three simultaneous global load transitions.
* Multi-period NO_HZ catch-up.
* Tick threshold and next-window decisions.
* Exact counters for all 32 Rust stages.
* One-shot failure injection.

The worker cases run the scheduler tick path and direct global reads with
either implementation selected.

ABI behavior
------------

Native builds define all four entries in Rust. The entries were not exported
before this package and remain unexported. Native, KASAN, and lockdep builds
therefore add no export records.

The native scheduler object contains an undefined reference to
``calc_load_fold_active()`` and no C definition of any moved entry. GPL and
proprietary module probes cannot resolve the unexported entries. Modpost
rejects both probes with an undefined-symbol diagnostic.

Validation record
-----------------

The package was validated on 2026-12-05 with x86_64 GCC and ``LLVM=1``
builds, Clang and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3. The focused
results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 9 pass
     - 9 pass
   * - Fallback
     - 4 pass
     - 4 pass
   * - C-only
     - 4 pass
     - 4 pass
   * - KASAN
     - 9 pass
     - 9 pass
   * - Lockdep
     - 9 pass
     - 9 pass

The ten boots complete 70 passing cases and no skips. The KASAN logs contain
no KASAN report. The lockdep logs contain no lock dependency complaint. No
boot contains a ``BUG``, Oops, RCU stall, or unexpected panic.

The KASAN build may retain the existing
``rust_maple_tree_store_complex()`` objtool warning outside this package.

Targeted ``W=1`` builds pass in all five configurations. Modules, forced
Clippy, Rustdoc, rustfmt, changed-line clang-format, focused Sphinx, strict
checkpatch, and ``git diff --check`` pass. Focused Sphinx may retain existing
cross-document warnings outside this package.
