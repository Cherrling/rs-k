.. SPDX-License-Identifier: GPL-2.0

Wave 6 stage G checkpoint
=========================

Scope
-----

Stage G moves page admission, buddy selection, pageblock migration type,
per-CPU allocation, vmalloc free space, and memory-hotplug section state into
native Rust.

The stage contains six mandatory production packages. Each package defines
its selected production entries directly in Rust and retains a complete C
fallback and a C-only configuration.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - G1
     - ``zone-watermark-state``
     - ``eae95fb79ff9``
   * - G2
     - ``buddy-block-selection-state``
     - ``23c7266b735b``
   * - G3
     - ``pageblock-migratetype-state``
     - ``04605e48d911``, ``c71254438a30``
   * - G4
     - ``percpu-allocator-state``
     - ``28f8365c8f84``
   * - G5
     - ``vmalloc-space-state``
     - ``794054e06e33``
   * - G6
     - ``memory-hotplug-section-state``
     - ``0c524baad4db``

Rust now owns these production decisions:

* Watermark admission, low-memory reserves, suitable-order selection, and
  the order-zero fast path.
* Buddy order search, page detach, fallback-list admission, pageblock claim
  eligibility, and fallback migration-type selection.
* Pageblock bitmap geometry selection, migration-type normalization,
  isolation guards, masked updates, and initialization placement.
* Per-CPU refill policy, page-list entry, batch handling, high-watermark
  decay, and bounded drain.
* Vmalloc fit classification, lowest-address placement, allocation
  rollback, busy removal, immediate free-space merge, and lazy release.
* Sparse-section online and offline publication, present-page accounting,
  ZONE_DEVICE taint, pageblock isolation, rollback, and page scanning.

C retains page, zone, free-area, pageblock, per-CPU, vmap-tree, sparse
section, memory-group, and page-isolation layouts. C also retains page-list
detach and expansion, locks, atomics, bitmap and tree primitives, allocator
caches, tracing, architecture memory boundaries, and every fallback body.

Integrated runtime gate
-----------------------

The final Native image ran all six Stage G suites at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1
     - SMP4
   * - ``zone_watermark_state``
     - 8 pass, 1 skip
     - 9 pass
   * - ``buddy_block_selection_state``
     - 8 pass, 1 skip
     - 9 pass
   * - ``pageblock_migratetype_state``
     - 5 pass, 1 skip
     - 6 pass
   * - ``percpu_allocator_state``
     - 4 pass, 1 skip
     - 5 pass
   * - ``vmalloc_space_state``
     - 7 pass, 1 skip
     - 8 pass
   * - ``memory_hotplug_section_state``
     - 7 pass, 1 skip
     - 8 pass
   * - Total
     - 39 pass, 6 skip
     - 45 pass

The same image ran the adjacent allocator suites:

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1
     - SMP4
   * - ``page_alloc_free``
     - 14 pass
     - 14 pass
   * - ``buddy_zone_allocator_state``
     - 8 pass, 1 skip
     - 9 pass
   * - ``pcp_page_lifecycle``
     - 5 pass
     - 5 pass
   * - ``folio_migration``
     - 7 pass
     - 7 pass
   * - ``vmalloc_area_lifecycle``
     - 12 pass
     - 12 pass
   * - Total
     - 46 pass, 1 skip
     - 47 pass

The 22 Native boots selected 184 cases. The gate passed 177 cases and skipped
seven expected SMP1 concurrency cases. No case failed.

Diagnostic matrix
-----------------

Every configuration ran the six Stage G suites at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 39 pass, 6 skip
     - 45 pass
   * - Native with CMA
     - 39 pass, 6 skip
     - 45 pass
   * - Fallback
     - 20 pass, 6 skip
     - 26 pass
   * - C-only
     - 20 pass, 6 skip
     - 26 pass
   * - KASAN
     - 39 pass, 6 skip
     - 45 pass
   * - KCSAN
     - 39 pass, 6 skip
     - 45 pass
   * - PREEMPT_RT with lockdep
     - 39 pass, 6 skip
     - 45 pass

The Stage G configuration matrix used 84 boots. It passed 512 cases, skipped
42 expected SMP1 concurrency cases, and reported no failure. Fallback and
C-only expose fewer Native-only state and failure-injection cases.

The complete gate used 94 test boots, including the adjacent Native suites.
It selected 648 cases, passed 605, skipped 43 expected concurrency cases, and
reported no failure.

The logs contain no KASAN report, KCSAN report, lock dependency complaint,
suspicious RCU use, ``BUG``, Oops, RCU stall, or unexpected panic. KCSAN
reported its normal non-strict mode and passed its 3/3 self-test. RT enabled
RCU lockdep checking and the lock dependency validator.

All Native, Native CMA, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT, and
Production images passed ``LLVM=1 W=1`` builds after the gate correction.
Every final build log has no compiler warning and no modpost section
mismatch.

Production and section placement
--------------------------------

Production SMP1 and SMP4 reached the expected missing-root-filesystem panic
with KUnit disabled. The Production image contains no Stage G KUnit selector,
Rust test-control symbol, or suite-name string.

The gate found and corrected one section-placement defect in
``init_pageblock_migratetype()``. Commit ``c71254438a30`` matches the C
``__meminit`` rule:

* With ``CONFIG_MEMORY_HOTPLUG=y``, the Rust function is in the resident
  ``.text`` section.
* With ``CONFIG_MEMORY_HOTPLUG=n``, the Rust function is in
  ``.init.text``.

The hotplug-enabled Native and Production images previously reported a
section mismatch from ``memmap_init_range()``. The corrected builds report no
mismatch. A separate ``CONFIG_MEMORY_HOTPLUG=n`` Rust build placed the symbol
in ``.init.text`` as intended.

Cross-package invariants
------------------------

The integrated matrix checks these Stage G contracts:

* Watermark reserves and suitable orders preserve admission order and the
  order-zero fast-path clamp.
* Buddy selection returns the smallest available block and follows the
  original fallback-list order.
* Pageblock isolation guards, mobility normalization, and masked updates
  preserve pageblock state.
* Per-CPU refill and drain preserve lock scope, batch bounds, accounting
  order, and high-watermark decay.
* Vmalloc search and free operations preserve tree augmentation, merge order,
  lazy thresholds, and drain scheduling.
* Memory-hotplug publication preserves section-map bits, accounting order,
  pageblock rollback, hugetlb wait, and trace timing.
* Fallback and C-only builds retain the complete historical behavior.

Static and ABI gate
-------------------

Native, Native CMA, KASAN, KCSAN, PREEMPT_RT, and Production
``rust/kernel.o`` objects each define all 31 selected Stage G production
entries. Fallback and C-only retain the C implementations, including the
entries that the compiler inlines.

No Stage G production entry and no Stage G helper entered ``Module.symvers``
in any of the eight configuration classes. No new external module ABI exists
for these entries or helpers. The unexported test controls are present only
in test builds.

Disassembly shows direct Rust bodies and direct helper relocations for
watermark admission, buddy selection, pageblock bitmap access, per-CPU
refill, vmalloc search, section publication, isolation rollback, and page
scanning. No selected entry forwards to a same-named C implementation.

The changed Rust file passes rustfmt and Clippy. Rustdoc and the Rust Sphinx
subset pass. The Sphinx subset retains two existing cross-reference warnings
in ``rust/index.rst`` and ``rust/quick-start.rst``. The gate correction
passes strict checkpatch and ``git diff --check``.

Gate decision
-------------

Stage G passes. All six packages are complete. The corrected final matrix
passed 605 of 648 selected cases and skipped 43 expected SMP1 concurrency
cases. No Stage G package remains pending.

Wave 6 progress is now six completed mandatory packages and one completed
stage gate. Stage H may start with ``slab-sheaf-state``.
