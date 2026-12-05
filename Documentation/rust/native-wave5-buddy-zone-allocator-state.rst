.. SPDX-License-Identifier: GPL-2.0

Wave 5 buddy and zone allocator state
=====================================

Scope
-----

This package moves contiguous-page allocation policy and exact-size release
state into native Rust. It is the third production package in Stage E of
Wave 5.

The package adds ``CONFIG_RUST_BUDDY_ZONE_ALLOCATOR_STATE`` as a Rust
suboption. The option depends on ``CONFIG_RUST`` and ``CONFIG_MMU``, and
defaults to enabled. The original C definitions remain complete when the
option is disabled or Rust is unavailable.

Direct entries
--------------

The package moves these production entries:

* ``get_free_pages_noprof()``.
* ``get_zeroed_page_noprof()``.
* ``free_pages_exact()``.

C callers enter the Rust bodies directly when the option is enabled. Fallback
and C-only configurations keep the original C bodies and export metadata.

Rust ownership
--------------

Rust owns these production decisions:

* Removal of the high-memory request bit before address-producing allocation.
* Addition of the zeroed-page bit before single-page allocation.
* Selection of the NUMA and non-NUMA allocation primitive.
* Conversion of the returned page pointer to a virtual address.
* Rejection of a null allocation result.
* Allocation rollback when the post-allocation state cannot be published.
* Round-up of an exact allocation size to complete pages.
* Ascending-page release order for an exact allocation.
* The empty exact-release path for a null pointer and zero size.

The three production entries are Rust functions. Their request
normalization, error paths, and release order are not test-only models.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The page and zone layouts.
* The buddy allocator and per-CPU page lists.
* Watermarks and reclaim.
* NUMA policy and node selection.
* Page reference attachment and release primitives.
* Page-address translation.
* Ordinary export metadata and the complete C fallback.

The package adds one atomic helper for ``page_address()``. It does not filter
a request, add policy bits, select an entry body, iterate an exact release, or
forward a production entry to C.

State behavior
--------------

``get_free_pages_noprof()`` removes ``__GFP_HIGHMEM`` because the unsigned
long result cannot represent a high-memory page. It calls
``alloc_pages_noprof()`` on NUMA systems and
``alloc_pages_node_noprof(0, ...)`` on non-NUMA systems. A null result returns
zero. A live page is converted to its virtual address.

``get_zeroed_page_noprof()`` adds ``__GFP_ZERO`` and requests order zero
through ``get_free_pages_noprof()``. The nested call preserves the original
high-memory filter and allocation rollback path.

``free_pages_exact()`` rounds the supplied size up with the original
unsigned-wrap ``PAGE_ALIGN()`` behavior. It releases each page in ascending
virtual-address order until the rounded end is reached. A null pointer and
zero size release no page.

The test-only failure path releases a complete page tree after allocation
address conversion. Production builds contain no failure injector, stage
counter, observation state, selector, or test entry.

Focused tests
-------------

``CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST`` adds the
``buddy_zone_allocator_state`` suite. Common cases cover contiguous
allocation, zeroed allocation, exact-size release, multi-page rounding, zero
size, and four-worker concurrency.

Native cases add request-bit normalization, allocation order observation,
stage order, and allocation rollback. SMP4 runs four workers for 64
allocation and release cycles each. SMP1 configurations skip the concurrency
case.

ABI behavior
------------

Native builds define all three entries in Rust. C retains their ordinary
``EXPORT_SYMBOL`` records but does not define the functions. Rust automatic
GPL export generation excludes the three entries to prevent a second export
record.

Fallback and C-only builds define all three entries in ``mm/page_alloc.o``.
The ordinary export class is unchanged in every configuration class.

Validation record
-----------------

The package was validated on 2026-12-05 against baseline
``da37dc518535144d3533231bd1beca8b874f7872``. Native, fallback, and C-only
builds use GCC 16.2.0. KASAN and PREEMPT_RT with lockdep use Clang and LLD
21.1.8. All Rust builds use Rust 1.97.1. QEMU 11.1.3 runs the focused boots.

The focused results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 8 pass, 1 skip
     - 9 pass
   * - Fallback
     - 5 pass, 1 skip
     - 6 pass
   * - C-only
     - 5 pass, 1 skip
     - 6 pass
   * - KASAN
     - 8 pass, 1 skip
     - 9 pass
   * - PREEMPT_RT with lockdep
     - 8 pass, 1 skip
     - 9 pass

The ten focused boots pass 73 cases with five expected SMP1 concurrency
skips. No case fails. The KASAN logs contain no KASAN report. The PREEMPT_RT
lockdep logs contain no lock dependency complaint or suspicious RCU use. No
focused boot contains a BUG, Oops, RCU stall, or unexpected panic.

Native, KASAN, and PREEMPT_RT ``rust/kernel.o`` objects define all three
entries. Fallback and C-only ``mm/page_alloc.o`` objects define all three
entries. Native ``mm/page_alloc.o`` contains the ordinary export records and
undefined references. Each linked image has one strong definition per entry.

Native, KASAN, and PREEMPT_RT ``Module.symvers`` files list all three entries
as ordinary ``EXPORT_SYMBOL`` records. A proprietary external module imports
the three entries. The production image, built with the test option disabled,
contains no ``rust_buddy_zone_allocator_state_test_*`` selector. A production
SMP4 boot loads the proprietary module, runs allocation and release, and
shuts down without a runtime failure.

The production Rust object also compiles with ``CONFIG_NUMA`` disabled.
That build selects ``alloc_pages_node_noprof(0, ...)`` and keeps the three
Rust definitions.

Disassembly shows the complete allocation entries in ``rust/kernel.o``. The
free entry performs page rounding and ascending release in Rust. No
production entry is a C forwarding wrapper.

Targeted ``W=1`` builds for the changed Rust, helper, and test objects pass
in all five configurations. The changed Rust file passes
``rustfmt --check``. Clippy, Rustdoc, focused Sphinx, changed-line
clang-format, and ``git diff --check`` pass. Strict checkpatch reports no
errors. It reports two call-layout checks required by clang-format, and the
generic new-file inventory warning. Focused Sphinx reports only pre-existing
cross-reference warnings outside this package.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The page, zone, or page-allocation layout changes.
* High-memory filtering or zeroed-page policy changes.
* The NUMA allocation primitive changes.
* Page-address conversion adds a policy decision.
* Exact-release rounding or iteration order changes.
* Allocation rollback selects a different release primitive.
* The ordinary export class changes.
* A helper starts forwarding a production entry to C.
* Rust stops defining one of the three production entries.
* A fallback or C-only caller starts to use a native state symbol.
