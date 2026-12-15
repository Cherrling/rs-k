.. SPDX-License-Identifier: GPL-2.0

Wave 7 native mprotect entries
==============================

Scope
-----

This package closes the remaining C operation adapters in ``mm/mprotect.c``.
``CONFIG_RUST_MPROTECT_ENTRY_STATE`` selects the direct-entry configuration
after ``CONFIG_RUST_MPROTECT`` and ``CONFIG_RUST_VMA_MODIFY_STATE`` are
enabled.

Rust directly defines two production symbols:

* ``mprotect_fixup()``
* ``do_mprotect_pkey()``

The package removes the two C wrappers from direct-entry builds:

* The ``mprotect_fixup()`` wrapper calls ``rust_mprotect_fixup()``.
* The ``do_mprotect_pkey()`` wrapper calls ``rust_mprotect_do()``.

``CONFIG_RUST_MPROTECT`` remains the lower-level orchestration switch.
Disabling ``CONFIG_RUST_MPROTECT_ENTRY_STATE`` restores the C wrappers that
call the two Rust adapters. Disabling ``CONFIG_RUST_MPROTECT`` restores the
complete C implementation. C-only builds disable every Rust option.

Rust ownership
--------------

``rust/kernel/mprotect_entry_state.rs`` defines both direct entries. Each
entry constructs the retained request state and delegates to the existing
Rust protection state machine:

.. list-table::
   :header-rows: 1

   * - Production entry
     - Rust state machine
   * - ``mprotect_fixup()``
     - ``mprotect::fixup()``
   * - ``do_mprotect_pkey()``
     - ``mprotect::do_mprotect()``

Rust owns entry dispatch, result propagation, and restoration of the
``pprev`` result after a successful fixup. The existing module retains
ownership of request validation, mmap-lock acquisition, growth-policy
selection, the VMA loop, per-VMA permission conversion, security ordering,
memory accounting, VMA modification, page-protection changes, and
population decisions.

Two new C helpers initialize shared layouts:

* ``rust_helper_mprotect_entry_state_fx()`` initializes the fixup state from
  the caller's VMA, iterator, TLB gather, previous VMA, and legacy flags.
* ``rust_helper_mprotect_entry_state_do()`` initializes the syscall-entry
  state from the current mm and request arguments.

The generic ``mmu_gather`` definition is visible to bindgen only for the
direct-entry configuration. This gives the Rust entry exact layout and
alignment for its private TLB storage. C retains the architecture-specific
TLB flush routine.

Retained C boundary
-------------------

The two new helpers initialize layout only. They do not validate a request,
select a growth policy, choose an operation branch, update a VMA, change a
page-table entry, or select a return value.

The existing helper family in ``mm/mprotect.c`` remains in C. It exposes one
field projection, predicate, lock operation, flag conversion, page-table
walk, security callback, VMA operation, accounting step, TLB operation, or
other retained primitive. Rust retains ownership of the branches that call
these helpers.

The complete boundary table, ownership rules, tests, risks, and exit
conditions are in :doc:`native-wave7-boundary-inventory`.

Ordering and invariants
-----------------------

The direct entries preserve the original contracts:

1. ``do_mprotect_pkey()`` creates the request state, validates arguments in
   the existing order, acquires the killable mmap write lock, selects growth
   policy, and enters the production VMA loop.
2. ``mprotect_fixup()`` creates the per-VMA state and enters the existing
   fixup state machine.
3. A successful fixup publishes the returned previous VMA through
   ``pprev``. A failure leaves the caller's ``pprev`` value unchanged.
4. ``do_mprotect_pkey()`` finishes the TLB gather and releases the mmap lock
   on every path after lock acquisition.

The direct entry layer adds no preemption, locking, publication, or cleanup
step. The caller must meet the original mmap write-lock, iterator, TLB, VMA,
alignment, range, and architecture contracts.

The KUnit failure controls run after the layout helper and before dispatch.
An injected failure therefore returns the original error value without
changing a VMA, page table, map count, or output pointer.

Entry, export, and object ownership
-----------------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production ``rust/kernel.o``
objects define both direct entries. Their ``mm/mprotect.o`` objects define
neither entry and exactly the two new helpers.

Fallback and non-direct KASAN ``mm/mprotect.o`` objects define both complete
C wrappers and no direct Rust entry. Their Rust objects define
``rust_mprotect_fixup()`` and ``rust_mprotect_do()``. The two new helpers are
absent.

C-only ``mm/mprotect.o`` objects define both complete C entries. The new
helpers, direct Rust entries, and old adapters are absent.

Both production entries keep their original unexported symbol class. The
automatic Rust GPL exporter is suppressed for both entries and four KUnit
controls. Native, KASAN Native, KCSAN, PREEMPT_RT, Production, and C-only
images contain neither direct entry nor old adapter in ``Module.symvers``.
Fallback and non-direct KASAN retain the two adapter exports.

Native and Production disassembly contains complete Rust bodies for both
entries and no call to an old adapter. Fallback disassembly contains the two
C wrappers and one call from each wrapper to its matching adapter.

An external module that references both entries fails modpost in Native,
Fallback, and Production builds. The module ABI remains unchanged despite
the object ownership change.

Testing
-------

``CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST`` registers the
``mprotect-entry-state`` suite. It contains six cases:

1. Rejection of an unaligned address, conflicting growth flags, zero length,
   length overflow, invalid protection, and growth mismatch.
2. An in-place writable-to-read-only transition and restoration.
3. A middle-range split, read-only enforcement, data preservation, and
   restoration merge.
4. A direct ``mprotect_fixup()`` call that validates the ``pprev`` output,
   VMA flags, page permissions, and stage counts.
5. Independent failure injection at both direct entries with unchanged VMA
   flags, map count, and output pointer.
6. Four kernel threads that share one address space. Each worker toggles a
   populated private page 16 times while the test checks counts, data, and
   map-count invariants.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass SMP1 and SMP4.
SMP1 passes five cases and skips the concurrency case because fewer than four
CPUs are online. SMP4 passes all six cases.

All seven non-production configurations pass the complete userspace
``mprotect`` suite. The suite covers read, write, execute, and ``PROT_NONE``
transitions, fault recovery, split and merge, growth policy, pkeys, sealed
VMAs, locked-page population, file-backed mappings, and concurrent workers.

Native passes the focused suite and the adjacent KUnit suites ``vma_state``,
``exit_mmap``, ``mmap-entry-state``, ``brk-entry-state``,
``vma-region-state``, ``vma-modify-state``, ``mremap-entry-state``,
``vma_unmap``, and ``dup_mmap``.

Production SMP1 and SMP4 reach only the expected missing-root-filesystem
panic.

Validation gate
---------------

All eight package configurations pass ``LLVM=1 W=1`` without source warnings
or errors:

* Native.
* Fallback.
* C-only.
* KASAN.
* KASAN Native.
* KCSAN.
* PREEMPT_RT with ``CONFIG_PROVE_LOCKING=y`` and ``CONFIG_LOCKDEP=y``.
* Production.

The focused, adjacent, userspace, and production logs report no unexpected
BUG, warning, KASAN report, KCSAN report, lock diagnostic, kernel Oops, or
call trace. Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk
clang-format, strict checkpatch, and ``git diff --check`` pass on the package
source.

Risks
-----

The ABI risk is a wrong symbol linkage, argument width, conditional
declaration, or return conversion. The layout risk is a mismatch between a
Rust-created state and a retained C helper. In particular, ``mmu_gather``
must retain its exact C size and alignment on every enabled architecture.

The ordering risk is an entry that updates ``pprev`` after a failed fixup or
that modifies a VMA before the validation and security order permits it. The
concurrency risk is a lost split, merge, permission, accounting, or page
data update when four callers share one address space.

Review conditions
-----------------

Reopen this package if an entry signature, argument width, return type, state
layout, or lock contract changes.

Reopen this package if a direct entry starts selecting request validation,
growth policy, permission conversion, accounting, VMA modification,
page-protection, population, or cleanup policy instead of delegating to the
existing Rust module.

Reopen this package if C starts selecting a request outcome, fixup result, or
cleanup branch.

Reopen this package if an old adapter remains in a direct-entry object or if
a direct entry becomes a module export.

Reopen this package if Fallback or C-only stops defining both entries.

The exit condition is two direct Rust definitions, no direct-entry C wrapper
or old adapter, two documented new helpers, complete fallbacks, unchanged
unexported symbols and module ABI, and a clean focused, adjacent, diagnostic,
documentation, symbol, and production-boot matrix.
