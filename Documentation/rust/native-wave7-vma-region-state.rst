.. SPDX-License-Identifier: GPL-2.0

Wave 7 native VMA region entry state
====================================

Scope
-----

This package closes the remaining C adapter around VMA region creation. The
previous C ``mmap_region()`` body and ``rust_mmap_region()`` adapter are
removed from Native builds.

Rust directly defines the production entry ``mmap_region()`` with the original
arguments and return ABI. ``CONFIG_RUST_MMAP_REGION`` uses this entry on every
configuration with Rust and an MMU.

The complete C implementation remains in ``mm/vma.c`` when
``CONFIG_RUST_MMAP_REGION=n``. C-only builds therefore retain the original
entry and helpers.

Rust ownership
--------------

Rust constructs one ``rust_mmap_region_state`` at the direct entry. It captures
the current address space, file, address, length, VMA flags, file offset, and
userfaultfd list without a C initialization wrapper.

Rust owns the complete region-entry state machine. It checks the mmap write
lock, rejects MDWE conflicts, validates architecture VMA flags, decides
whether a shared writable file needs address-space registration, selects the
region operation, orders writable cleanup on success and failure, validates
the address space, and returns the selected result.

The shared ``rust_mmap_region_state`` layout and the direct entry declaration
are in ``include/linux/mmap-region-rust.h``. The complete region creation path
keeps its nested Rust orchestration for setup, preparation, adjacent merge,
new-VMA allocation, file attachment, completion, accounting, and callback
handling.

Retained C boundary
-------------------

Ten named ``rust_helper_mmap_region_*`` helpers expose one projection,
predicate, accounting transition, existing operation, or validation. The
helpers do not choose policy, select a final error, or order cleanup.

The helper groups are:

* Current address-space projection.
* Mmap write-lock assertion.
* MDWE and architecture VMA flag predicates.
* Shared writable mapping classification.
* Address-space writable registration and release.
* Existing ``__mmap_region()`` creation dispatch.
* Temporary result projection and final address-space validation.

The private ``rust_mmap_create_state`` and the internal ``__mmap_region()``,
``__mmap_setup()``, ``call_mmap_prepare()``, ``__mmap_new_vma()``,
``__mmap_new_file_vma()``, and ``__mmap_complete()`` operations remain in
``mm/vma.c``. They contain retained VMA, maple-tree, file, iterator, and
accounting layouts. Nested Rust modules own their policy when their feature
options are enabled. These internal operations are not selected production
entries for this package.

The full retained-boundary table, ownership, tests, risks, and exit
conditions are in :doc:`native-wave7-boundary-inventory`.

Ordering and invariants
-----------------------

The caller must hold the current mmap write lock before calling the entry.
Rust asserts that lock before it evaluates MDWE or architecture flags.

An MDWE conflict returns ``-EACCES`` and an architecture flag conflict returns
``-EINVAL``. Neither failure registers a writable address space or creates a
region.

Rust registers address-space writable state only for a file mapping whose VMA
flags are shared and may-write. A registration failure returns the existing
error without cleanup.

After registration, Rust calls the existing region operation once. It releases
writable registration exactly once after that operation returns, including an
injected failure and a region-creation error. Rust validates the address space
after cleanup and returns the original result.

The injected failure used by KUnit returns ``-ENOMEM`` before region creation,
releases the writable registration, leaves the VMA tree unchanged, and permits
a successful retry at the same address.

Entry, export, and object ownership
-----------------------------------

Native and Production ``rust/kernel.o`` objects define ``mmap_region``. Their
``mm/vma.o`` objects define no ``mmap_region`` entry and contain exactly ten
named Native helpers. Native disassembly contains
a complete Rust ``mmap_region`` body and no C dispatch wrapper.

Fallback and C-only ``mm/vma.o`` objects define the complete C
``mmap_region()`` and contain no Native helpers. Their Rust objects do not
define ``mmap_region``. The temporary ``rust_mmap_region`` adapter symbol is
absent in every configuration.

``mmap_region()`` keeps its original non-exported symbol class. The automatic
Rust GPL exporter is suppressed for the entry and the four KUnit controls. No
documented production export is added, removed, or reclassified.

An out-of-tree module that references ``mmap_region()`` fails modpost in
Native, Fallback, and Production builds. Modpost reports the symbol as
undefined in every probe.

Testing
-------

``CONFIG_VMA_REGION_STATE_KUNIT_TEST`` registers the ``vma-region-state``
suite. It contains four cases:

1. MDWE rejection of a writable executable direct request with no VMA
   publication.
2. Direct anonymous region creation, map-count publication, and removal.
3. Injected region failure after shared writable registration, cleanup of
   ``i_mmap_writable``, unchanged VMA state, and successful retry.
4. Four kernel threads sharing one address space and performing 64 direct
   region creation and unmap cycles each.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4.
SMP1 passed three cases and skipped the concurrency case because fewer than
four CPUs were online. SMP4 passed all four cases. The eight focused starts
passed 28 cases with four expected concurrency skips.

The complete userspace ``mmap_entry`` suite passed on all seven non-production
configurations. It exercises normal mapping calls through the direct Rust
``do_mmap()`` and ``mmap_region()`` entries, including shared writable file
mappings, MDWE, fixed mappings, population, and region failure.

Native passed the adjacent ``dup_mmap``, ``exit_mmap``, ``vma_unmap``, and
``vma_merge`` userspace suites. The standalone VMA userspace unit test passed
26 of 26 cases and compiled the complete C fallback without kernel-only type
dependencies. Production SMP1 and SMP4 reached only the expected
missing-root-filesystem panic.

Validation gate
---------------

All eight package configurations passed ``LLVM=1 W=1`` without warnings or
errors:

* Native.
* Fallback.
* C-only.
* KASAN.
* KASAN Native.
* KCSAN.
* PREEMPT_RT with ``CONFIG_PROVE_LOCKING=y`` and ``CONFIG_LOCKDEP=y``.
* Production.

The focused and production logs reported no unexpected BUG, warning, KASAN
report, KCSAN report, lock diagnostic, kernel Oops, or call trace. Targeted
Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk clang-format, strict
checkpatch, and ``git diff --check`` passed on the package source.

Risks
-----

The state-layout risk is a Rust and C disagreement about a field used by a
helper. The ABI risk is an accidental export or a changed by-value VMA flag
convention.

The policy risk is a helper that changes MDWE, architecture validation, or
shared writable classification. The cleanup risk is a writable address-space
count left elevated after region failure. The publication risk is a VMA
created before a failing entry decision.

The nested-boundary risk is a change to ``rust_mmap_create_state`` that makes
the retained creation helper select policy instead of executing one operation.
The concurrency risk is a lost or duplicated region when four callers share
one address space.

Review conditions
-----------------

Reopen this package if the request state layout or by-value VMA flag ABI
changes.

Reopen this package if a helper begins to select an error, policy branch,
writable registration class, cleanup order, or final result.

Reopen this package if ``rust_mmap_create_state`` or a nested region operation
starts defining a public entry or retaining entry policy.

Reopen this package if callers stop holding the mmap write lock or if a
consumer starts relying on a module export.

Reopen this package if a configuration with Rust and an MMU cannot compile the
direct entry or the complete C fallback.

The exit condition is one direct Rust definition for ``mmap_region()``, no C
definition in Native or Production, a complete fallback, exactly ten retained
helpers, an unchanged non-exported ABI, and a clean focused, adjacent,
diagnostic, symbol, documentation, and production-boot matrix.
