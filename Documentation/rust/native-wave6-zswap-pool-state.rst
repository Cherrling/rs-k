.. SPDX-License-Identifier: GPL-2.0

Wave 6 zswap pool state
=======================

Scope
-----

This optional package moves zswap pool construction, reference, lookup, and
release state to Rust.

Rust directly defines these production entries:

* ``zswap_pool_create()``.
* ``zswap_pool_destroy()``.
* ``__zswap_pool_empty()``.
* ``__zswap_pool_release()``.
* ``zswap_pool_tryget()``.
* ``zswap_pool_get()``.
* ``zswap_pool_put()``.
* ``zswap_pool_current()``.
* ``zswap_pool_current_get()``.
* ``zswap_pool_find_get()``.

C callers enter the Rust bodies directly when
``CONFIG_RUST_ZSWAP_POOL_STATE`` is enabled. The complete C implementation
remains available when the option is disabled.

All ten entries are unexported. Helpers, test controls, and the KUnit suite
also remain unexported.

Ownership
---------

Rust owns pool construction. Construction checks the empty compressor and
existing-pool condition, allocates the pool, prepares the crypto and zsmalloc
backend, registers CPU-hotplug state, initializes the initial reference, and
publishes the created diagnostic.

Rust owns construction rollback. A failure at pool allocation, backend
preparation, CPU-hotplug registration, or reference initialization removes
only the resources that were prepared.

Rust owns reference acquisition and release. A failed tryget returns no
reference. A successful current or compressor lookup returns one held
reference. The caller pairs that reference with ``zswap_pool_put()``.

Rust owns current-pool lookup. The unlocked form acquires one reference under
RCU. The locked form asserts the pools lock. A missing pool preserves the
retained warning only when zswap has a pool.

Rust owns compressor lookup. The function asserts the pools lock, traverses
the RCU list, compares the stored compressor name, and skips a pool whose
reference can no longer be acquired.

Rust owns the empty transition. The final put enters Rust, takes the pools
lock, checks that the dying pool is not current, removes the RCU list entry,
initializes the release work, and schedules it.

Rust owns delayed release. The release callback waits for an RCU grace period,
warns if the reference is nonzero, exits the eliminated reference, and
destroys the pool.

C retains the following boundaries:

* The ``struct zswap_pool`` and crypto context layouts.
* Crypto compressor selection and transformation setup.
* Zsmalloc pool creation and destruction.
* Per-CPU context allocation and CPU-hotplug callback registration.
* Per-CPU reference storage and reference primitives.
* RCU, list, spinlock, and lockdep primitives.
* Workqueue storage, initialization, and scheduling.
* Global zswap pool storage, tunables, diagnostics, and lifetime flag.
* The complete C fallback.

The package uses 30 narrow C helpers. Each helper performs one retained
allocation, reference, list, lock, workqueue, diagnostic, or conversion
operation. No helper selects construction admission, rollback, lookup,
reference ownership, list removal, release order, or destruction order.

Concurrency and release
-----------------------

``zswap_pool_current_get()`` holds an RCU read-side critical section while it
observes the first list entry and tries to acquire a reference. A null entry
returns no reference.

``zswap_pool_find_get()`` runs under the pools lock. It can skip a pool whose
reference is already dead and continue to the next entry.

``__zswap_pool_empty()`` runs from the final reference callback under the
pools lock. It publishes release work before the lock is released.

``__zswap_pool_release()`` waits for RCU readers before it checks and exits
the reference. A failed nonzero check warns, then follows the original
unconditional exit and destruction path.

The Rust create, destroy, and release entries are not inlined. Their symbols
remain visible in the kernel object for ownership and disassembly checks.

Focused tests
-------------

``CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST`` registers the ``zswap-pool-state``
suite. Tests boot with ``zswap.enabled=1``.

The suite has seven cases:

1. Null input behavior.
2. Pool creation and delayed release.
3. References that delay release.
4. One-shot failure injection at all three construction stages.
5. Current-pool and compressor lookup.
6. Stage coverage, bounds, failure consumption, and reset.
7. Four concurrent current-pool acquisitions.

SMP1 runs six cases and skips the concurrency case. SMP4 runs all seven
cases.

Validation
----------

The validation matrix uses eight ``LLVM=1 W=1`` configurations:

* Native.
* Fallback.
* C-only.
* KASAN fallback.
* KASAN native.
* KCSAN.
* PREEMPT_RT with lockdep.
* Production.

Native, KASAN native, KCSAN, and PREEMPT_RT run the focused suite at SMP1 and
SMP4. These eight focused boots pass 52 cases and skip four expected SMP1
concurrency cases. KCSAN also runs two additional SMP1 and SMP4 stability
rounds. Those rounds pass 26 cases and skip two expected concurrency cases.

All seven test configurations run the ``page_alloc_free``,
``pageblock_migratetype_state``, and ``folio_migration`` adjacent suites at
SMP1 and SMP4. The 42 configuration and CPU cells pass 335 adjacent cases with
seven expected SMP1 concurrency skips.

Native configurations define all ten production entries in
``rust/kernel.o``. The native C object retains the 30 helpers and no selected
production entry. Fallback and C-only configurations retain the complete C
implementation.

``Module.symvers`` contains no production, helper, test-control, or suite
symbol. A module ABI probe rejects imports of all ten production entries.

Production runs with KUnit disabled and ``zswap.enabled=1``. SMP1 and SMP4
reach the expected missing-root-filesystem panic without a package diagnostic.
Both boots report ``zswap: loaded using pool lzo``.

KCSAN runs with ``nohz=off``. Rustfmt, Native and Production Clippy, Rustdoc,
Sphinx, changed-line clang-format, strict checkpatch, and ``git diff --check``
pass.

Risks
-----

The construction risk is a missing rollback step. A failed stage can leave a
CPU-hotplug instance, per-CPU context, zsmalloc pool, or reference active.

The lookup risk is a reference acquired after death or a null current pool
dereference. The current path therefore checks for a null entry before the
tryget.

The transition risk is list removal without the pools lock or release work
scheduled after the pool is freed.

The release risk is an early destroy before RCU readers leave or a skipped
cleanup after the nonzero-reference warning.

The exit condition is one native definition for every selected entry, a
complete C fallback, balanced reference ownership, and a clean focused,
adjacent, diagnostic, symbol, ABI, documentation, and production boot matrix.
