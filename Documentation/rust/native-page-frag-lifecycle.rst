.. SPDX-License-Identifier: GPL-2.0-only

Native page-fragment lifecycle
==============================

Introduction
------------

``CONFIG_RUST_PAGE_FRAG_LIFECYCLE`` selects native Rust for the page-fragment
cache lifecycle. The option builds on the native Rust page allocation,
release, fault, and page-cache boundaries.

Rust defines four production symbols:

* ``page_frag_cache_drain()``
* ``__page_frag_cache_drain()``
* ``__page_frag_alloc_align()``
* ``page_frag_free()``

All four entries retain ordinary exports.

Ownership boundary
------------------

Rust owns these decisions:

* Cache refill and empty-cache state.
* Pressure-safe maximum-order allocation and order-zero fallback.
* Page address, order, and pressure-page encoding.
* Page-reference bias creation, consumption, and replacement.
* Fragment alignment, remaining capacity, and offset update.
* Oversized-fragment rejection with cache preservation.
* Cache drain and empty-cache transition.
* Fragment free and final frozen-page release.

C retains these primitives:

* Page, page-fragment cache, task, and direct-map layouts.
* Page address translation.
* Page-reference operations.
* Page allocation and frozen-page release.
* NUMA-local allocation selection.
* The original ordinary export metadata.

The helper ABI is in ``include/linux/page-frag-lifecycle-rust.h``. The helpers
translate addresses, change page references, allocate pages, release frozen
pages, and supply build-time layout constants. They do not define a production
page-fragment entry.

Refill and allocation
---------------------

An empty cache first attempts the maximum cache order with pressure-safe flags.
If that attempt fails, Rust retries order zero with the caller flags. Success
records the direct-map address, order, and pressure-page bit in the cache.

Rust adds the cache reference bias after refill. Each fragment consumes one
bias unit and updates the aligned offset. A full cache subtracts the remaining
bias. When other fragment references remain, Rust obtains a new cache page.
When the pressure page becomes unreferenced, Rust returns it immediately.

Drain and free
--------------

``page_frag_cache_drain()`` calls the low-level drain only for a non-empty
cache and then clears the encoded page. ``__page_frag_cache_drain()`` validates
the page reference, subtracts the caller-owned count, and releases the frozen
page if that subtraction reaches zero.

``page_frag_free()`` obtains the head page of a fragment, drops one fragment
reference, and releases the complete frozen allocation after the final
reference.

Focused KUnit
-------------

``CONFIG_PAGE_FRAG_LIFECYCLE_KUNIT_TEST`` enables
``lib/tests/page_frag_lifecycle_kunit.c``. Native Rust runs six cases.
Fallback and C-only configurations run five cases. They cover:

* Aligned allocation and contiguous cache reuse.
* Page-reference decrement during fragment release.
* Cache refill and complete drain.
* Oversized-fragment rejection without cache loss.
* Injected complete allocation failure.
* Injected high-order failure and order-zero fallback.
* Four concurrent workers using independent caches.

The test-only failure state matches the task that armed it. Background
page-fragment callers cannot consume the injected failure.

Validation
----------

These configurations passed SMP1 and SMP4:

* Native Rust with six of six cases.
* Rust fallback with five of five cases.
* C-only with five of five cases.
* KASAN with lockdep and five of five cases.
* PREEMPT_RT with lockdep and ``PROVE_LOCKING`` with six of six cases.
* DEBUG_VFS with PREEMPT_RT and six of six cases.

Native ``rust/kernel.o`` defines all four production entries. Native
``mm/page_frag_cache.o`` leaves all four undefined and defines only helpers.
Fallback and C-only ``mm/page_frag_cache.o`` define all four entries. Native
``Module.symvers`` contains four ordinary exports.

External GPL and non-GPL modules both linked all four ordinary exports. Both
license classes rejected an unexported page-allocation helper. Reverse
disassembly shows the Rust refill, fallback, reference-bias, alignment, and
drain paths.

Rustfmt, Clippy, Rustdoc, focused Sphinx, and ``git diff --check`` pass. Strict
checkpatch reports two local prototype warnings required to attach ordinary
export metadata and the retained ``VM_BUG_ON_PAGE()`` validation.

Risk and reopening conditions
-----------------------------

A wrong reference bias can free a live fragment or leak a page. A wrong offset
or alignment transition can overlap fragments. A wrong fallback can hide a
valid order-zero allocation. A wrong pressure-page decision can keep a
pressure allocation in the cache.

Reopen this boundary if page-fragment cache layout, page-reference semantics,
GFP pressure flags, allocation order, alignment arithmetic, or frozen-page
release changes.
