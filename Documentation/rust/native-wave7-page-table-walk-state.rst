.. SPDX-License-Identifier: GPL-2.0

Wave 7 native page-table walk state
===================================

Scope
-----

This package closes the public page-table range-walk adapters.
``CONFIG_RUST_PAGE_TABLE_WALK_STATE`` selects direct Rust definitions after
the native address-space teardown, Maple Tree, and XArray state modules are
enabled.

Rust directly defines nine production entries:

* ``walk_page_range_mm_unsafe()``
* ``walk_page_range()``
* ``walk_kernel_page_table_range()``
* ``walk_kernel_page_table_range_lockless()``
* ``walk_page_range_debug()``
* ``walk_page_range_vma_unsafe()``
* ``walk_page_range_vma()``
* ``walk_page_vma()``
* ``walk_page_mapping()``

The single-address ``folio_walk_start()`` lifetime boundary remains in C.
It uses a folio reference, page-table mapping, and architecture-specific
entry extraction that do not form part of the range-walk state machine.

Disabling ``CONFIG_RUST_PAGE_TABLE_WALK_STATE`` restores the complete C
implementations. C-only builds disable all Rust options.

Rust ownership
--------------

``rust/kernel/page_table_walk_state.rs`` defines all nine symbols with their
original signatures. Rust owns range validation, PTE-installation validation,
MM and VMA range progression, hierarchy selection, folded-depth handling,
hole dispatch, page-table callback dispatch, actions, errors, lock-state
selection, mapping clipping, hugetlb range progression, and entry completion.

The implementation owns the complete decision about whether to allocate a
missing table, split a huge entry, visit a lower level, call a hole callback,
or stop the current range. C helpers expose the required layout and protected
operations without selecting traversal policy.

The nine entries have no export metadata. The Rust build suppresses automatic
exports for all nine, so their linkage remains unexported.

Retained C boundary
-------------------

Fifty-four helpers in
``include/linux/page-table-walk-state-rust.h`` form the complete new C
boundary. The helper prefix is ``rust_helper_page_table_walk_``. Every helper
is enabled only with ``CONFIG_RUST_PAGE_TABLE_WALK_STATE`` and provides one
layout query, predicate, assertion, mapping operation, or protected
architecture primitive.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Page-table entry layout, hierarchy, ranges, and predicates
     - C ``mm/pagewalk.c`` and architecture page-table interfaces
     - Entry layout, folded levels, address boundaries, index selection,
       present and leaf predicates, and bad-entry clearing use retained
       architecture definitions. Rust owns which level and range to visit.
     - folded-depth traversal, missing-table holes, PGD/P4D/PUD/PMD/PTE
       progression, PTE callbacks, KASAN Native, KCSAN, and disassembly.
   * - VMA, MM, mapping, and hugetlb geometry
     - C ``mm/pagewalk.c`` and retained MM structures
     - VMA bounds, page offset, MM pointer, kernel-address classification,
       hugetlb classification, and hugetlb VMA size and mask use retained
       layouts. Rust owns gap detection, mapping clipping, and hugetlb range
       progression.
     - MM, explicit-VMA, kernel, debug, and mapping entries; real hugetlb
       routing; error injection; and four-worker SMP4 access.
   * - Page-table allocation and huge-page splitting
     - C ``mm/pagewalk.c`` and architecture allocation helpers
     - Allocation and splitting require the retained page allocator, table
       ownership, VMA state, and architecture rules. Rust owns when the walk
       requests allocation or splitting and whether traversal continues.
     - missing P4D/PUD/PMD/PTE tables, PTE-install callbacks, failed allocation
       retry, splitting checks, KASAN Native, and PREEMPT_RT with lockdep.
   * - PTE lookup, mapping, locking, installation, and cache update
     - C ``mm/pagewalk.c``, mapping helpers, and architecture PTE interfaces
     - Protected PTE lookup, map and lock spans, unmap and unlock, entry
       installation, no-VMA diagnostics, and MMU-cache updates use retained
       primitives. Rust owns callback selection, range iteration, lock-state
       selection, and error propagation.
     - PTE holes and entries, replacement and post-callback behavior,
       embedded empty PTEs, invalid install requests, lockdep, KCSAN, and
       concurrent readers.
   * - MM, VMA, and mapping lock assertions
     - C ``mm/pagewalk.c`` and kernel lock interfaces
     - Lock acquisition, assertion interfaces, and the per-VMA lock scheme
       remain architecture and synchronization boundaries. Rust selects the
       required protocol from ``mm_walk_ops.walk_lock`` and owns entry order.
     - read and write walks, debug walks, explicit VMA walks, mapping walks,
       invalid lock combinations, KCSAN, and PREEMPT_RT with lockdep.
   * - Hugetlb state and protected lookup
     - C ``mm/pagewalk.c`` and retained hugetlb interfaces
     - Hugetlb state, VMA locking, page geometry, and protected entry lookup
       use retained hugetlb ownership. Rust owns aligned range progression,
       callback selection, and unlock ordering.
     - preallocated 2 MiB hugetlb mapping, empty populated slots, multiple
       ranges, install rejection, failure paths, and lockdep.
   * - Separate single-address folio lookup
     - C ``folio_walk_start()``
     - The public operation owns a folio reference and a separate protected
       lookup lifetime. It does not share the state transitions of the nine
       range-walk entries.
     - existing folio-walk tests and Production startup.
   * - Direct symbol and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all nine entries when the option is enabled. C
       retains complete fallback and C-only implementations and the 54 narrow
       helpers.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A hierarchy or range defect can skip an entry, revisit a range, report
the wrong folded depth, or iterate past a VMA or mapping boundary. A lock or
mapping defect can access a PTE without protection, unlock on an error path,
or leave a mapped PTE unreleased. An installation or allocation defect can
publish a partial PTE page, use an uninitialized value, or retry after a
visible mutation. A hugetlb defect can use an unaligned entry, visit the
wrong range, or unlock a VMA that was not locked.

Exit condition: Remove a row when Rust can own the named boundary without an
opaque projection or unguarded shared access. This package exits only when
Native and Production directly define all nine entries, the 54 helpers are
the complete new C boundary, all nine entries remain unexported, Fallback
retains the complete C implementations, C-only retains all C code, and the
focused, adjacent, diagnostic, object, symbol, ABI, disassembly,
documentation, and Production-boot checks pass.

Ordering and invariants
-----------------------

The direct entries preserve the original contracts:

1. ``walk_page_range_mm_unsafe()`` starts at the first VMA, reports every
   non-VMA gap, processes one VMA at a time, clips the final VMA at the
   requested end, and preserves error and test-walk stop behavior.
2. ``walk_page_range()`` applies the public check that ``install_pte`` is
   absent, then performs the unrestricted MM range walk.
3. ``walk_kernel_page_table_range()`` validates the retained ``init_mm``
   lock. The lockless form validates the caller's exclusive range contract
   and uses the same PGD traversal state.
4. ``walk_page_range_debug()`` verifies both MM write locks, rejects PTE
   installation, and walks from the caller-selected PGD.
5. The explicit VMA entries reject null VMAs, empty ranges, out-of-VMA
   ranges, and unsafe public PTE installation. ``walk_page_vma()`` owns the
   full VMA span while the explicit-range forms own the clipped span.
6. ``walk_page_mapping()`` validates the mapping lock and PTE-install rule,
   clips each reverse-mapped VMA to the requested page-index range, preserves
   the full VMA arguments to ``test_walk``, and advances through the retained
   reverse-map iterator.
7. PGD and P4D missing entries either allocate a lower table or report one
   hole at the folded depth. PUD and PMD missing entries either allocate or
   report a hole before invoking lower-level callbacks.
8. ``ACTION_AGAIN`` repeats the current entry without advancing the range.
   ``ACTION_CONTINUE`` skips lower levels and advances to the next range.
   A negative callback result terminates the walk after required unmapping
   and post-VMA completion.
9. Empty PTE slots use ``install_pte`` when present. Successful installation
   writes the returned entry, performs the retained warning and cache update,
   and continues with the selected callback rule. Failed installation leaves
   the PTE slot unchanged.
10. Hugetlb VMAs reject ``install_pte`` before ``pre_vma``. Their ranges step
    by the retained huge-page size, use the retained VMA read lock and
    protected lookup, and always release that lock before returning.

Entry, export, and object ownership
-----------------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production
``rust/kernel.o`` objects define all nine symbols. Their
``mm/pagewalk.o`` objects define none of the entries and retain exactly 54
``rust_helper_page_table_walk_*`` helpers.

Fallback and non-direct KASAN ``mm/pagewalk.o`` objects define all nine
complete C entries and zero package helpers. C-only ``mm/pagewalk.o`` also
defines all nine complete C implementations and zero package helpers. Their
Rust objects, when present, define no selected entry.

All nine symbols remain absent from ``vmlinux.symvers`` in every
configuration. Automatic Rust exports are suppressed for the nine direct
entries and four KUnit controls. External-module probes that reference all
nine symbols fail modpost with all nine symbols undefined in Native,
Fallback, and Production builds. This confirms that the migration does not
add a module ABI that did not exist before.

The helper audit reports 54 declarations in the header, 54 definitions in
Native C objects, 54 matching definitions in Production C objects, and zero
definitions in Fallback, KASAN, and C-only C objects. Disassembly contains
nine Native Rust bodies, nine Fallback C bodies, and nine Production Rust
bodies.

Testing
-------

``CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST`` registers the
``page-table-walk-state`` suite. It contains nine cases:

1. MM-range entry failure injection and retry, gap and hole behavior,
   invalid arguments, and public PTE-install rejection.
2. Explicit VMA entries, exact range checks, invalid VMA ranges, failure
   injection and retry, and installed-entry rejection.
3. Kernel, lockless, debug, and lock-validation entries, including the
   retained ``init_mm`` and dual-MM write-lock contracts.
4. Mapping clipping across two VMAs, failure injection and retry, premature
   stop, callback errors, an empty range, and PTE-install rejection.
5. Missing-table allocation through P4D, PUD, PMD, and PTE levels, folded
   hole depths, PTE installation failure and retry, successful replacement,
   post-callback progression, and two-page installation.
6. Cross-PUD, cross-PMD, and cross-PTE progression with missing tables and
   exact hole ranges and depths.
7. ``ACTION_AGAIN``, ``ACTION_CONTINUE``, PTE and pre-VMA errors, stop and
   error results from ``test_walk``, and post-VMA ordering.
8. A real 2 MiB hugetlb mapping with empty and populated slots, aligned
   ranges, hole routing, and PTE-install rejection.
9. Four kernel worker threads performing 16 iterations of five protected
   walks and checking per-entry entry and completion counts.

The suite injects failure at each of the nine entries and checks that the
failed call returns without invoking the walk. The next call retries through
the same entry. Each target records two entries, one completion, and one
injected failure.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass all nine cases
at SMP1 and SMP4. All runs use preallocated 2 MiB huge pages with
``default_hugepagesz=2M hugepagesz=2M hugepages=8``. The eight focused starts
report 72 passes, zero failures, and zero skips.

Native SMP4 also passes the adjacent ``mm_lifetime`` (6 cases),
``exit_mmap`` (2), ``dup_mmap`` (2), ``mmap-entry-state`` (4),
``mprotect-entry-state`` (6), ``vma-region-state`` (4), and ``vma_unmap`` (1)
suites. The seven runs report 25 passes.

Production SMP1 and SMP4, Fallback SMP4, and C-only SMP4 reach only the
expected missing-root-filesystem panic.

Validation gate
---------------

All eight final package configurations pass ``LLVM=1 W=1`` without source
warnings or errors:

* Native.
* Fallback.
* C-only.
* KASAN.
* KASAN Native.
* KCSAN.
* PREEMPT_RT with ``CONFIG_PROVE_LOCKING=y`` and ``CONFIG_LOCKDEP=y``.
* Production.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production enable
``CONFIG_RUST_PAGE_TABLE_WALK_STATE``. Fallback and KASAN disable it. C-only
disables Rust. The KUnit option is enabled only in Native, KASAN Native,
KCSAN, PREEMPT_RT, and their focused runs. ``CONFIG_KUNIT_ALL_TESTS`` is
disabled in every relevant build.

The KASAN and KASAN Native builds use
``KCFLAGS=-Wframe-larger-than=4096``. Native and Production Clippy pass.
Scoped Rustfmt, strict checkpatch, ``git diff --check``, focused Sphinx
generation, object audits, helper audits, disassembly, and external-module
probes pass.

Risks
-----

The behavior risk is an incorrect folded depth, missing or duplicate range,
wrong gap or mapping clipping, wrong action transition, lost callback error,
or failed installation that changes a PTE slot.

The concurrency risk is an unlocked PTE callback, a released mapping before
its final use, an unmatched lock assertion, an incorrect per-VMA lock choice,
or a hugetlb lock that is released on only some paths. KCSAN and PREEMPT_RT
with lockdep cover the retained synchronization contracts.

The boundary risk is a helper that selects traversal policy, a missing
architecture primitive, a direct entry that depends on a C implementation,
or a retained helper whose Native and Production bodies differ.

The ABI risk is a changed signature, a Rust export added, missing fallback C
bodies, or a direct C body left in Native or Production objects.

Review conditions
-----------------

Reopen this package if the signature, linkage, return contract, or export
class of any selected entry changes.

Reopen this package if Native or Production again defines a selected entry in
C, or if the Rust module stops defining one of the nine entries.

Reopen this package if Fallback or C-only stops defining all nine complete C
implementations, or if either configuration starts defining the 54 helpers.

Reopen this package if a helper starts choosing walk policy, the helper count
or prefix changes, or ``folio_walk_start()`` starts participating in the
range-walk state machine.
