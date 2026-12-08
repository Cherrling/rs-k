.. SPDX-License-Identifier: GPL-2.0

Native swap slot state
======================

Scope
-----

This package moves swap cluster slot allocation, relocation, count decrement,
batch release, range accounting, and final cluster disposition into native
Rust. It is the fifth production package in Stage H of Wave 6.

The package adds ``CONFIG_RUST_SWAP_SLOT_STATE`` as a Rust suboption. The
option depends on ``SWAP`` and defaults to enabled. The complete C
implementation remains available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``swap_usage_add()``.
* ``swap_usage_sub()``.
* ``swap_range_alloc()``.
* ``swap_range_free()``.
* ``relocate_cluster()``.
* ``__swap_cluster_alloc_entries()``.
* ``alloc_swap_scan_cluster()``.
* ``__swap_cluster_put_entry()``.
* ``__swap_cluster_free_entries()``.
* ``swap_put_entries_cluster()``.

C callers enter the Rust bodies directly when the option is enabled. Fallback
and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Slot candidate order and allocation eligibility.
* Cluster order, count, flag, and list-state transitions.
* Cached-folio scan and reclaim selection.
* Table population for folio and hibernation allocations.
* Global in-use, availability-list, and free-page accounting decisions.
* Swap count decrement through the inline count and extended table.
* Contiguous release batching and memory-cgroup uncharge grouping.
* Release barrier and page-availability update order.
* Empty, nonfull, fragment, full, and discard cluster disposition.
* Failure injection and test observation state.

Every selected production entry has a Rust function body. C helpers do not
forward a complete selected production entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The swap device, cluster, table, memcg table, and folio layouts.
* Cluster, device, global-cluster, and availability-list locks.
* Per-CPU and sequential cluster storage.
* Intrusive lists, atomics, and lock operations.
* Swap table encoding, decoding, and entry operations.
* Swap-cache folio and hibernation placeholder operations.
* Reclaim callbacks and reclaim workqueue scheduling.
* Zswap invalidation, architecture invalidation, and block callbacks.
* Diagnostics and VM invariants.
* The complete C fallback.

The package uses 57 narrow C helpers. Each helper maps one layout read, field
update, lock operation, table operation, swap-cache operation, reclaim
callback, list primitive, atomic operation, hardware invalidation, or
diagnostic.

State behavior
--------------

Allocation starts by checking that the locked cluster can accept the requested
order. Rust rejects a range that exceeds the remaining cluster count. For
each candidate, Rust scans the requested slots, checks the existing entry
types and counts, and consults global swap fullness before selecting cached
folios for reclaim.

The reclaim path drops the cluster lock, reclaims cached folios one at a time,
and reacquires the lock. Rust then checks whether the cluster remains usable
at the same order. An empty cluster makes the scan restart at the beginning.
A failed or interrupted reclaim leaves the next candidate search to Rust.

Rust adds the selected folio or hibernation placeholder to the swap table,
sets the cluster order on the first allocation, increases the cluster count,
and accounts the allocated range. It then moves the cluster to its fragment,
full, nonfull, free, or discard state and publishes the next candidate offset.

Range allocation adds the device in-use count. When the device becomes full,
Rust removes it from the availability list and schedules reclaim if the
global swap state is full. Range release invalidates zswap and architecture
caches, calls the block-device notification callback, orders the release
barrier before increasing the global free-page count, and restores the device
to the availability list when it was the first release from a full device.

Single-entry decrement updates the inline count. An overflow count uses the
extended table and frees that table when all extended counts drain. Batch
release groups non-cached count-one entries, clears their table and optional
zero state, groups consecutive memory-cgroup identifiers, uncharges the
groups, accounts the released range, and moves the cluster to nonfull or
empty state.

The high-level put entry groups consecutive non-cached slots and flushes the
group before a cached slot or non-count-one slot interrupts it. Rust releases
the cluster lock before reclaiming cached entries from the requested range.

Failure behavior
----------------

The focused test control can inject a failure at scan, allocation, single put,
batch release, or the high-level put entry. Native tests verify that a failed
single put leaves its count unchanged, a failed release leaves its cluster
count unchanged, a failed high-level put leaves the batch pending, and retries
complete the original transition.

Production configurations do not contain the test controls.

Focused tests
-------------

``CONFIG_SWAP_SLOT_STATE_KUNIT_TEST`` adds the ``swap_slot_state`` suite. The
behavior cases run with the Rust and C implementations.

The native suite covers:

* Slot scan, hibernation allocation, relocation, decrement, and release.
* Repeated partial release from a cluster already on the nonfull list.
* Range allocation and release with global free-page restoration.
* High-level batch release of multiple non-cached slots.
* Injected scan, allocation, put, release, and batch-entry failures.
* Four concurrent range-accounting workers.

Fallback and C-only configurations run the slot behavior, repeated partial
release, range accounting, high-level batch release, and concurrency cases.
SMP1 skips only the concurrency case.

The test fixtures use isolated local clusters, tables, lists, and sequential
cluster state. They do not allocate a production swap device.

ABI behavior
------------

The ten production entries remain unexported. The 57 helpers, test-only
wrappers, Rust test controls, and KUnit suite also remain unexported. The
complete C implementation is selected by
``CONFIG_RUST_SWAP_SLOT_STATE=n``.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* A swap device, cluster, table, memcg-table, or folio layout changes.
* Cluster, device, per-CPU, sequential, or availability-list lock order
  changes.
* Slot scan, reclaim, order, count, or candidate selection changes.
* Swap table encoding or extended-count behavior changes.
* Memory-cgroup uncharge grouping or range cleanup order changes.
* Global free-page, in-use, or availability-list update order changes.
* Empty, nonfull, fragment, full, or discard cluster transitions change.
* A production or test symbol becomes exported.
* A helper starts selecting a slot, changing a count, or forwarding a
  production entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-08.

* Native, Native CMA, Native without memory cgroups, Fallback, C-only, KASAN,
  KCSAN, PREEMPT_RT with lockdep, and Production passed ``LLVM=1 W=1``
  builds.
* The 16 focused boots passed 68 cases, skipped eight expected SMP1
  concurrency cases, and reported no failures.
* Adjacent swap-page-fault, memcg object-charge, memcg LRU, slab, and SLUB
  boots passed 81 cases, kept five existing skips, and reported no failures.
* Native, Native CMA, Native without memory cgroups, KASAN, KCSAN, and
  PREEMPT_RT passed five cases on SMP4 and four cases with the concurrency
  skip on SMP1.
* Fallback and C-only passed four behavior cases on SMP4 and three cases with
  the concurrency skip on SMP1.
* KASAN, KCSAN, and lockdep reported no diagnostics.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with KUnit disabled.
* Native configurations define all ten entries in ``rust/kernel.o``.
* Native configurations retain 57 helpers in ``mm/swapfile.o``.
* Fallback and C-only retain the original C entries in ``mm/swapfile.o`` and
  use no native helper.
* All nine ``Module.symvers`` files contain zero production, helper,
  test-control, or test-suite exports for this package.
* The Production image contains no package test-control symbol.
* Disassembly shows direct Rust calls for slot allocation and release,
  cluster relocation, and range accounting.
* Rustfmt, Clippy, Rustdoc, clang-format, ``git diff --check``, strict
  checkpatch, and the Rust Sphinx target passed. A full ``htmldocs`` build
  with warnings as errors still reports existing errors in unrelated
  ``core-api``, DRM, and networking documentation.
