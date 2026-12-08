.. SPDX-License-Identifier: GPL-2.0

Wave 6 stage H checkpoint
=========================

Scope
-----

Stage H moves slab sheaf, slab cache shrink, memory-cgroup object charge,
memory-cgroup LRU, swap slot, and CMA area state into native Rust.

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
   * - H1
     - ``slab-sheaf-state``
     - ``63e22fafbbc8``
   * - H2
     - ``slab-cache-shrink-state``
     - ``5a1c4f2b9734``
   * - H3
     - ``memcg-obj-charge-state``
     - ``d13fc640b072``
   * - H4
     - ``memcg-lru-state``
     - ``7d69635ab59f``
   * - H5
     - ``swap-slot-state``
     - ``a1e2e25ea395``
   * - H6
     - ``cma-area-state``
     - ``cded7aba0bcc``

Rust ownership
--------------

Rust owns these production decisions:

* Slab sheaf exchange, detach, refill, allocation, and barn replacement.
* Cache shrink scanning, discard, shutdown, release, and empty checks.
* Object charge, uncharge, stock, drain, flush, and accounting transitions.
* LRU state reads, updates, reparent, generation, and release transitions.
* Swap usage, range, cluster, allocation, reuse, and release transitions.
* CMA slot creation, validation, activation, reservation, allocation, and
  release state.

C retains shared slab, memory-cgroup, swap, and CMA layouts. C also retains
locks, reference counts, lists, bitmaps, allocator operations, page and
pageblock operations, RCU, callbacks, tracing, accounting primitives,
hardware boundaries, and every fallback body.

Integrated runtime gate
-----------------------

The final Native image ran the five debugfs-triggerable Stage H suites at
SMP1 and SMP4. CMA uses an init-section suite. It ran in separate SMP1 and
SMP4 boots with ``kunit.filter_glob=cma_area_state``.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1
     - SMP4
   * - ``slab_sheaf_state``
     - 6 pass, 1 skip
     - 7 pass
   * - ``slab_cache_shrink_state``
     - 6 pass, 1 skip
     - 7 pass
   * - ``memcg_obj_charge_state``
     - 5 pass, 1 skip
     - 6 pass
   * - ``memcg_lru_state``
     - 5 pass, 1 skip
     - 6 pass
   * - ``swap_slot_state``
     - 4 pass, 1 skip
     - 5 pass
   * - ``cma_area_state``
     - 8 pass, 1 skip
     - 9 pass
   * - Total
     - 34 pass, 6 skip
     - 40 pass

The Native ``MEMCG_V1`` and ``LRU_GEN`` configuration extends
``memcg_lru_state`` to eight cases. It passed seven cases with one skip at
SMP1 and all eight cases at SMP4. The full Stage H total is 36 pass with six
skips at SMP1 and 42 pass at SMP4.

The same Native image ran ten adjacent suites:

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1
     - SMP4
   * - ``slab_object_alloc``
     - 8 pass
     - 8 pass
   * - ``slab_object_free``
     - 7 pass
     - 7 pass
   * - ``slab_object_layout_state``
     - 9 pass, 1 skip
     - 10 pass
   * - ``slab_cache_lifecycle``
     - 10 pass
     - 10 pass
   * - ``slub_test``
     - 8 pass, 4 skip
     - 8 pass, 4 skip
   * - ``swap_page_fault``
     - 12 pass, 1 skip
     - 12 pass, 1 skip
   * - ``page_alloc_free``
     - 14 pass
     - 14 pass
   * - ``buddy_zone_allocator_state``
     - 8 pass, 1 skip
     - 9 pass
   * - ``folio_migration``
     - 7 pass
     - 7 pass
   * - ``vmalloc_area_lifecycle``
     - 12 pass
     - 12 pass
   * - Total
     - 95 pass, 7 skip
     - 97 pass, 5 skip

Diagnostic matrix
-----------------

Every configuration ran the complete Stage H set at SMP1 and SMP4. CMA ran
in a separate boot because its suite is registered in the init section.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 34 pass, 6 skip
     - 40 pass
   * - Native with ``MEMCG_V1`` and ``LRU_GEN``
     - 36 pass, 6 skip
     - 42 pass
   * - Fallback
     - 22 pass, 6 skip
     - 28 pass
   * - C-only
     - 22 pass, 6 skip
     - 28 pass
   * - KASAN
     - 34 pass, 6 skip
     - 40 pass
   * - KCSAN
     - 34 pass, 6 skip
     - 40 pass
   * - PREEMPT_RT with lockdep
     - 34 pass, 6 skip
     - 40 pass

The matrix used 28 KUnit boots. It selected 516 Stage H cases, passed 474,
skipped 42 expected SMP1 concurrency cases, and reported no failure.

The Native adjacency set selected 204 cases, passed 192, and skipped 12.
The Native Stage H and adjacency runs together selected 720 cases, passed
666, and skipped 54.

Fallback and C-only expose fewer Native-only state and failure-injection
cases. KASAN, KCSAN, and PREEMPT_RT preserve the Native case set.

KASAN reported no diagnostic. KCSAN reported no diagnostic and passed its
3/3 self test. The KCSAN boots used ``nohz=off`` to avoid an existing
scheduler race outside these packages. PREEMPT_RT enabled RCU lockdep
checking and the lock dependency validator. It reported no lock or RCU
diagnostic.

CMA init-section handling
-------------------------

``cma_area_state`` uses ``kunit_test_init_section_suite()``. The suite runs
during initialization. It is absent from the debugfs suite list.

The gate therefore boots the integrated five-suite initramfs and boots CMA
separately. Both paths use the same kernel image. This split prevents a
missing debugfs entry from hiding CMA cases.

Production and section placement
--------------------------------

Production SMP1 and SMP4 reached the expected missing-root-filesystem panic
with no initramfs. The Production image has no Stage H suite registration,
test-control symbol, or Stage H KUnit option. Its production Rust module
name remains visible as source metadata.

The Production image retains unrelated repository KUnit tests. An existing
``rust_spinlock_irq_condvar`` RT self test warns and passes before the
expected root-filesystem panic. No Stage H test runs in Production.

RT and Production builds report no module section mismatch. The selected
init, resident, and hardware-boundary functions retain their C section
rules.

Cross-package corrections
-------------------------

The integrated build found two test-only defects. Commit
``53c70ee8b653`` corrects both defects.

The slab sheaf tests used four stack arrays that exceed the 2 KiB frame
limit when all KUnit options are enabled. The tests now allocate those
arrays with ``kunit_kcalloc()``. Production code is unchanged.

The adjacent swap fault test lacked the ``leafops`` declaration in the
combined configuration. The test now includes ``<linux/leafops.h>``.

Commit ``054e21751558`` normalizes seven multiline helper declarations and
several swap-slot test reads. The changes do not alter test results.

Static and ABI gate
-------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Production entries, core/full
     - Helpers, core/full
   * - ``slab-sheaf-state``
     - 11/11
     - 40/40
   * - ``slab-cache-shrink-state``
     - 5/5
     - 35/35
   * - ``memcg-obj-charge-state``
     - 8/8
     - 30/30
   * - ``memcg-lru-state``
     - 7/10
     - 32/50
   * - ``swap-slot-state``
     - 10/10
     - 57/57
   * - ``cma-area-state``
     - 15/15
     - 68/68
   * - Total
     - 56/59
     - 262/280

The core configuration defines 56 selected production entries in
``rust/kernel.o``. The full ``MEMCG_V1`` and ``LRU_GEN`` configuration
defines all 59 entries. The selected C objects define none of these entries
in Rust-enabled configurations.

C retains 262 helpers in the core configuration and 280 in the full
configuration. Each helper contains one layout, lock, list, bitmap,
allocator, page, hardware, trace, or accounting operation.

Fallback and C-only retain the original C control flow. The full static
audit found 44 out-of-line selected C symbols. The other selected or internal
entries are compiler-folded static bodies or fallback-only transitions.
Both configurations define no Stage H helper symbol.

Only ``cma_alloc()`` and ``cma_release()`` remain in ``Module.symvers``.
Both retain their existing ``EXPORT_SYMBOL_GPL`` class. No package helper,
test control, or test suite is exported.

The RT object contains 65 Stage H test and control symbols. The Production
objects and image contain none of those symbols. The Production image also
contains none of the 14 Stage H KUnit suite, case-table, or init symbols
found in the test image.

Disassembly shows direct Rust bodies for slab sheaf exchange, cache shrink,
object stock transitions, LRU reparent, swap cluster allocation, and CMA
activation. The Rust core object references 260 of the 262 core helper
interfaces directly. One remaining interface is a test-only
invalid-allocation hook. The other is an unused CMA NUMA accessor in this
configuration. No selected entry forwards to a same-named C implementation.

The six Rust files pass rustfmt and Clippy. The two changed C test files pass
clang-format. Rustdoc and the Rust Sphinx subset pass. Strict checkpatch
reports the expected new-file request for a MAINTAINERS update. It also
reports one warning for the ``VM_BUG_ON(1)`` in
``rust_helper_memcg_lru_size_bug()``. The helper preserves the original C
crash contract. ``git diff --check`` passes. Repository-wide
``rustfmtcheck`` still reports pre-existing differences in unrelated files.

Gate decision
-------------

Stage H passes. All six packages are complete.

The integrated matrix passed 474 of 516 selected Stage H cases and skipped
42 expected SMP1 concurrency cases. The Native Stage H and adjacency gate
passed 666 of 720 selected cases and skipped 54 expected cases. No case
failed.

Wave 6 progress is now 12 completed mandatory packages and two completed
stage gates. Stage I may start with ``kernel-clone-state``.
