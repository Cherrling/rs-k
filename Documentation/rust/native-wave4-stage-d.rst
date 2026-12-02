.. SPDX-License-Identifier: GPL-2.0

Wave 4 stage D checkpoint
=========================

Scope
-----

Stage D moves memory fault, reverse-map, reclaim, and migration state into
Rust. It covers reverse-map mapping and unmapping, anonymous and file faults,
swap faults, copy-on-write, reclaim isolation, and folio migration.

The baseline is ``78251788d7f4c820c9851c7785591f2267d7f007``. Each package
defines its production entries in Rust. Each package keeps complete C
fallback and C-only implementations.

The roadmap has 42 mandatory packages, with seven packages in each stage. The
Stage D package list is complete.

Package record
--------------

================  ==========================  ==========================================
Order             Package                     Commit
================  ==========================  ==========================================
D22               ``rmap-map-unmap``          ``315fec05b927``
D23               ``anon-page-fault``         ``2f2b3a940e94``
D24               ``file-page-fault``         ``f2563fbb0109``
D25               ``swap-page-fault``         ``51f07bfb4b1b``
D26               ``write-protect-fault``     ``68c0716013d7``
D27               ``reclaim-folio-scan``      ``458e0b28c41d``
D28               ``folio-migration``         ``18026442c94e``
================  ==========================  ==========================================

Rust now owns these production decisions:

* Reverse-map PTE insertion and removal, mapcount transitions, exclusive-page
  state, partial large-folio handling, and failure unwind.
* Anonymous fault preparation, zero-page selection, PTE revalidation,
  publication order, stable-address checks, and accounting.
* File fault dispatch, shared and private handling, fault-around, PTE
  completion, large-folio completion, and accounting.
* Swap-entry validation, cache and swapin policy, exclusive writes, COW,
  large-folio swapin, revalidation, and reference release.
* Write-protect reuse, unshare, COW, userfaultfd delivery, callback order,
  page publication, reverse-map state, and accounting.
* Reclaim scan budgets, zone eligibility, LRU isolation, mapping and
  reference checks, skip-list repair, and scan counters.
* Folio migration retry, batching, lock and writeback policy, unmap and move
  order, ``anon_vma`` lifetime, migration-info encoding, and rollback.

C retains page, folio, VMA, address-space, swap, LRU, page-table, and callback
layouts. C also retains page-table and TLB operations, reverse-map and
migration-PTE transactions, folio and anon-vma primitives, allocation and
filesystem callbacks, swap-cache and swap-device access, userfaultfd and
write-protect callbacks, writeback waits, hugetlb serialization, vmstat and
trace delivery, diagnostics, and complete fallback definitions.

Integrated runtime gate
-----------------------

The final native image ran each Stage D suite group at SMP1 and SMP4. The
other configurations ran the same group matrix with their compiled behavior
cases.

====================  ==========  ==========  ==========  ==========  ==========
Suite                 Native      Fallback    C-only      KASAN       Lockdep
====================  ==========  ==========  ==========  ==========  ==========
``rmap_map_unmap``    7 / 0       5 / 0       5 / 0       6 / 0       6 / 0
``anon_page_fault``   6 / 0       4 / 0       4 / 0       6 / 0       6 / 0
``file_page_fault``   7 / 0       5 / 1       5 / 1       6 / 1       6 / 1
``swap_page_fault``   12 / 1      2 / 11      2 / 11      12 / 1      12 / 1
``write_protect``     9 / 0       7 / 0       7 / 0       9 / 0       9 / 0
``reclaim_folio``     6 / 0       5 / 0       5 / 0       6 / 0       6 / 0
``folio_migration``   7 / 0       4 / 0       4 / 0       7 / 0       7 / 0
====================  ==========  ==========  ==========  ==========  ==========

Cells show passed and skipped cases. Skips come from compiled-out PMD or
hardware-poison paths and from behavior cases that need native failure
injection state.

.. list-table:: Stage D final matrix
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust entries, shmem THP
     - 54 pass, 1 skip
     - 54 pass, 1 skip
   * - C fallback
     - ``CONFIG_RUST=y``, C entries
     - 32 pass, 12 skip
     - 32 pass, 12 skip
   * - C-only
     - ``CONFIG_RUST=n``
     - 32 pass, 12 skip
     - 32 pass, 12 skip
   * - KASAN
     - Rust entries, generic KASAN
     - 52 pass, 2 skip
     - 52 pass, 2 skip
   * - Lockdep
     - Rust entries, RT, ``PROVE_LOCKING``
     - 52 pass, 2 skip
     - 52 pass, 2 skip

The ten final boots reported 502 cases. Of these, 444 passed, 58 skipped by
configuration, and none failed. The KASAN runs produced no KASAN report. The
PREEMPT_RT lockdep runs produced no dependency warning.

Integration fix
---------------

The wider Stage D filter exposed a stale readahead test expectation. D24
enables shmem THP, so a large-folio mapping keeps readahead order 2 after an
asynchronous advance. The test still required order 0.

Commit ``7c0ac435e03f`` derives the expected order from
``mapping_max_folio_order()``. The isolated ``filemap_readahead`` suite then
passed 8 of 8 cases in Native, Fallback, C-only, KASAN, and PREEMPT_RT at
SMP1 and SMP4.

Production gate
---------------

Each package production configuration disables its focused KUnit tests. The
Native, Fallback, and C-only production images start at SMP1 and SMP4 with
``kunit.enable=0``. Every boot reaches the expected missing-root-filesystem
panic.

Symbol and ABI audit
--------------------

Native ``rust/kernel.o`` defines each Stage D production entry once. The
corresponding native C objects contain undefined references and primitive
helpers but no duplicate production definitions. Fallback and C-only objects
retain the complete C definitions.

No ``rust_helper_*`` Stage D helper and no Rust Stage D test entry is
exported. Historical exports and their GPL or ordinary classes remain
unchanged. The folio migration entry remains unexported. Its three focused
test entry points are GPL-only and KUnit-gated.

Call-site and object inspection shows direct Rust definitions. No C wrapper,
C tail-call adapter, or skipped fault, reclaim, or migration path is present.

Cross-package invariants
------------------------

The integrated matrix checks these Stage D contracts:

* A PTE becomes visible only after page identity, reverse-map, LRU, and
  accounting state are valid.
* Anonymous and file fault failures release page-table locks, folio
  references, and temporary allocations in their established order.
* Swap exclusivity and COW decisions preserve private data and the original
  swap entry on failure.
* Write-protect and userfaultfd callbacks run before PTE replacement or
  deferred TLB update.
* Reclaim isolation removes and restores a folio with its LRU and zone state
  coherent.
* Folio migration never publishes a destination while a source PTE,
  migration entry, ``anon_vma`` reference, or rollback state is unresolved.
* Complete C fallback and C-only builds retain the historical behavior.

Static gate
-----------

Targeted Rustfmt, changed-hunk clang-format, strict checkpatch, Native and
Production Clippy, Rustdoc, targeted ``W=1`` builds, full Sphinx HTML
generation, and ``git diff --check`` pass. Strict checkpatch reports 0 errors,
0 warnings, and 0 checks for the final package and integration-fix changes.

Gate decision
-------------

Stage D passes. All seven packages are complete. All Stage D suites pass at
SMP1 and SMP4 for Native, fallback, C-only, KASAN, and PREEMPT_RT lockdep
configurations. No Stage D package remains pending in the roadmap.

Stage E may start with ``namei-create``. Stage E must preserve the page-table,
reverse-map, fault, reclaim, and migration contracts recorded here.
