.. SPDX-License-Identifier: GPL-2.0

Wave 7 native page-table map state
==================================

Scope
-----

This package closes the public page-table mapping adapters.
``CONFIG_RUST_PAGE_TABLE_MAP_STATE`` selects direct Rust definitions after the
native address-space teardown, Maple Tree, XArray, and page-table walk state
modules are enabled.

Rust directly defines fourteen production entries:

* ``map_kernel_pages_prepare()``
* ``map_kernel_pages_complete()``
* ``vm_insert_page()``
* ``vm_insert_pages()``
* ``vm_map_pages()``
* ``vm_map_pages_zero()``
* ``vmf_insert_pfn_prot()``
* ``vmf_insert_pfn()``
* ``vmf_insert_page_mkwrite()``
* ``vmf_insert_mixed()``
* ``vmf_insert_mixed_mkwrite()``
* ``remap_pfn_range_prepare()``
* ``remap_pfn_range_complete()``
* ``remap_pfn_range()``

The common ``get_locked_pte()`` lookup and the
``pfnmap_track_ctx_release()`` callback remain C primitives for callers
outside this package. They are not selected production entries.

Disabling ``CONFIG_RUST_PAGE_TABLE_MAP_STATE`` restores the complete C
implementations. C-only builds disable all Rust options.

Rust ownership
--------------

``rust/kernel/page_table_map_state.rs`` defines all fourteen symbols with
their original signatures. Rust owns parameter, VMA, descriptor, and range
validation; VMA flags, page offset, and mixed-map transitions; page
validation; batch progression and partial-failure accounting; page, PFN,
mixed, and zero-page policy; PFN tracking context allocation, installation,
and failed-path release; PTE-level progression and loops; reference,
reverse-map, MM counter, and PTE installation order; partial remap rollback;
and TLB, cache, and MMU update call order.

The implementation owns the decision to advance a batch, choose page or PFN
insertion, retry or reject an existing entry, map a full or partial range,
allocate or release tracking state, continue a hierarchy walk, and roll back
a failed range. C helpers expose retained layout and protected operations
without selecting those transitions.

Eleven entries preserve their existing exports:

* ``vmf_insert_page_mkwrite()`` remains GPL-only.
* ``map_kernel_pages_prepare()``, ``map_kernel_pages_complete()``,
  ``vm_insert_page()``, ``vm_insert_pages()``, ``vm_map_pages()``,
  ``vm_map_pages_zero()``, ``vmf_insert_pfn_prot()``, ``vmf_insert_pfn()``,
  ``vmf_insert_mixed()``, and ``remap_pfn_range()`` remain normal exports.

``vmf_insert_mixed_mkwrite()``, ``remap_pfn_range_prepare()``, and
``remap_pfn_range_complete()`` remain unexported. The Rust build suppresses
automatic exports for all fourteen symbols, and the eleven existing
``EXPORT_SYMBOL*`` declarations remain in the common C path.

Retained C boundary
-------------------

Ninety-four helpers in ``include/linux/page-table-map-state-rust.h`` form the
complete new C boundary. The helper prefix is
``rust_helper_page_table_map_``. Every helper is enabled only with
``CONFIG_RUST_PAGE_TABLE_MAP_STATE`` and provides one layout query,
predicate, assertion, protected operation, or architecture primitive.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - VMA, fault, descriptor, flag, offset, and range layout
     - C ``mm/memory.c`` and retained MM structures
     - Bounds, MM ownership, page counts, page offsets, protection, flags,
       ranges, fault address, and action-union extraction use retained
       layouts. Rust owns validation order and transitions.
     - descriptor preparation and completion, VMA map helpers, COW offsets,
       invalid ranges, and external-module ABI probes.
   * - Page and folio validation, references, reverse mapping, and counters
     - C ``mm/memory.c``, page and folio interfaces, and retained MM counters
     - Reference checks and acquisition, page type, anonymous classification,
       data-cache flush, file reverse mapping, and MM counters use retained
       ownership. Rust owns when each operation occurs and how errors return.
     - single and batched page insertion, zero-page rules, injected failures,
       KASAN Native, KCSAN, and four-worker SMP4 insertion.
   * - Page-table topology, allocation, PTE lookup, mapping, and locking
     - C ``mm/memory.c`` and architecture page-table interfaces
     - PGD, P4D, PUD, PMD, and PTE lookup, allocation, address boundaries,
       lock acquisition, map and unmap, and huge-PMD assertions use retained
       architecture primitives. Rust owns hierarchy and retry progression.
     - missing-table allocation, range loops, existing and empty PTEs,
       failure paths, lockdep, KCSAN, and disassembly.
   * - PTE construction, access, write, and cache updates
     - C ``mm/memory.c`` and architecture PTE interfaces
     - Page and PFN PTE construction, special, young, dirty, write, access
       flag updates, cache-mode bits, and MMU-cache updates use retained
       architecture rules. Rust owns the selected sequence and conditions.
     - page and PFN insertion, mkwrite, zero mappings, mixed mappings,
       repeated inserts, concurrent workers, and disassembly.
   * - PFN validity, permissions, cache modes, and tracking
     - C ``mm/memory.c``, architecture cache interfaces, and PAT operations
     - PFN validity, zero-page identity, permission checks, per-page and range
       cache-mode setup, reservation and release, and context-reference release
       use retained hardware and allocator state. Rust owns policy order,
       context lifetime, and failure cleanup.
     - PFN and mixed insertion, full and partial remaps, cache-mode setup,
       full-range tracking, failed allocation and mapping, and retry.
   * - Remap traversal, lazy MMU mode, range rollback, and cache/TLB primitives
     - C ``mm/memory.c``, architecture interfaces, and retained MM teardown
       code
     - Lazy-MMU mode, data-cache range flush, range reclamation, and
       architecture update primitives use retained synchronization and TLB
       ownership. Rust owns range progression, failure detection, and rollback
       order.
     - two-page and cross-table remaps, partial failure injection, partial
       VMA mapping, full-range rollback, lazy mode, and KASAN Native.
   * - Shared page-table lookup and tracking release
     - C ``get_locked_pte()`` and ``pfnmap_track_ctx_release()``
     - External MM and text-patching callers require the existing
       ``get_locked_pte()`` symbol. VMA release code requires the tracking
       callback ABI. Neither operation belongs to the fourteen selected
       transitions.
     - Production and Fallback builds, core startup, object audits, and
       external-module ABI probes.
   * - Direct symbol and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all fourteen selected entries. C retains
       complete fallback and C-only implementations and the 94 narrow helpers.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A range or batch defect can map outside the VMA, omit pages, report the
wrong remaining count, or publish a partial mapping without the correct
accounting. A page-table or lock defect can access a PTE without protection,
break on a retry, or leave an entry unreleased. A PFN or cache-mode defect can
accept an invalid mapping, change permissions after the required check, leak
a tracking context, or untrack a live range. A rollback or cache-order defect
can leave stale entries or discard mappings during a failed remap.

Exit condition: Remove a row when Rust can own the named boundary without an
opaque projection or unguarded shared access. This package exits only when
Native and Production directly define all fourteen entries, the 94 helpers
are the complete new C boundary, the original eleven exports and three
unexported classes remain unchanged, Fallback and C-only retain complete
implementations, and all focused, adjacent, diagnostic, object, symbol, ABI,
disassembly, documentation, and Production-boot gates pass.

Ordering and invariants
-----------------------

The direct entries preserve the original contracts:

1. Page-array preparation marks a VMA as mixed before checking the requested
   page range. Completion validates each page under the PTE lock and maps
   complete batches of up to eight pages.
2. ``vm_insert_pages()`` validates the whole range before changing flags.
   A partial failure commits earlier pages and reports only the pages not
   mapped in the caller-supplied count.
3. ``vm_insert_page()`` validates range and mixed-map transition before page
   validation. An occupied PTE returns ``-EBUSY`` for a read insertion unless
   a writeback request selects the matching-PFN update path.
4. A write insertion can update an existing PTE only when the PFN matches.
   A mismatching zero PTE returns without replacing it. A new nonzero page
   acquires its reference, updates the file counter and reverse map, and then
   installs the PTE.
5. ``vmf_insert_pfn()`` and ``vmf_insert_pfn_prot()`` share the exclusive
   PFNMAP or mixed-map checks, COW check, valid-PFN check for mixed mappings,
   range check, permission check, cache-mode update, and PFN insertion.
6. Mixed and zero-page insertion selects the zero-page policy before range
   and permission checks. Non-special-PTE architectures acquire a page
   reference; special-PTE architectures install a special PFN entry.
7. PFN remap preparation validates the range, enforces full-VMA COW remaps,
   installs the required page offset, and adds the remap flags. A public
   remap uses the same transition and also derives the aligned full range
   that the mapper checks.
8. A full-VMA PFN range reserves tracking before mapping and installs the
   context only after success. A failed final insertion releases the context
   and untracks the range. A partial-VMA range checks a single cache mode.
9. Every failed PFN range mapping calls range reclamation before returning.
   Page-table traversal walks PGD, P4D, PUD, PMD, and PTE boundaries while
   preserving page-frame progression, lazy-MMU pairing, and PTE unlock order.

Entry, export, and object ownership
-----------------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production
``rust/kernel.o`` objects define all fourteen symbols. Their ``mm/memory.o``
objects define none of the entries and retain exactly 94
``rust_helper_page_table_map_*`` helpers.

Fallback and non-direct KASAN ``mm/memory.o`` objects define all fourteen
complete C entries and zero package helpers. C-only ``mm/memory.o`` also
defines all fourteen complete C implementations and zero package helpers.
Their Rust objects, when present, define no selected entry.

Every configuration keeps the existing eleven exported symbols with one
GPL-only entry and ten normal entries. The three originally unexported
symbols remain absent from ``vmlinux.symvers``. External-module probes that
reference all fourteen entries resolve the eleven exported symbols and report
only ``vmf_insert_mixed_mkwrite``, ``remap_pfn_range_prepare``, and
``remap_pfn_range_complete`` as undefined in Native, Fallback, and Production
builds.

The helper audit reports 94 declarations in the header, 94 matching
definitions in Native C objects, 94 matching definitions in Production C
objects, and zero definitions in Fallback, KASAN, and C-only C objects.
Disassembly contains fourteen Native Rust bodies, fourteen Fallback C bodies,
and fourteen Production Rust bodies.

Testing
-------

``CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST`` registers the
``page-table-map-state`` suite. It contains seven cases:

1. Kernel page-array preparation and completion, invalid actions, injected
   failure and retry, successful PTE installation, and a partial failure that
   keeps the earlier page.
2. Single-page, batched-page, and page-mkwrite insertion, occupied and
   out-of-range PTEs, injected failure and retry, dirty and writable PTE
   checks, and remaining-count accounting.
3. Page-offset checks for ``vm_map_pages()`` and ``vm_map_pages_zero()``,
   invalid object bounds, injected failure and retry, and two-page mapping.
4. Explicit and implicit PFN insertion, range rejection, injected failure and
   retry, mixed and mixed-mkwrite insertion, zero-page policy, and special PTE
   verification.
5. Remap preparation and completion, COW offset selection, invalid actions,
   full and partial VMA ranges, tracking-context installation, a two-page
   injected failure, reclamation rollback, and successful retry.
6. Public shared and COW PFN remaps, VMA and page-offset transitions, and
   rejection of an invalid partial COW range.
7. Four kernel worker threads performing 16 iterations of PFN insertion and
   mixed-mkwrite insertion while checking PTE ownership and per-entry entry
   and completion counts.

The suite injects failure at each of the fourteen entries and checks that the
failed call returns without performing the transition. The next call retries
through the same entry. Each target records two entries, one completion, and
one injected failure.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass all seven cases
at SMP1 and SMP4. The eight focused starts report 56 passes, zero failures,
zero skips, and no BUG, WARNING, data-race, KASAN, KCSAN, or lockdep report.

Native SMP4 also passes the adjacent ``mm_lifetime`` (6 cases),
``exit_mmap`` (2), ``dup_mmap`` (2), ``mmap-entry-state`` (4),
``mprotect-entry-state`` (6), ``vma-region-state`` (4), and ``vma_unmap`` (1)
suites. The seven runs report 25 passes.

Production SMP1 and SMP4, Fallback SMP4, and C-only SMP4 reach only the
expected missing-root-filesystem panic.

Validation gate
---------------

All eight final package configurations pass ``LLVM=1 W=1`` without Rust or
changed-package warnings:

* Native.
* Fallback.
* C-only.
* KASAN.
* KASAN Native.
* KCSAN.
* PREEMPT_RT with ``CONFIG_PROVE_LOCKING=y`` and ``CONFIG_LOCKDEP=y``.
* Production.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production enable
``CONFIG_RUST_PAGE_TABLE_MAP_STATE``. Fallback and KASAN disable it. C-only
disables Rust. The KUnit option is enabled only in Native, KASAN Native,
KCSAN, PREEMPT_RT, and their focused runs. ``CONFIG_KUNIT_ALL_TESTS`` is
disabled in every relevant build.

The KASAN and KASAN Native builds use
``KCFLAGS=-Wframe-larger-than=4096``. Native and Production Clippy pass.
Scoped formatting, Rustfmt, Rustdoc, focused Sphinx generation, strict
checkpatch, ``git diff --check``, object and helper audits, disassembly,
export checks, and external-module probes pass. Checkpatch reports only its
conditional-export placement and preserved ``BUG_ON()`` patterns as reviewed
false positives.

Risks
-----

The behavior risk is an incorrect range, batch boundary, remaining-page
count, existing-PTE treatment, COW page offset, mixed-map decision, or
partial-failure rollback.

The ownership risk is a missing page reference, incorrect reverse-map or MM
counter order, a leaked or premature tracking context, or mismatch between
tracked PFNs and installed PTEs.

The synchronization risk is an unlocked PTE, missing page-table allocation
lock, unmatched lazy-MMU mode, wrong lock release order, or stale TLB or cache
state. KASAN Native, KCSAN, and PREEMPT_RT with lockdep cover these retained
contracts.

The boundary risk is a helper that selects insertion or remap policy, a
missing architecture primitive, a direct entry that depends on a C
implementation, or a retained helper whose Native and Production bodies
differ.

The ABI risk is a changed signature, an added or removed Rust export, changed
GPL ownership, missing fallback C bodies, or a direct C body left in Native
or Production objects.

Review conditions
-----------------

Reopen this package if the signature, linkage, return contract, or export
class of any selected entry changes.

Reopen this package if Native or Production again defines a selected entry in
C, or if the Rust module stops defining one of the fourteen entries.

Reopen this package if Fallback or C-only stops defining all fourteen complete
C implementations, or if either configuration starts defining the 94 helpers.

Reopen this package if a helper starts choosing batch, page, PFN, mixed-map,
remap, tracking, rollback, or cache-mode policy; if the helper count or prefix
changes; or if ``get_locked_pte()`` or ``pfnmap_track_ctx_release()`` changes
ownership.
