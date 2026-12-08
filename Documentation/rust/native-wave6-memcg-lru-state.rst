.. SPDX-License-Identifier: GPL-2.0

Native memory-cgroup LRU state
==============================

Scope
-----

This package moves memory-cgroup LRU statistic reads, statistic updates, v1
and v2 reparenting, zone LRU size accounting, and MGLRU reparent and release
state into native Rust. It is the fourth production package in Stage H of
Wave 6.

The package adds ``CONFIG_RUST_MEMCG_LRU_STATE`` as a Rust suboption. The
option depends on ``MEMCG`` and defaults to enabled. The complete C
implementation remains available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

Rust directly defines these core production entries:

* ``lruvec_page_state()``.
* ``lruvec_page_state_monotonic()``.
* ``lruvec_page_state_local()``.
* ``mod_memcg_lruvec_state()``.
* ``reparent_memcg_lruvec_state_local()``.
* ``mem_cgroup_update_lru_size()``.
* ``rust_memcg_lru_reparent_v2()``.

When ``CONFIG_MEMCG_V1`` is enabled, Rust also directly defines
``reparent_memcg1_lruvec_state_local()``.

When ``CONFIG_LRU_GEN`` is enabled, Rust also directly defines
``lru_gen_reparent_memcg()`` and ``lru_gen_release_memcg()``.

C callers enter the Rust bodies directly when the option is enabled.
Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Compact statistic-index lookup and bad-index diagnostics.
* Negative-value clamping and monotonic raw reads.
* Disabled-memcg node-stat fallback selection.
* Dying-memcg ancestry redirection and RCU scope.
* Current-CPU pinning and ordered memcg and per-node statistic updates.
* Byte-to-page normalization for rstat propagation.
* Trace publication after the per-CPU updates.
* v2 LRU statistic-list selection and order.
* v1 LRU statistic-list selection and order.
* Per-node child subtraction before parent addition during reparent.
* Zone LRU decrement-before-check and increment-after-check order.
* MGLRU generation count, generation index, list splice, and page transfer.
* MGLRU active/inactive size correction when parent and child generations
  have different meanings.
* MGLRU zone-size accounting transfer.
* Memcg LRU list removal, generation-count decrement, and sequence advance.
* Failure injection and test observation state.

Every selected production entry has a Rust function body. C helpers do not
forward a complete selected production entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The memory-cgroup, per-node, lruvec, statistic, and MGLRU layouts.
* Per-CPU statistic storage and this-CPU operations.
* The memory-cgroup statistic index table and page unit table.
* Node lookup, node iteration, and zone iteration.
* Memory-cgroup ancestry, dying state, and RCU operations.
* rstat propagation and tracepoints.
* Per-lruvec locks and MGLRU memcg-list locks.
* MGLRU generation lists and page-count fields.
* Page statistics and zone statistics.
* Diagnostics and VM invariants.
* The complete C fallback.

Core configurations use 32 narrow C helpers. ``CONFIG_LRU_GEN`` adds 18 more,
for 50 helpers in total. Each helper maps one layout read, field update, lock
operation, list operation, per-CPU operation, lower accounting primitive,
diagnostic, node lookup, or statistic lookup.

State behavior
--------------

The three LRU readers first validate the compact statistic index. A missing
item returns zero after the original diagnostic. Regular reads clamp transient
negative values on SMP. The monotonic reader returns the raw value for safe
delta sampling. Disabled memory-cgroup reads use the corresponding node
statistic.

``mod_memcg_lruvec_state()`` reads the owning memory cgroup from the original
lruvec. If that cgroup is dying, Rust enters RCU and walks to the nearest live
ancestor. Rust then selects the matching non-dying node, pins the CPU, updates
the memory-cgroup and per-node per-CPU counters, converts the value to pages
for rstat, updates rstat, publishes the trace event, and releases the CPU pin.

The v1 and v2 reparent entries iterate possible nodes. For each node, Rust
reads the child's non-hierarchical statistic and applies the negative update to
the child before the positive update to the parent. The v2 entry covers every
LRU list plus reclaimable and unreclaimable slab bytes. The v1 entry covers the
original cgroup-v1 LRU statistic indexes.

``mem_cgroup_update_lru_size()`` applies a negative delta before checking the
new size. A negative size preserves the original warning and VM invariant,
then resets the counter. A positive delta is applied only after the check. The
caller retains the lru lock.

MGLRU reparenting iterates managed zones and anon/file types. For each child
generation, Rust moves the generation list to the corresponding parent
generation, clears the child page count, adds it to the parent, and corrects
the legacy active/inactive size when the parent and child generation meanings
differ. Rust then transfers every non-zero zone LRU size from child to parent.

Release iterates possible nodes and locks each node's memcg LRU list. An
already unhashed entry is left unchanged. A hashed entry is removed, its
generation count is decremented, and the sequence advances only when the old
current generation becomes empty. The lock is released after every node.

Failure behavior
----------------

The focused test control can inject a failure at statistic read, statistic
write, reparent, zone-size update, MGLRU reparent, or MGLRU release. Native
test cases verify that an injected read returns zero and a retry observes the
original value. They also verify that an injected zone-size update leaves the
counter unchanged and a retry applies the transition.

Production configurations do not contain the test controls.

Focused tests
-------------

``CONFIG_MEMCG_LRU_STATE_KUNIT_TEST`` adds the ``memcg_lru_state`` suite. The
behavior cases run with the Rust and C implementations.

The native suite covers:

* Aggregated, monotonic, and local statistic reads, including SMP clamping.
* Zone LRU size increments, decrements, and zero updates.
* CPU-pinned statistic updates on a live memory cgroup.
* Isolated non-hierarchical statistic reparenting.
* Byte and page-unit normalization.
* MGLRU generation list, page count, active-size, and marker transfer.
* MGLRU release, generation count, and sequence advancement.
* Injected read and zone-size failures with successful retries.
* Four concurrent statistic update workers.

Fallback and C-only configurations run the read, zone-size, update, and
concurrency behavior cases. SMP1 skips only the concurrency case.

An additional Native configuration enables ``CONFIG_MEMCG_V1`` and
``CONFIG_LRU_GEN``. It runs all eight cases, including both MGLRU cases.

The MGLRU fixtures are isolated local lruvecs and zeroed node state. They do
not remove or transfer production reclaim lists.

ABI behavior
------------

The seven core production entries and three conditional V1 or MGLRU entries
remain unexported. The up to 50 helpers, test fixtures, Rust test controls,
and KUnit suite also remain unexported. The shared Rust unexported list covers
every configuration.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The memory-cgroup, per-node, lruvec, statistic, or MGLRU layout changes.
* The compact statistic index, statistic unit, or clamp behavior changes.
* Per-CPU pinning, this-CPU updates, rstat propagation, or trace order
  changes.
* Dying-memory-cgroup ancestry or RCU handling changes.
* Node, zone, LRU list, or reparent order changes.
* Zone-size update or underflow behavior changes.
* MGLRU generation selection, active-state test, list splice, or page transfer
  changes.
* MGLRU release, generation count, sequence update, or lock order changes.
* A production or test symbol becomes exported.
* A helper starts selecting a production result or forwarding a complete
  public entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-08.

* Native, Native CMA, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with
  lockdep, and Production passed ``LLVM=1 W=1`` builds.
* An additional Native ``MEMCG_V1`` and ``LRU_GEN`` configuration passed the
  same build.
* The 16 focused boots passed 84 cases, skipped eight expected SMP1
  concurrency cases, and reported no failures.
* Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed six cases on SMP4
  and five cases with the concurrency skip on SMP1.
* Fallback and C-only passed four behavior cases on SMP4 and three cases with
  the concurrency skip on SMP1.
* Native ``MEMCG_V1`` and ``LRU_GEN`` passed eight cases on SMP4 and seven
  cases with the concurrency skip on SMP1.
* KASAN, KCSAN, and lockdep reported no diagnostics.
* Adjacent memcg, SLUB, slab lifecycle, and slab state suites passed 80 cases.
  The built-in SLUB suite skipped three built-in-only or kprobe-only cases.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with KUnit disabled.
* Native core configurations define seven entries in ``rust/kernel.o``.
  Native ``MEMCG_V1`` and ``LRU_GEN`` defines all ten entries.
* Native core configurations retain 32 helpers. Native ``MEMCG_V1`` and
  ``LRU_GEN`` retain all 50 helpers in ``mm/memcontrol.o`` and
  ``mm/vmscan.o``.
* Fallback and C-only retain the original C entries and use no native helper.
* No production, helper, test-control, or test-suite symbol entered the
  export tables.
* The Production image contains no package test-control symbol.
* Disassembly shows direct Rust calls for statistic reads and writes, v1 and
  v2 reparent, zone-size updates, and MGLRU reparent and release.
* Rustfmt, Clippy, Rustdoc, clang-format, ``git diff --check``, and the Rust
  Sphinx target passed.
* Strict checkpatch reported no errors and one expected warning about the
  retained ``VM_BUG_ON`` invariant.
