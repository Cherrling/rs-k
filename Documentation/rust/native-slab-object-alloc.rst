.. SPDX-License-Identifier: GPL-2.0-only

Native slab object allocation
=============================

Introduction
------------

``CONFIG_RUST_SLAB_OBJECT_ALLOC`` selects native Rust for the SLUB object
allocation boundary. The option depends on Rust and SLUB.

Rust directly defines seven production symbols:

* ``kmem_cache_alloc_noprof()``
* ``kmem_cache_alloc_lru_noprof()``
* ``kmem_cache_alloc_node_noprof()``
* ``__kmalloc_noprof()``
* ``__kmalloc_node_noprof()``
* ``__kmalloc_cache_noprof()``
* ``__kmalloc_cache_node_noprof()``

All seven symbols retain their ordinary ``EXPORT_SYMBOL()`` class.

Ownership boundary
------------------

Rust owns these decisions:

* The zero-size sentinel and large-allocation threshold.
* General kmalloc cache selection and the default allocation policy.
* Per-cache, LRU, node, and explicit-cache dispatch.
* The original allocation caller address.
* Trace and KASAN ordering for general and cache-backed allocations.
* Partitioned-cache token propagation and kmalloc bucket propagation.
* Allocation failure injection and task-scoped test ownership.

C retains these primitives:

* SLUB freelists, slabs, per-CPU caches, sheaves, and nodes.
* The kmalloc cache tables, bucket tables, and cache geometry.
* KFENCE, pre-allocation and post-allocation hooks, and memory-cgroup
  accounting.
* The large kmalloc page allocator.
* KASAN, tracing, architecture allocation mechanisms, and export metadata.

The helper ABI is in ``include/linux/slab-object-alloc-rust.h``. Helpers expose
cache geometry and perform narrow backend operations. They do not define a
production allocation entry.

Allocation paths
----------------

Each Rust production entry captures its external caller with
``core::intrinsics::return_address()``. This preserves the C ``_RET_IP_``
contract without a C wrapper or a fragile second-level frame lookup.

The per-cache entries use the cache's original object size. They pass the
caller, default allocation flags, target node, and optional list LRU to the
SLUB backend. Rust then emits the original cache allocation trace.

The general kmalloc entries first compare the requested size with the largest
kmalloc cache. A larger request selects the page allocator and records the
rounded page allocation size. A zero-size request returns ``ZERO_SIZE_PTR``.
Other requests select a kmalloc cache and perform allocation, KASAN attachment,
and tracing in the original order.

The explicit cache entries accept an already selected kmalloc-compatible
cache. They trace with the requested size and selected cache geometry before
KASAN attachment, matching the retained C implementation.

ABI variants
------------

Rust generates the correct public signature for every combination of
``CONFIG_KMALLOC_PARTITION_CACHES`` and ``CONFIG_SLAB_BUCKETS``. Partitioned
allocations propagate the original token. Bucket allocations propagate the
original bucket table.

The native kobject path also selects a stable partition token for its
``DEVPATH_OLD=`` allocation. This keeps kobject rename and move behavior valid
when partitioned kmalloc caches are enabled.

Focused KUnit
-------------

``CONFIG_SLAB_OBJECT_ALLOC_KUNIT_TEST`` enables
``lib/tests/slab_object_alloc_kunit.c``. Native Rust runs eight default cases.
A build with slab buckets runs nine cases. Fallback and C-only configurations
run six cases.

The cases cover:

* Per-cache, LRU, and node allocation.
* Dynamic kmalloc and node allocation.
* Large kmalloc allocation and zero-size allocation.
* Explicit cache-backed kmalloc allocation.
* Bucket-backed allocation when buckets are enabled.
* Original caller propagation through the Rust entry.
* Object and large-allocation failure injection.
* Cache shrink, destruction, and four concurrent allocation workers.

The failure hooks use a task-scoped owner. Unrelated allocations from other
tasks cannot consume an injected failure.

Validation
----------

These configurations pass SMP1 and SMP4 KUnit boots:

=================================  ==========================  =============
Configuration                      Features                    Cases
=================================  ==========================  =============
Native                             lockdep                     8 of 8
Rust fallback                      lockdep                     6 of 6
C-only                             lockdep                     6 of 6
KASAN                              C-only, lockdep             6 of 6
PREEMPT_RT                         lockdep                     8 of 8
DEBUG_VFS                          PREEMPT_RT                  8 of 8
DEBUG_VM                           Native Rust, PREEMPT_RT     8 of 8
=================================  ==========================  =============

The Native build with both partitioned caches and slab buckets passes SMP1 and
SMP4 with nine of nine allocation cases. The same build passes the existing
kobject suite with thirteen of thirteen cases. Every test run powers down
normally.

Native object builds pass all four combinations of partitioned caches and slab
buckets. A Native ``CONFIG_SLUB_DEBUG=n`` object build also passes.

Native ``rust/kernel.o`` defines all seven entries. Native ``mm/slub.o``
defines none. Fallback and C-only objects retain the complete C
implementations. Native and fallback ``Module.symvers`` files preserve seven
ordinary exports. External GPL and proprietary modules link all seven entries.

Risk and reopening conditions
-----------------------------

A wrong threshold can send a cache-sized request to the page allocator or a
large request to a slab cache. A wrong token or bucket can select an
incompatible cache. A wrong caller value corrupts leak tracking and trace
attribution.

Trace, KASAN, memory-cgroup, and post-allocation hook ordering must remain
stable. A wrong order can report freed metadata, attach the wrong object
bounds, or expose a failed allocation to a trace consumer.

Reopen this boundary if SLUB cache geometry, kmalloc tables, buckets,
partitioned caches, KFENCE, allocation hooks, memory-cgroup accounting, KASAN,
tracing, architecture allocation primitives, or export metadata change.
