.. SPDX-License-Identifier: GPL-2.0

Native buddy block selection state
==================================

Scope
-----

This package moves the central buddy block selection state into native Rust.
It is the second production package in Stage G of Wave 6.

The package adds ``CONFIG_RUST_BUDDY_BLOCK_SELECTION_STATE`` as a Rust
suboption. The option depends on ``CONFIG_RUST`` and ``CONFIG_MMU`` and
defaults to enabled. The complete C implementation remains available when the
option is disabled or Rust is unavailable.

Direct entries
--------------

The package moves these production entries:

* ``__rmqueue_smallest()``.
* ``find_suitable_fallback()``.

C callers enter the Rust bodies directly when the option is enabled. The
callers include normal buddy allocation, CMA fallback, high-atomic allocation,
block claiming, page stealing, and compaction. The Fallback and C-only
configurations retain the original inline C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* The ascending scan from the requested order to ``NR_PAGE_ORDERS``.
* Selection of the smallest available block from the requested migration
  type.
* Page detach and order-expansion initiation for the selected block.
* The page allocation trace decision.
* Free-area admission for fallback selection.
* Pageblock claim eligibility.
* Fallback migration-type order for unmovable, movable, and reclaimable
  requests.
* The returned fallback migration type.
* Invalid request rejection.

Every selected production entry has a Rust function body. The C helpers do
not select a production result or forward an entry to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The zone and free-area layouts.
* Free-list membership and first-page queries.
* Page-list detach and buddy expansion.
* The zone-locked page allocation trace event.
* Pageblock order and mobility policy reads.
* Page-order and migration-type constants.
* The complete C fallback.

C exposes six narrow helpers to Rust:

* ``rust_helper_buddy_page_from_zone()`` reads the first page of one free
  list.
* ``rust_helper_buddy_page_del_and_expand()`` removes one selected page and
  expands its buddy remainders.
* ``rust_helper_buddy_trace_zone_locked()`` emits the existing trace event.
* ``rust_helper_buddy_free_area_empty()`` tests one free-list membership.
* ``rust_helper_buddy_pageblock_order()`` reads the current pageblock order.
* ``rust_helper_buddy_mobility_disabled()`` reads the mobility policy state.

The helpers only read one primitive, mutate one selected page, emit one trace
event, or read one allocator policy value. The shared zone, free-area, and
page layouts remain in C.

State behavior
--------------

For ``__rmqueue_smallest()``, Rust first validates the zone, requested order,
and migration type. The migration limit is ``MIGRATE_TYPES`` because normal
callers use CMA and high-atomic lists in addition to the three PCP migration
types.

Rust then scans free areas in increasing order. The first non-empty list is
the selected block. Rust invokes the detach and expansion primitive and then
emits the zone-locked allocation trace event with the original trace
predicate. A request with no non-empty list returns null.

For ``find_suitable_fallback()``, Rust accepts only the three migration types
that have fallback lists. A null area, a negative migration type, or an
unsupported migration type returns ``FALLBACK_EMPTY``.

For a claimable request, Rust reads the pageblock order and mobility policy,
then applies the original threshold, permanent-fragmentation, and
whole-block-claim checks. A request that must not claim returns
``FALLBACK_NOCLAIM``. An empty free area returns ``FALLBACK_EMPTY``.

Otherwise, Rust tests the two fallback migration types in the original order.
The first non-empty fallback list becomes the result, and Rust writes the
selected type to the non-null output pointer.

Failure behavior
----------------

An invalid null zone or area returns a null page or ``FALLBACK_EMPTY``. An
invalid order or migration type is rejected. A non-claimable request returns
``FALLBACK_NOCLAIM`` without examining fallback lists.

The focused Native tests inject failure into the first order-list lookup and
the fallback policy stages. Each failing call returns the expected result.
The next call succeeds and the observation counters show no residual injected
failure.

Focused tests
-------------

``CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST`` adds the
``buddy_block_selection_state`` suite. The behavior cases run with the Rust
and C implementations.

The suite covers:

* Fallback order for all three requesting migration types.
* Claimable and non-claimable pageblock policy.
* Empty and partially populated free areas.
* Ascending order search and smallest-block selection.
* High-atomic and CMA order-list selection.
* Invalid null-area and migration-type requests.
* Order-search failure injection and recovery.
* Fallback policy and fallback-list failure injection and recovery.
* Four concurrent workers with repeated order searches and fallback checks.

Native runs also verify stage counters and recovery. SMP1 skips only the
concurrency case.

ABI behavior
------------

The two production entries remain unexported. The six helpers, test-only
order-search entry, and all Rust test controls also remain unexported. The
final Native and Production symbol-version files contain none of these
symbols. The shared Rust unexported list covers every configuration.

The ``FALLBACK_*`` results use integer ABI constants so the C callers and Rust
definitions use the same encoding. The ``NR_PAGE_ORDERS`` value and migration
type values come from the shared C headers. File-scope checks keep the
fallback matrix sized to the three PCP migration types.

Validation record
-----------------

Native, Native with CMA, fallback, C-only, KASAN, KCSAN, and PREEMPT_RT with
lockdep use Clang and LLD 21.1.8 and Rust 1.97.1. Every configuration uses
``LLVM=1 W=1``. QEMU 11.1.3 runs the focused boots.

The focused results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 8 pass, 1 skip
     - 9 pass
   * - Native with CMA
     - 8 pass, 1 skip
     - 9 pass
   * - Fallback
     - 4 pass, 1 skip
     - 5 pass
   * - C-only
     - 4 pass, 1 skip
     - 5 pass
   * - KASAN
     - 8 pass, 1 skip
     - 9 pass
   * - KCSAN
     - 8 pass, 1 skip
     - 9 pass
   * - PREEMPT_RT with lockdep
     - 8 pass, 1 skip
     - 9 pass

The 14 focused boots pass 103 cases with seven expected SMP1 concurrency
skips. No case fails. The diagnostic logs contain no KASAN or KCSAN report,
lock dependency complaint, suspicious RCU use, BUG, Oops, RCU stall, or
unexpected panic.

The adjacent SMP4 suites also pass 32 cases: nine
``buddy_zone_allocator_state`` cases, nine ``zone_watermark_state`` cases, and
14 ``page_alloc_free`` cases.

The Production image builds with ``W=1``, contains no test selectors, runs at
SMP4, and reaches the expected missing-root-filesystem panic. The Native,
CMA, KASAN, KCSAN, PREEMPT_RT, and Production symbol checks show one Rust
definition for each production entry. Fallback and C-only compile
``__rmqueue_smallest()`` inline and define ``find_suitable_fallback()`` in
``mm/page_alloc.o``.

The changed Rust file passes ``rustfmt --check``. Clippy, Rustdoc, the Kconfig
symbol scan, changed-line clang-format, new-file clang-format, and
``git diff --check`` pass. The focused Rust Sphinx build adds the new pages
without a local warning.

Strict checkpatch reports no errors and no warnings after ignoring the generic
file-path warning. The warning is a false positive because
``get_maintainer.pl`` resolves every new file through the updated RUST and
DOCUMENTATION entries. The remaining 31 checks are the expected function-call
line layout selected by clang-format.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The zone or free-area layout changes.
* Free-list page selection or page expansion changes.
* The zone-locked allocation trace contract changes.
* The pageblock-order or mobility policy changes.
* The claim-eligibility thresholds or migration types change.
* The fallback migration-type order changes.
* The page-order or migration-type limits change.
* A production or test symbol becomes exported.
* A helper starts selecting a production result or forwarding an entry to C.
* A fallback or C-only caller starts to use a native state symbol.
