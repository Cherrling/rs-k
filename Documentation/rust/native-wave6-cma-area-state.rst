.. SPDX-License-Identifier: GPL-2.0

Native CMA area state
=====================

Scope
-----

This package moves CMA area creation, validation, activation, early
reservation, allocation, and release state into native Rust. It is the sixth
production package in Stage H of Wave 6.

The package adds ``CONFIG_RUST_CMA_AREA_STATE`` as a Rust suboption. The
option depends on ``RUST`` and ``CMA`` and defaults to enabled. The complete C
implementation remains available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``cma_get_base()``.
* ``cma_get_size()``.
* ``cma_new_area()``.
* ``cma_drop_area()``.
* ``cma_init_reserved_mem()``.
* ``cma_validate_zones()``.
* ``cma_activate_area()``.
* ``cma_reserve_pages_on_error()``.
* ``cma_reserve_early()``.
* ``cma_intersects()``.
* ``cma_alloc_frozen()``.
* ``cma_alloc_frozen_compound()``.
* ``cma_alloc()``.
* ``cma_release_frozen()``.
* ``cma_release()``.

C callers enter the Rust bodies directly when the option is enabled. Fallback
and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* CMA slot selection, publication, naming, count, and total-page accounting.
* Reserved-memory size, alignment, pageblock, and range validation.
* Zone-result caching and activation failure classification.
* Bitmap allocation order, early reservation prefix marking, and pageblock
  initialization order.
* Activation rollback for bitmap, zone, and pageblock failure.
* Early range selection and reservation-prefix advancement.
* Physical byte-range intersection results.
* Bitmap candidate order, alignment mask and offset, and contiguous-page
  checks.
* Physical allocation retry, busy-range rollback, and final allocation state.
* Page-tag, refcount, and release ordering.
* Range lookup, in-use checks, bitmap restoration, and availability count.
* Failure injection and test observation state.

Every selected production entry has a Rust function body. C helpers do not
forward a complete selected production entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The ``struct cma``, range, page, and pageblock layouts.
* CMA slot storage and the fixed array of areas.
* Memblock discovery, reservation, and physical-memory validity.
* Page allocator isolation and contiguous-range allocation.
* Bitmap allocation and update primitives.
* CMA spinlock and allocator mutex operations.
* Page conversion, page-tag reset, refcount, and contiguous-page checks.
* Virtual-address conversion for early memory.
* Diagnostics, tracing, sysfs accounting, and VM counters.
* The complete C fallback.

The package uses 68 narrow C helpers. Each helper maps one layout read, field
update, lock operation, bitmap operation, allocator operation, page
operation, hardware boundary, diagnostic, trace, or accounting operation.

State behavior
--------------

Area creation checks the fixed slot capacity and publishes the count before
initializing the selected slot. A null name uses the original incrementing
``cmaN`` convention. Rust then records the page count, page-per-bit order,
range layout, NUMA node, and global CMA page total.

Reserved-memory registration rejects zero-sized, unreserved, unaligned, and
pre-pageblock requests. The successful path creates one range and initializes
its base, early PFN, and count.

Activation allocates one bitmap per range before changing page state. A bitmap
failure, invalid zone result, or pageblock failure enters the rollback path.
Rollback frees allocated bitmaps, returns unreserved pages to the buddy
allocator unless reservation-on-error is set, subtracts the area from the
global total, clears the count, and reports activation failure.

Early reservation rejects activation, bad pageblock or page-per-bit alignment,
zero size, and requests larger than the available count. Rust selects the
first range with enough unreserved space, returns its virtual address, advances
the early prefix, and reduces the available count.

Allocation converts page counts to bitmap bits, computes the requested align
mask and range offset, and scans each live range. Rust rejects candidates with
non-contiguous pages, retries busy physical ranges, and clears the exact
bitmap prefix when a physical allocation fails. A successful range is tagged,
traced, and accounted before return.

Release first validates that the page range belongs to one CMA range. The
refcounted form drops one reference per page and warns for pages still in use.
Rust then frees the physical range, clears the bitmap prefix, increases the
available count, accounts the release, and emits the release trace.

Failure behavior
----------------

The focused test control can inject area creation, bitmap allocation,
pageblock initialization, physical allocation, and physical release failures.
Native tests verify that area failure leaves the slot count unchanged and
activation failure restores the global total and clears the area.

Allocation failure tests verify that physical failure restores the available
count and leaves the bitmap empty. Four workers repeat the failure path and
must preserve both state fields.

Release tests use a dry-run physical release while checking bitmap and count
restoration. Production configurations do not contain these controls.

Focused tests
-------------

``CONFIG_CMA_AREA_STATE_KUNIT_TEST`` adds the ``cma_area_state`` suite. The
behavior cases run with the Rust and C implementations.

The native suite covers:

* Range intersection boundaries.
* Early reservation and activated-area rejection.
* Zone validation caching and invalid-zone rollback.
* Area creation failure.
* Bitmap failure during activation rollback.
* Physical allocation rollback.
* Release bitmap and available-count restoration.
* Area slot and total-page lifecycle.
* Four concurrent allocation-failure workers.

Fallback and C-only configurations run the range, early reservation, zone,
allocation rollback, release, and concurrency cases. SMP1 skips only the
concurrency case.

The fixtures use isolated CMA metadata and one allocated pageblock. They do
not create a production reserved-memory area.

ABI behavior
------------

The 15 production entries remain unexported. Two public allocator entries
retain their existing GPL export class through the C export annotations. The
68 helpers, test-only wrappers, Rust test controls, and KUnit suite remain
unexported. The complete C implementation is selected by
``CONFIG_RUST_CMA_AREA_STATE=n``.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* A CMA, range, page, or pageblock layout changes.
* CMA slot capacity, slot naming, or global page accounting changes.
* Memblock reservation, minimum alignment, or physical-memory validity
  changes.
* Bitmap size, alignment mask, offset, or candidate order changes.
* Bitmap lock, allocator mutex, or lock order changes.
* Activation bitmap, zone, or pageblock order changes.
* Activation rollback or reservation-on-error behavior changes.
* Contiguous-range allocation, retry, or rollback behavior changes.
* Page tag, refcount, contiguous-page, or release order changes.
* A production or test symbol becomes exported.
* A helper starts selecting a range, changing a bitmap, or forwarding a
  production entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-08.

* Native, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, and
  Production passed ``LLVM=1 W=1`` builds.
* The 12 focused boots passed 90 cases, skipped six expected SMP1 concurrency
  cases, and reported no failures.
* Native, KASAN, KCSAN, and PREEMPT_RT passed nine cases on SMP4 and eight
  cases with the concurrency skip on SMP1.
* Fallback and C-only passed six behavior cases on SMP4 and five cases with
  the concurrency skip on SMP1.
* KASAN and lockdep reported no diagnostics.
* The KCSAN focused runs used ``nohz=off`` and reported no package
  diagnostics. A default NO_HZ boot reports an existing scheduler data race
  in ``kthread_is_per_cpu()`` outside this package.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with KUnit disabled.
* Native configurations define all 15 entries in ``rust/kernel.o``.
* Native configurations retain 68 helpers in ``mm/cma.o``.
* Fallback and C-only retain the original C entries in ``mm/cma.o`` and use
  no native helper.
* ``Module.symvers`` contains no package helper, test-control, or test-suite
  export. The Production image contains no package test-control symbol.
* Disassembly shows direct Rust calls for area activation, area creation,
  early reservation, frozen allocation and release, and refcounted allocation
  and release.
* Rustfmt on the package file, Clippy, Rustdoc, clang-format,
  ``git diff --check``, and the Rust Sphinx target passed. The repository-wide
  ``rustfmtcheck`` target still reports existing formatting differences in
  unrelated files.
