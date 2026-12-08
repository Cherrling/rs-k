.. SPDX-License-Identifier: GPL-2.0

Native memory-cgroup object charge state
========================================

Scope
-----

This package moves memory-cgroup object charge, uncharge, per-CPU stock
consume and refill, cached slab statistics, drain, and subtree flush state
into native Rust. It is the third production package in Stage H of Wave 6.

The package adds ``CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE`` as a Rust suboption.
The option depends on ``MEMCG``. It defaults to enabled. The complete C
implementation remains available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

Rust directly defines the public production entries:

* ``obj_cgroup_charge()``.
* ``obj_cgroup_uncharge()``.

Rust also directly defines these internal state entries:

* ``rust_memcg_obj_consume_stock_locked()``.
* ``rust_memcg_obj_refill_stock_locked()``.
* ``rust_memcg_obj_account_stock()``.
* ``rust_memcg_obj_drain_stock()``.
* ``rust_memcg_obj_stock_flush_required()``.
* ``rust_memcg_obj_charge_rounded()``.

C callers enter the Rust bodies directly when the option is enabled.
Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Per-CPU stock consumption before a page charge.
* Page-rounded charge size and remainder publication.
* Remainder refill after a successful page charge.
* Matching-slot, empty-slot, and round-robin victim selection.
* Central charged-byte transfer into a newly selected stock slot.
* Page and sub-page separation during stock refill.
* The page-size and ``U16_MAX`` flush thresholds.
* Cached reclaimable and unreclaimable slab statistic folding.
* Cached-stat flush when the owning object cgroup or NUMA node changes.
* Slot drain order, centralized remainder return, and object-cgroup release.
* Full-stock drain order.
* RCU-protected subtree flush selection.
* Failure recovery and all task-local test observation state.

Every selected production entry has a Rust function body. C helpers do not
forward a complete selected production entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The ``obj_cgroup`` and ``obj_stock_pcp`` layouts.
* A compile-time check that ties the C stock slot count to the Rust count.
* Per-CPU stock storage, local locks, work items, and drain flags.
* Stock field reads and updates.
* Object-cgroup references, RCU sections, and memory-cgroup ancestry.
* Page charge and uncharge operations.
* Slab and memory-cgroup statistics primitives.
* Node lookup and CPU hotplug callbacks.
* The workqueue scheduling boundary.
* The complete C fallback.

C exposes thirty narrow helpers to Rust. Each helper maps one layout read,
field update, lock operation, reference operation, lower accounting
primitive, page charge, or workqueue observation.

State behavior
--------------

``obj_cgroup_charge()`` first attempts to consume the requested bytes from a
matching current-CPU stock slot. If the stock has insufficient bytes, Rust
rounds the request to a page, charges whole pages, and adds the unused
remainder to the stock.

``obj_cgroup_uncharge()`` adds bytes to the current-CPU stock. Rust flushes a
whole page back to the memory cgroup when the cached value exceeds one page,
or when the value exceeds the per-slot storage limit.

When a stock has no matching or empty slot, Rust selects a round-robin victim,
drains it, transfers centralized remainder bytes, takes an object-cgroup
reference, and publishes the new slot. Statistics are cached with the slot
and node that own them. A node or slot change flushes the old statistics
before Rust publishes the new owner.

Rust drains slots in index order. For each slot, it returns whole pages to the
memory cgroup, moves the sub-page remainder to the centralized object-cgroup
counter, flushes cached statistics when needed, clears the slot, and drops
the object-cgroup reference.

The workqueue and CPU hotplug paths call the Rust drain body. The subtree
drain path calls the Rust RCU-protected flush predicate before it schedules a
per-CPU drain worker.

Failure behavior
----------------

The page-charge failure path returns the lower error without publishing a
stock remainder. The stock remains reusable after a failed charge.

Rust preserves the original ordering in which a successful page charge is
followed by remainder refill. A stock slot is published only after its
object-cgroup reference and central bytes are established. A slot is cleared
before its reference is dropped.

Drain occurs while the stock local lock is held. CPU hotplug drain relies on
the original exclusive CPU-dead contract. The subtree flush check holds RCU
while it observes slots and memory-cgroup ancestry.

The focused suite injects a pre-charge failure. The failed call returns
``-EAGAIN`` and does not modify the stock. A retry succeeds and returns to a
drained state.

Focused tests
-------------

``CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST`` adds the
``memcg_obj_charge_state`` suite. The behavior cases run with the Rust and C
implementations.

The native suite covers:

* Page rounding, remainder refill, stock consumption, and page flush.
* Matching-slot charge consumption.
* Full-stock drain and subtree flush selection.
* Cached-statistic folding, page and ``int16`` flush thresholds, and owner
  changes.
* Page-charge failure recovery.
* Four concurrent charge and uncharge workers.

Fallback and C-only configurations run the four behavior cases. Native
configurations also check task-local stage counters and failure controls.
SMP1 skips only the concurrency case.

The statistics case uses an isolated test stock and test-only object-cgroup
owners. It performs no production-stock drain and takes no object-cgroup
references from those owners.

ABI behavior
------------

The two public production entries and six internal Rust state entries remain
unexported. The thirty helpers, test-only stock, fake-slot, statistic, and
drain wrappers, Rust test controls, and KUnit suite also remain unexported.
The shared Rust unexported list covers every configuration.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The object-cgroup or per-CPU stock layout changes.
* Local-lock ownership or per-CPU selection changes.
* Slot count, round-robin order, or flush thresholds change.
* Page rounding, remainder transfer, or cached-stat folding changes.
* Drain order, reference release, or RCU ancestry checks change.
* Page charge, uncharge, statistics, or workqueue contracts change.
* A production or test symbol becomes exported.
* A helper starts selecting a production result or forwarding a complete
  public entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-08.

* Native, Native CMA, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with
  lockdep, and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 69 cases, skipped seven expected SMP1
  concurrency cases, and reported no failures.
* Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed all six cases on
  SMP4 and five cases with the concurrency skip on SMP1.
* Fallback and C-only passed four behavior cases on SMP4 and three cases with
  the concurrency skip on SMP1.
* KASAN, KCSAN, and lockdep reported no diagnostics.
* Native SMP4 passed 49 ``slab_*`` cases after the focused package tests.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with KUnit disabled.
* Native, Native CMA, KASAN, KCSAN, PREEMPT_RT, and Production define the two
  public entries and six internal state entries in ``rust/kernel.o``.
* Native configurations retain thirty helpers in ``mm/memcontrol.o``.
* Fallback and C-only retain both public entries in ``mm/memcontrol.o`` and
  use no native helper.
* No production, helper, test-control, or test-suite symbol entered the
  export tables.
* The Production image contains no package test-control symbol.
* Disassembly shows direct Rust calls for charge, uncharge, consume, refill,
  accounting, slab post-allocation, and slab-free transitions. The fallback
  retains the original C calls.
* Clippy, targeted Rustfmt, Rustdoc, clang-format, and
  ``git diff --check`` passed. Strict checkpatch reported no errors and no
  checks. It retained only its generic new-file warning after MAINTAINERS was
  updated. The Rust Sphinx target completed with only its existing
  ``../process/kernel-docs`` warning.
