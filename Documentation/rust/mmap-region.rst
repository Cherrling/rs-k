.. SPDX-License-Identifier: GPL-2.0

Native Rust VMA Region Creation Entry
=====================================

Status and scope
----------------

Rust directly defines the production entry ``mmap_region()`` with the original
ABI when ``CONFIG_RUST_MMAP_REGION`` is enabled. The previous C entry and
``rust_mmap_region()`` adapter are absent from Native builds.

The complete C implementation remains in ``mm/vma.c`` when
``CONFIG_RUST_MMAP_REGION=n``. C-only builds therefore retain the original
entry and helpers.

Rust owns these production decisions:

1. Mmap write-lock assertion ordering.
2. Memory-Deny-Write-Execute rejection.
3. Architecture VMA flag validation and rejection.
4. Shared writable file mapping selection.
5. Writable address-space registration and failure propagation.
6. Core VMA region creation dispatch.
7. Writable address-space cleanup on success and failure.
8. Final address-space validation.
9. Return-value propagation.

Retained C boundary
-------------------

The shared ``rust_mmap_region_state`` layout is declared in
``include/linux/mmap-region-rust.h``. Rust constructs the state directly from
the original ``mmap_region()`` arguments.

Ten named C helpers expose one projection, predicate, accounting transition,
existing operation, or validation. They do not select policy or order
cleanup. Rust owns control flow and error selection.

The retained boundary contains:

* Current address-space projection.
* The mmap write-lock assertion.
* The MDWE predicate.
* The architecture VMA flag predicate.
* The shared writable mapping predicate.
* Address-space writable registration and release.
* The existing ``__mmap_region()`` creation operation.
* Address-space debugging validation.
* The temporary creation-result projection.

The helper for the existing creation operation includes VMA setup, adjacent
merge, new-VMA allocation, completion, accounting, and callback handling.
Each nested Rust feature described in :doc:`mmap-region-create`,
:doc:`mmap-region-setup`, :doc:`mmap-region-prepare`,
:doc:`mmap-region-new-vma`, :doc:`mmap-region-file`, and
:doc:`mmap-region-complete` retains its existing operation boundary.

Ordering and invariants
-----------------------

The caller must hold the mmap write lock. Rust asserts that lock before it
tests MDWE or architecture flags.

An MDWE conflict returns ``-EACCES``. An architecture flag conflict returns
``-EINVAL``. No writable address-space registration occurs before these checks
succeed.

Rust registers a writable address-space only for a file mapping whose VMA flags
are shared and may-write. Registration failure returns the existing error.

After registration, Rust invokes the existing region creation operation. It
releases the writable registration exactly once after that operation returns,
including the error path. Rust validates the address space after cleanup and
returns the original region result.

Entry and ABI ownership
-----------------------

Native and Production ``rust/kernel.o`` objects define ``mmap_region``. Their
``mm/vma.o`` objects contain an undefined reference from the retained creation
helper and define exactly ten ``rust_helper_mmap_region_*`` helpers.

Fallback and C-only ``mm/vma.o`` objects define the complete C
``mmap_region()`` and contain no Native helpers. Their Rust objects do not
define ``mmap_region``. The old internal ``rust_mmap_region`` adapter symbol
is absent in every configuration.

``mmap_region()`` keeps its original non-exported symbol class. The automatic
Rust GPL exporter is suppressed for this entry and the four Rust KUnit
controls. An out-of-tree module that imports ``mmap_region()`` fails modpost
in Native, Fallback, and Production builds.

Testing
-------

``CONFIG_VMA_REGION_STATE_KUNIT_TEST`` registers the ``vma-region-state``
suite. It contains four cases:

1. MDWE rejection of a writable executable mapping with no published VMA.
2. Direct anonymous region creation, map-count publication, and removal.
3. Injected region failure after shared writable registration, cleanup of the
   address-space writable count, and successful retry.
4. Four kernel threads sharing one address space and performing 64 direct
   region creation and unmap cycles each.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4.
SMP1 passed three cases and skipped the concurrency case because fewer than
four CPUs were online. SMP4 passed all four cases. The eight focused starts
passed 28 cases with four expected concurrency skips.

The complete ``mmap_entry`` userspace suite passed on all seven non-production
configurations at SMP4. It covers:

* Successful writable shared file mappings.
* Sealed memfd writable mapping rejection.
* MDWE rejection of writable executable mappings.
* MDWE acceptance of readable executable mappings.
* Anonymous, fixed, file, locked, droppable, and populated mappings that reach
  the existing creation operation.

Native also passed the ``dup_mmap``, ``exit_mmap``, ``vma_unmap``, and
``vma_merge`` userspace suites. The standalone VMA userspace unit test passed
26 of 26 cases, including the C fallback definition of ``mmap_region()``.
Production SMP1 and SMP4 reached only the expected missing-root-filesystem
panic.

Validation record
-----------------

All eight package configurations passed ``LLVM=1 W=1`` without warnings or
errors: Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
``CONFIG_PROVE_LOCKING=y`` and ``CONFIG_LOCKDEP=y``, and Production.

The focused and production logs reported no unexpected BUG, warning, KASAN
report, KCSAN report, lock diagnostic, kernel Oops, or call trace. Targeted
Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk clang-format, strict
checkpatch, and ``git diff --check`` passed on the package source.

Review conditions
-----------------

Reopen a retained C boundary if any of these conditions changes:

* Direct entry code begins to construct a different state layout.
* Mmap lock ownership or assertion ordering changes.
* MDWE or architecture flag policy changes.
* Shared writable mapping classification changes.
* Address-space writable accounting changes.
* Region creation returns before all VMA, file, or accounting work is complete.
* Cleanup or validation ordering changes.
* A helper starts selecting an error or control-flow branch.
