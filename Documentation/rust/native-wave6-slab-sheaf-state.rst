.. SPDX-License-Identifier: GPL-2.0

Native slab sheaf state
=======================

Scope
-----

This package moves slab sheaf prefill, refill, return, allocation, and barn
exchange policy into native Rust. It is the first production package in
Stage H of Wave 6.

The package adds ``CONFIG_RUST_SLAB_SHEAF_STATE`` as a Rust suboption. The
option depends on native slab object allocation. It defaults to enabled. The
complete C implementation remains available when the option is disabled or
Rust is unavailable.

Direct entries
--------------

The package moves these production entries:

* ``kmem_cache_prefill_sheaf()``.
* ``kmem_cache_return_sheaf()``.
* ``kmem_cache_refill_sheaf()``.
* ``kmem_cache_alloc_from_sheaf_noprof()``.
* ``kmem_cache_sheaf_size()``.
* ``refill_sheaf()``.
* ``__prefill_sheaf_pfmemalloc()``.
* ``barn_get_empty_sheaf()``.
* ``barn_get_full_or_empty_sheaf()``.
* ``barn_replace_empty_sheaf()``.
* ``barn_replace_full_sheaf()``.

C callers enter the Rust bodies directly when the option is enabled.
Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Standard, oversize, spare, and barn sheaf selection.
* Full-before-empty barn precedence.
* Empty-to-full and full-to-empty barn exchanges.
* Full-sheaf capacity rejection and detached error encoding.
* Spare-sheaf ownership transfer.
* Refill capacity, partial-fill, and pfmemalloc retry decisions.
* Oversize replacement and old-sheaf return.
* Return fast-path installation, slow refill, barn publication, and rollback.
* Sheaf allocation pop, empty-sheaf failure, and KFENCE size preservation.
* Failure recovery and all task-local test observation state.

Every selected production entry has a Rust function body. C helpers do not
forward a complete selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* ``slab_sheaf``, ``slub_percpu_sheaves``, and ``node_barn`` layouts.
* Sheaf object arrays, cache capacity, object size, and GFP-derived fields.
* Per-CPU local lock and IRQ-safe barn spinlock operations.
* Intrusive barn lists and their entry counters.
* Empty-sheaf allocation and release, including allocation tagging.
* Bulk slab object allocation and sheaf object-array filling.
* KFENCE allocation, post-allocation hooks, and allocation tracing.
* Sheaf and refill statistics.
* CPU pinning and current-NUMA-node barn selection.
* ``__kfree_rcu_sheaf()``, RCU callback publication, the PREEMPT_RT deferred
  queue, and the lockdep wait-type override.
* The complete C fallback.

C exposes forty narrow helpers to Rust. Each helper maps one layout read,
field update, lock operation, list operation, allocation primitive, release
primitive, statistic, hook, trace, or policy-bit read.

State behavior
--------------

``kmem_cache_prefill_sheaf()`` returns a detached sheaf with at least the
requested object count. It first attempts the per-CPU spare, then a barn full
or empty sheaf, and finally allocation plus refill. Requests above the cache
capacity allocate a detached oversize sheaf.

``__prefill_sheaf_pfmemalloc()`` first forbids emergency reserves and uses
warning-free refill when pfmemalloc is permitted. If that fails, it retries
with the original flags and marks the sheaf for direct release on return.

``refill_sheaf()`` fills a regular sheaf to the cache capacity. A partial fill
is retained and reported as ``-ENOMEM``.

``kmem_cache_return_sheaf()`` installs an unused spare directly. Otherwise it
refills a complete sheaf before publishing it to the barn. Oversize,
pfmemalloc, full-barn, and refill-failure cases flush unused objects and
release the sheaf.

``kmem_cache_refill_sheaf()`` extends a sheaf in place when its capacity is
sufficient. It allocates and returns an oversize replacement when the request
exceeds the current capacity.

The barn entries preserve full-before-empty selection. A full replacement
returns ``-E2BIG`` when the full limit is reached, ``-ENOMEM`` when no empty
sheaf is available, and ``-EBUSY`` when a non-blocking lock attempt fails.

``kmem_cache_alloc_from_sheaf_noprof()`` preserves sheaf size when KFENCE
serves the allocation. It returns NULL after the sheaf becomes empty and
emits the original allocation trace on every path.

Failure behavior
----------------

Failed oversize prefill releases the detached sheaf. Failed regular prefill
flushes any partial objects before release. Failed return refill flushes and
releases the sheaf. A failed barn lock or exchange leaves ownership with the
caller or the barn according to the original contract.

The RCU free path remains in C. When it needs an empty sheaf, it calls the
native barn entry directly. Its callback, lockdep map, and PREEMPT_RT deferred
queue stay together to preserve their callback and lock-context contract.

Focused tests
-------------

``CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST`` adds the ``slab_sheaf_state`` suite.
The behavior cases run with the Rust and C implementations.

The suite covers:

* Standard prefill, allocation, empty failure, and return.
* True oversize prefill and return rollback.
* In-place refill and oversize replacement.
* Partial oversize refill with existing object-entry preservation.
* Return fast path, slow path, and barn replacement.
* Barn ``-E2BIG``, ``-ENOMEM``, and ``-EBUSY`` error paths.
* Barn full-before-empty precedence.
* Prefill, refill, and allocation-pop failure recovery.
* Four concurrent prefill, allocation, free, and return workers.

Native configurations also check task-local stage counters and failure
controls. SMP1 skips only the concurrency case.

ABI behavior
------------

The eleven production entries remain unexported. The forty helpers, two
test-only C wrappers, Rust test controls, and KUnit suite also remain
unexported. The shared Rust unexported list covers every configuration.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The sheaf, per-CPU, barn, or cache layout changes.
* Local-lock or barn-lock ordering changes.
* GFP policy bits, allocation flags, or pfmemalloc semantics change.
* The bulk fill, empty-sheaf release, KFENCE, post-allocation hook, trace, or
  statistics contract changes.
* The ``__kfree_rcu_sheaf()`` callback, lockdep map, or PREEMPT_RT deferred
  queue changes.
* A production or test symbol becomes exported.
* A helper starts selecting a production result or forwarding a complete
  entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-08.

* Native, Native CMA, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with
  lockdep, and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 72 cases, skipped seven expected SMP1
  concurrency cases, and reported no failures.
* Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed all seven cases on
  SMP4 and six cases with the concurrency skip on SMP1.
* Fallback and C-only passed four behavior cases on SMP4 and three cases with
  the concurrency skip on SMP1.
* KASAN, KCSAN, and lockdep reported no diagnostics.
* Native SMP4 passed 43 adjacent slab allocation, free, layout, SLUB, and
  cache-lifecycle cases with four existing SLUB skips.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with KUnit disabled.
* Native, Native CMA, KASAN, KCSAN, PREEMPT_RT, and Production define all
  eleven entries in ``rust/kernel.o``.
* Fallback and C-only retain the complete C implementation, with nine
  out-of-line entry symbols and two inline entries in these configurations.
* No production, helper, test-control, or test-suite symbol entered the
  export tables.
* The Production image contains no Rust test-control symbol.
* Disassembly shows direct calls from SLUB allocation, free, prefill, return,
  and refill paths to the selected Rust barn and refill entries.
* Clippy, targeted Rustfmt, Rustdoc, the Rust Sphinx target, strict
  checkpatch, clang-format, and ``git diff --check`` passed.
