.. SPDX-License-Identifier: GPL-2.0-only

Native slab object free
=======================

Introduction
------------

``CONFIG_RUST_SLAB_OBJECT_FREE`` selects native Rust for the SLUB object free
boundary. The option depends on Rust and SLUB.

Rust directly defines two production symbols:

* ``kmem_cache_free()``
* ``kfree()``

Both symbols retain their ordinary ``EXPORT_SYMBOL()`` class.

Ownership boundary
------------------

Rust owns these decisions:

* Null and zero-size sentinel handling for ``kfree()``.
* Cache ownership validation for ``kmem_cache_free()``.
* The error-object policy for a null slab or mismatched cache.
* Slab and large-allocation classification.
* Original caller propagation.
* Free tracing for cache and general entries.
* Selection of the ordinary slab or large-allocation release path.
* Task-scoped failure injection and partial-free retry.

C retains these primitives:

* SLUB freelists, slabs, per-CPU caches, and sheaves.
* Page-to-slab and page-classification lookups.
* KFENCE, memory-cgroup accounting, KASAN, and free hooks.
* The large kmalloc page release operation.
* Tracing and export metadata.

The helper ABI is in ``include/linux/slab-object-free-rust.h``. Helpers expose
cache ownership, page classification, diagnostics, tracing, and narrow SLUB
release primitives. They do not define a production free entry.

Per-cache free
--------------

``kmem_cache_free()`` records its external caller with
``core::intrinsics::return_address()``. The Rust entry then performs the
retained page-to-slab lookup and obtains the owning cache.

When freelist hardening or explicit consistency checks require validation,
Rust rejects a null slab or a mismatched owning cache. The rejected object is
retained for diagnostic reporting and is not returned to the wrong cache.

After validation succeeds, Rust emits the original cache free trace and calls
the retained SLUB object release primitive with the original cache, slab,
object, and caller.

General free
------------

``kfree()`` records its external caller and emits the original general free
trace. A null pointer or ``ZERO_SIZE_PTR`` returns after tracing.

Rust classifies all other addresses through the retained page lookup. A slab
page follows the cache free path with its owning cache. A non-slab page
follows the retained large kmalloc page release path.

The injected slab and large-allocation failures return before the backend
release. A later normal call can release the still-owned object. Test
ownership is task-scoped, so unrelated frees from other tasks cannot consume
an injected failure.

Focused KUnit
-------------

``CONFIG_SLAB_OBJECT_FREE_KUNIT_TEST`` enables
``lib/tests/slab_object_free_kunit.c``. Native Rust runs eight cases with
freelist hardening. Fallback and C-only configurations run six cases.

The cases cover:

* Per-cache allocation and release.
* General kmalloc, large kmalloc, null, and zero-size release.
* Invalid-cache rejection and recovery.
* Original caller propagation through both Rust entries.
* Slab and large-allocation failure injection.
* Cache shrink, destruction, and four concurrent free workers.

Validation
----------

The validation matrix uses these configurations:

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

All fourteen focused boots passed at SMP1 and SMP4. Every run powered down
normally.

The same seven configurations also pass the adjacent cache lifecycle and
object allocation suites at SMP1 and SMP4. The cache lifecycle diagnostics
come only from its expected invalid-flag, free-pointer, name, and cache
construction failure injection.

Native ``rust/kernel.o`` defines both entries. Native ``mm/slub.o`` defines
neither entry. Fallback and C-only objects retain the complete C
implementations. Native and fallback ``Module.symvers`` files preserve two
ordinary exports. External GPL and proprietary modules link both entries.

Reverse disassembly shows the page-to-slab lookup, cache validation, error
diagnostic, trace, and SLUB helper path in ``kmem_cache_free()``. It also shows
the sentinel test, page classification, slab and large-allocation dispatch,
trace, and failure injection in ``kfree()``.

Rustfmt, Clippy, Rustdoc, focused Sphinx, the ``W=1`` build, strict checkpatch,
clang-format, and ``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong cache comparison can free an object through an incompatible cache and
corrupt a freelist. A wrong sentinel or page classification can pass an
invalid address to the slab or page release path.

Trace, KASAN, memory-cgroup, KFENCE, and free-hook ordering must remain stable.
A wrong order can attach diagnostics to a released object or bypass required
accounting.

Reopen this boundary if SLUB freelists, per-CPU caches, sheaves, cache
ownership validation, page-to-slab classification, large kmalloc release,
KFENCE, memory-cgroup accounting, KASAN, tracing, architecture primitives, or
export metadata change.
