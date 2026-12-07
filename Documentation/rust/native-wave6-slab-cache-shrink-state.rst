.. SPDX-License-Identifier: GPL-2.0

Native slab cache shrink state
==============================

Scope
-----

This package moves SLUB cache shrink, shutdown, final release, and empty-cache
query state into native Rust. It is the second production package in Stage H
of Wave 6.

The package adds ``CONFIG_RUST_SLAB_CACHE_SHRINK_STATE`` as a Rust suboption.
The option depends on SLUB. It defaults to enabled. The complete C
implementation remains available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

The package moves these production entries:

* ``__kmem_cache_do_shrink()``.
* ``__kmem_cache_shrink()``.
* ``__kmem_cache_shutdown()``.
* ``__kmem_cache_release()``.
* ``__kmem_cache_empty()``.

C callers enter the Rust bodies directly when the option is enabled.
Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Per-CPU flush before ordinary cache shrink.
* Barn shrink before node partial-list scanning.
* Barn traversal over possible nodes only.
* Full node identification range traversal with missing-node filtering.
* The node-lock interval for partial-slab scanning.
* The single free-object snapshot used for discard and promotion decisions.
* Empty-slab discard and partial-slab accounting updates.
* Promotion lists indexed by free-object count.
* Reverse promotion-list splice order at the head of the partial list.
* Detached slab release after the node lock is dropped.
* Shrink return status from the remaining node slab count.
* Locked per-CPU flush, optional RCU barrier, and barn cleanup at shutdown.
* Locked partial-slab cleanup and shutdown busy detection.
* The order of random sequence, per-CPU, statistics, and node metadata release.
* The empty-cache query across all allocated nodes.
* Failure recovery and all task-local test observation state.

Every selected production entry has a Rust function body. C helpers do not
forward a complete selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* ``kmem_cache``, ``kmem_cache_node``, ``node_barn``, and ``slab`` layouts.
* The node partial list and the SLUB object and in-use counters.
* IRQ-safe node list locking.
* Intrusive list initialization, movement, splice, pop, and traversal.
* Per-CPU cache flushing with the original context requirements.
* Barn shrink and cache sheaf detection.
* The RCU barrier.
* Empty-slab diagnostics and discarded-slab release.
* Node slab accounting and empty-slab discard accounting, including their
  debug and non-debug forms.
* Random sequence destruction, per-CPU sheaf destruction, and statistics
  release.
* The complete C fallback.

C exposes thirty-five narrow helpers to Rust. Each helper maps one layout
read, field update, lock operation, list operation, lower allocation or
release primitive, diagnostic, statistic, or cache operation.

State behavior
--------------

``__kmem_cache_shrink()`` flushes all per-CPU sheaves before it enters the
common shrink scan. ``__kmem_cache_do_shrink()`` shrinks every cache barn on a
possible node, then scans every allocated node. These traversals match
``for_each_node()`` and ``for_each_kmem_cache_node()`` respectively.

For each node, Rust holds ``n->list_lock`` while it walks the partial list.
It snapshots one free-object count for each slab. A full slab is never kept
on the partial list. An empty slab moves to the discard list, clears its
node-partial state, and updates node slab accounting. A slab with at most
thirty-two free objects moves to the matching promotion list.

Rust splices promotion lists in reverse index order while it still holds the
node lock. This places the most populated slabs first. Rust releases the lock
only after all list updates are complete. It then releases the detached empty
slabs without the lock.

``__kmem_cache_shutdown()`` uses the CPU-hotplug protected per-CPU flush.
When the cache has sheaves, shutdown waits for an RCU grace period before it
shrinks barns. It then scans each node for empty partial slabs while holding
the node lock. A remaining partial slab or a remaining node slab makes
shutdown return busy.

``__kmem_cache_release()`` preserves the final release order: random
sequences, per-CPU sheaves, statistics, and node metadata.

``__kmem_cache_empty()`` is true only when every allocated node has no partial
slabs and no remaining slabs.

Failure behavior
----------------

The selected shrink path preserves the original interrupted and no-lock
free assumptions. The free snapshot retains the original barrier after the
single ``slab->inuse`` read. Rust emits the fatal invariant diagnostic when
the interrupt state or free count violates the original contract.

Empty-slab release occurs only after the slab is detached from the node. A
busy shutdown returns before final metadata release, so the caller can free
the remaining objects and retry cache destruction. Rust does not release node
metadata while any node slab remains.

The focused suite injects a shrink-entry failure. The failed call makes no
cache state transition and returns ``-EAGAIN``. A retry succeeds and produces
an empty cache.

Focused tests
-------------

``CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST`` adds the
``slab_cache_shrink_state`` suite. The behavior cases run with the Rust and C
implementations.

The native suite covers:

* Partial free, empty-cache detection, shrink, and empty discard.
* Partial-slab promotion with a nonzero shrink result.
* Barn cleanup followed by shutdown and final release.
* Empty partial-slab discard during shutdown.
* Shutdown busy detection with a live object.
* Shrink-entry failure recovery.
* Four concurrent cache create, free, shrink, and destroy workers.

Fallback and C-only configurations run the six behavior cases. Native
configurations also check task-local stage counters and failure controls.
SMP1 skips only the concurrency case.

ABI behavior
------------

The five production entries remain unexported. The thirty-five helpers, the
test-only locked shutdown wrapper, Rust test controls, and KUnit suite also
remain unexported. The shared Rust unexported list covers every configuration.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* A cache, node, barn, or slab layout changes.
* The node list lock or its ordering changes.
* The partial list promotion order or free snapshot changes.
* Per-CPU flush, barn, RCU, diagnostic, or slab release semantics change.
* Shutdown busy detection or final release order changes.
* A production or test symbol becomes exported.
* A helper starts selecting a production result or forwarding a complete
  entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-08.

* Native, Native CMA, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with
  lockdep, and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 87 cases, skipped seven expected SMP1
  concurrency cases, and reported no failures.
* Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed all seven cases on
  SMP4 and six cases with the concurrency skip on SMP1.
* Fallback and C-only passed six behavior cases on SMP4 and five cases with
  the concurrency skip on SMP1.
* KASAN, KCSAN, and lockdep reported no diagnostics.
* Native SMP4 passed 49 ``slab_*`` cases, including this package's seven
  cases, and eight ``slub_test`` cases with four existing SLUB skips.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with the package test disabled.
* Native, Native CMA, KASAN, KCSAN, PREEMPT_RT, and Production define all
  five entries in ``rust/kernel.o``.
* Fallback and C-only retain the complete C implementation in ``mm/slub.o``.
* No production, helper, test-control, or test-suite symbol entered the
  export tables.
* The Production image contains no package test-control symbol.
* Disassembly shows direct SLUB cache creation and destruction, cache shrink,
  backend shutdown, and KASAN empty-query calls to the selected Rust entries.
* Clippy, targeted Rustfmt, Rustdoc, strict checkpatch, clang-format, and
  ``git diff --check`` passed. The Rust Sphinx target completed without
  errors. Its only warning was the existing ``../process/kernel-docs`` link.
