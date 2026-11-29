.. SPDX-License-Identifier: GPL-2.0-only

Native page-pool lifecycle
==========================

Introduction
------------

``CONFIG_RUST_PAGE_POOL_LIFECYCLE`` selects native Rust for the page-pool
creation, allocation, recycling, fragment, direct-recycling, and destruction
state machines. The option builds on the native Rust page allocation, release,
fault, page-cache, and page-fragment boundaries.

Rust defines these thirteen production symbols:

* ``page_pool_create_percpu()``
* ``page_pool_create()``
* ``page_pool_alloc_netmems()``
* ``page_pool_alloc_pages()``
* ``page_pool_put_unrefed_netmem()``
* ``page_pool_put_unrefed_page()``
* ``page_pool_put_netmem_bulk()``
* ``page_pool_alloc_frag_netmem()``
* ``page_pool_alloc_frag()``
* ``page_pool_enable_direct_recycling()``
* ``page_pool_disable_direct_recycling()``
* ``page_pool_destroy()``
* ``page_pool_update_nid()``

All thirteen entries retain ordinary exports.

Rust also defines five internal entries:

* ``page_pool_use_xdp_mem()``
* ``page_pool_inflight()``
* ``page_pool_set_pp_info()``
* ``page_pool_clear_pp_info()``
* ``rust_page_pool_release_retry()``

These internal entries have no export metadata.

Ownership boundary
------------------

Rust owns these decisions:

* Parameter validation and initialization rollback.
* Ring-size policy and pool-list publication ordering.
* Allocation-cache refill, NUMA waiver, and fast-path selection.
* Order-zero bulk allocation and high-order allocation.
* DMA mapping failure handling and allocation accounting.
* Page-pool object association and final release selection.
* Direct, cached, ring, bulk, and fallback recycling policy.
* Fragment alignment, capacity, refill, and final release.
* NAPI-local direct-recycling admission.
* Direct-recycling enable, disable, and handoff validation.
* Pool user count and delayed destruction selection.
* Allocation-cache flushing after a NUMA-node change.
* Delayed-release retry, in-flight warning, and final teardown order.

C retains these primitives:

* Page-pool, page, NAPI, work, and XDP memory layouts.
* Page-allocator and page-reference operations.
* DMA mapping, synchronization, and unmapping.
* Memory-provider callbacks and provider lifetime primitives.
* Page-pool locks, reference counters, ptr_ring, XArray, and delayed work.
* Statistics, tracepoints, netlink, and diagnostics.
* The original ordinary export metadata.

The helper ABI is in ``include/linux/page-pool-lifecycle-rust.h``. The helpers
translate layouts, acquire locks, access storage, call allocator and DMA
primitives, and supply build-time values. They do not define a production
page-pool lifecycle entry.

Creation and rollback
---------------------

Rust validates the page-pool flags, DMA direction, DMA synchronization length,
ring size, and page order. It initializes the statistics, recycle ring,
counters, XArray, and optional memory provider in ownership order.

Each initialization failure releases only the resources already acquired.
Rust also rolls back a completed pool if pool-list publication fails. A failed
create call returns an error pointer and leaves no published pool.

Allocation and recycling
------------------------

Allocation takes an entry from the cache before it refills from the recycle
ring. Ring entries from another NUMA node are returned and counted as waived.
Order-zero pools use bulk allocation. Other pools use the requested compound
order. A failed DMA map returns the allocator reference and does not expose the
page-pool allocation.

A netmem with an extra object reference or a pressure-page allocation returns
to its provider or the page allocator. Other netmems can go to the lockless
cache in an allowed NAPI context or to the producer ring. A full ring returns
the final pool reference through the same provider and allocator path.

Bulk release compacts entries that reached zero object references. Rust groups
remaining entries by page pool and keeps the ring lock across each contiguous
approved group. A full group ring returns the unaccepted entries.

Fragments and direct recycling
------------------------------

Fragment allocation validates size, applies architecture alignment, and
drains a full fragment page before it obtains a new page. The fragment bias is
created only when a page becomes the active fragment page. Destroy drains all
remaining fragment bias before it starts release-side teardown.

Direct recycling is enabled only for a non-null NAPI owner. A repeated or
invalid owner assignment preserves the original diagnostic. Disabling direct
recycling invalidates the CPU selector before it clears the NAPI owner.

Destruction and delayed release
-------------------------------

``page_pool_destroy()`` drops the caller's pool-user reference. The final user
disables direct recycling, drains fragments, removes cached and ring entries,
scrubs DMA state, and checks the hold and release counters.

Rust destroys the pool immediately when no transfer remains. Otherwise it
marks the pool as detached and schedules the Rust retry callback. Each retry
repeats teardown and reschedules itself while transfer remains. Stalled
release warnings use the retained delayed-work timestamps.

NUMA changes
------------

``page_pool_update_nid()`` records the new allocation node and returns every
entry in the allocation cache. This prevents an allocation from consuming a
stale cached page from the previous node.

Focused KUnit
-------------

``CONFIG_PAGE_POOL_LIFECYCLE_KUNIT_TEST`` enables
``lib/tests/page_pool_lifecycle_kunit.c``. Native Rust runs eleven cases.
Fallback and C-only configurations run ten cases. The cases cover:

* Create, allocate, recycle, and destroy.
* Invalid flags, DMA parameters, synchronization length, and page order.
* High-order allocation and order-zero bulk allocation.
* Ring recycling and direct recycling.
* Fragment alignment, reuse, refill, and release.
* NUMA-node update and allocation-cache flush.
* Injected statistics, ring, list, and bulk-allocation failures.
* Four concurrent workers using independent pools.
* Delayed destruction after the final in-flight allocation returns.

The test-only failure state matches the task that armed it. Background
page-pool callers cannot consume the injected failure.

Validation
----------

Native, PREEMPT_RT with lockdep and ``PROVE_LOCKING``, and DEBUG_VFS with
PREEMPT_RT passed SMP1 and SMP4 with eleven of eleven cases. Fallback, C-only,
and KASAN with lockdep passed SMP1 and SMP4 with ten of ten cases.

Native ``rust/kernel.o`` defines all thirteen production entries. Native
``net/core/page_pool.o`` leaves all thirteen undefined and defines only
helpers. Fallback and C-only ``net/core/page_pool.o`` retain all thirteen
definitions. Native ``Module.symvers`` contains thirteen ordinary exports and
no duplicate or private exports.

External GPL and non-GPL modules linked all thirteen ordinary exports. Both
license classes rejected all five internal entries. Reverse disassembly shows
the Rust create, allocation, recycle, destroy, and NUMA-update paths.

Rustfmt, Clippy, Rustdoc, and focused Sphinx pass. Strict checkpatch reports
nine local prototype warnings required to attach ordinary export metadata.
``git diff --check`` passes.

Risk and reopening conditions
-----------------------------

A wrong hold and release transition can free a live pool or leak all of its
resources. A wrong reference or provider decision can double-free a netmem. A
wrong cache or ring admission can return a page that still has users. A wrong
DMA scrub order can unmap a page during device access.

Reopen this boundary if page-pool or netmem layout, page references, DMA
mapping, memory-provider lifetime, recycle storage, counter semantics, NAPI
ownership, or delayed-work behavior changes.
