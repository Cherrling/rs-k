.. SPDX-License-Identifier: GPL-2.0-only

Native vmalloc area lifecycle
=============================

Introduction
------------

``CONFIG_RUST_VMALLOC_AREA_LIFECYCLE`` selects native Rust for virtual-area
creation, lookup, removal, mapping, failure rollback, atomic deferral, and
release. The option depends on Rust and MMU support.

Rust directly defines ten production symbols:

* ``get_vm_area()``
* ``get_vm_area_caller()``
* ``__get_vm_area_caller()``
* ``find_vm_area()``
* ``remove_vm_area()``
* ``vmap()``
* ``vfree_atomic()``
* ``vfree()``
* ``vunmap()``
* ``free_vm_area()``

``vmap()``, ``vfree()``, and ``vunmap()`` retain ordinary
``EXPORT_SYMBOL()`` metadata. ``free_vm_area()`` retains
``EXPORT_SYMBOL_GPL()``. The other six entries remain unexported.

Ownership boundary
------------------

Rust owns these decisions:

* Default and explicit virtual-address range selection.
* Area creation, caller propagation, lookup, removal, and identity checks.
* Vmap flag rejection and guard-flag normalization.
* Total-page admission, mapping rollback, and page-array ownership transfer.
* Null handling and interrupt-context dispatch.
* NMI, interrupt, and bad-address invariant enforcement.
* Deferred free selection and address alignment validation.
* Direct-map reset, physical-page release, page-array release, and metadata
  release order.
* Task-scoped area and mapping failure injection.

C retains these primitives:

* Virtual-address allocator, free trees, per-node state, and locking.
* Page-table traversal, mapping, unmapping, cache flush, and TLB primitives.
* KASAN, KMSAN, debug-object checks, kmemleak, and page-accounting hooks.
* Direct-map protection changes and large-page operations.
* Deferred work, per-CPU llist, scheduling, and architecture context tests.
* ``vm_struct`` and ``page`` layouts.

The helper ABI is in ``include/linux/vmalloc-area-lifecycle-rust.h``. Helpers expose
narrow address-allocation, page-mapping, protected-page, deferred-work,
context, and diagnostics primitives. They do not define a production area
lifecycle entry.

Area creation and lookup
------------------------

``get_vm_area()`` captures its external caller with
``core::intrinsics::return_address()``. The caller-specific and range-specific
entries use their supplied caller and range.

Each entry passes the size, flags, range, caller, node policy, and allocation
flags to the retained address allocator. The backend creates the page-rounded
reservation, adds a guard unless ``VM_NO_GUARD`` is set, allocates
``vm_struct``, publishes the address range, and applies non-allocation KASAN
visibility.

``find_vm_area()`` performs the retained read-only tree lookup.
``remove_vm_area()`` first checks the sleep context and page alignment. It then
unlinks the address range, performs debug and KASAN checks, poisons the virtual
range, and flushes the mapping.

Vmap lifecycle
--------------

``vmap()`` rejects ``VM_FLUSH_RESET_PERMS``. It warns for and removes
``VM_NO_GUARD`` because a missing top guard can compromise an adjacent mapping.
A request larger than the total page count returns null before allocation.

Rust requests an area and maps the supplied page array with the requested
protection. A mapping failure enters Rust rollback, which removes and releases
the new area without publishing it to the caller.

When ``VM_MAP_PUT_PAGES`` is present, Rust attaches the page array and count to
the area. This transfers ownership of the array and one page reference per
entry to the returned area.

Release paths
-------------

``vunmap()`` enforces the non-interrupt context, removes the mapping, reports a
missing area, and releases the area metadata.

``vfree()`` defers release when called in interrupt context. The atomic path
enforces the NMI prohibition, drops kmemleak tracking, and queues the address
on the current CPU's deferred-work list.

The sleepable path drops kmemleak tracking, removes the area, resets direct-map
permissions when requested, releases physical pages, frees the page array, and
frees the area metadata. Null is a no-op after the original context and
kmemleak checks.

``free_vm_area()`` removes the range identified by the supplied area and checks
that the removed object is the same object. It then releases the metadata.

Focused KUnit
-------------

``CONFIG_VMALLOC_AREA_LIFECYCLE_KUNIT_TEST`` enables
``lib/tests/vmalloc_area_lifecycle_kunit.c``. Native Rust runs eight cases.
Fallback and C-only configurations run six cases.

The cases cover:

* Two-page ``vmap()`` and ``vunmap()`` with content access.
* Multi-page ``vmalloc()`` and ``vfree()``.
* Reserved-area lookup and ``free_vm_area()``.
* Null and zero-count handling.
* Unsupported flags and guard normalization.
* Original caller propagation through ``vmap()``.
* Area allocation and page mapping failure with retry.
* Four concurrent ``vmap`` and ``vmalloc`` workers.

Validation
----------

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

Each configuration runs at SMP1 and SMP4.

The Native image also passes ``iov_iter`` at SMP1 and SMP4 with 17 of 17
cases. That suite transfers a page array through ``vmap(VM_MAP_PUT_PAGES)``
and releases it through ``vfree()``. The Native ``string`` suite passes 24 of
24 runnable cases at SMP1 and SMP4, with its four disabled benchmark cases
skipped by configuration.

Native ``rust/kernel.o`` defines all ten entries. Native ``mm/vmalloc.o``
defines none. Fallback and C-only objects retain all ten implementations.
Native and fallback ``Module.symvers`` files preserve three ordinary exports
and one GPL export. External GPL and proprietary modules link the required
subset.

Reverse disassembly shows the range, flag, count, context, null, rollback,
ownership-transfer, and release decisions in the Rust object.

Risk and reopening conditions
-----------------------------

A wrong address range or alignment can overlap another virtual mapping. A
wrong guard decision can expose an adjacent range. A wrong rollback can retain
an area after mapping failure. A wrong ownership transfer can free a caller's
page array or leak page references.

A wrong interrupt or NMI decision can sleep in atomic context or touch unsafe
state. A wrong removal, KASAN, cache-flush, direct-map, or page-release order
can retain stale translations or release live pages.

Reopen this boundary if the virtual-address allocator, free trees, area
metadata, page tables, KASAN, kmemleak, direct-map protection, deferred work,
context detection, tracing, or export metadata changes.
