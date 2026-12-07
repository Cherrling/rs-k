.. SPDX-License-Identifier: GPL-2.0

Native zone watermark state
===========================

Scope
-----

This package moves the central zone-watermark admission state into native
Rust. It is the first production package in Stage G of Wave 6.

The package adds ``CONFIG_RUST_ZONE_WATERMARK_STATE`` as a Rust suboption.
The option depends on ``CONFIG_RUST`` and ``CONFIG_MMU`` and defaults to
enabled. The complete C implementation remains available when the option is
disabled or Rust is unavailable.

Direct entries
--------------

The package moves these production entries:

* ``__zone_watermark_ok()``.
* ``zone_watermark_ok()``.
* ``zone_watermark_fast()``.

C callers enter the Rust bodies directly when the option is enabled. The
Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* The unusable-page calculation for the requested order.
* High-atomic and CMA exclusion when the allocation cannot consume reserves.
* Minimum, reserve, non-blocking, and OOM admission order.
* Low-memory protection.
* Order-zero admission.
* Suitable-order selection across the free areas.
* Normal, CMA, and high-atomic reservoir visibility.
* The order-zero fast-path clamp.
* The watermark-boost exception for eligible order-zero requests.
* Invalid order and zone-index rejection.

Every selected production entry has a Rust function body. The C helpers do
not select a production result or forward an entry to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The zone and free-area layouts.
* Zone page-state storage and statistics.
* The atomic high-atomic counter.
* Free-list membership and queries.
* Watermark and migration-type constants.
* The complete C fallback.

C exposes four narrow helpers to Rust:

* ``rust_helper_zone_watermark_free_pages()`` reads ``NR_FREE_PAGES``.
* ``rust_helper_zone_watermark_highatomic_free()`` reads the high-atomic
  counter with ``READ_ONCE()``.
* ``rust_helper_zone_watermark_free_cma_pages()`` reads ``NR_FREE_CMA_PAGES``
  when CMA is enabled.
* ``rust_helper_zone_watermark_free_area_empty()`` tests one free area and
  migration type.

The helpers only read one statistic, read one atomic field, or test one
free-list query. The shared zone layout and one test-only entry wrapper
remain in C.

State behavior
--------------

The shared watermark state machine first subtracts pages that the request
cannot consume. It adds the pages lost to the order split, the high-atomic
reserve, and the CMA reserve when those pages are unavailable.

For reserve allocations, Rust applies the minimum-reserve reduction, the
non-blocking reduction, and the OOM reduction in the original order. It then
compares the usable free pages with the requested mark and the selected
low-memory reserve.

An order-zero request succeeds after the base check. A high-order request
also requires one non-empty free area at the requested order or a larger
order. Rust checks the normal migration types first, then the CMA list for
CMA-capable requests, then the high-atomic list for high-atomic and OOM
requests.

The fast path clamps the free-page count by the unusable pages and performs
the order-zero comparison without a full reserve adjustment when the count
is already sufficient. A failed fast check enters the common state machine.
At the minimum watermark, an eligible order-zero request can retry with the
unboosted minimum watermark.

Failure behavior
----------------

An invalid null zone, order, or zone index returns false. An allocation below
the selected watermark returns false. A high-order request with no suitable
free area returns false.

The focused Native tests inject failure at the final base check and verify
that the next call succeeds without residual injected state.

Focused tests
-------------

``CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST`` adds the
``zone_watermark_state`` suite. The behavior cases run with the Rust and C
implementations.

The suite covers:

* Exact free-page and low-memory-reserve boundaries.
* Reserve, non-blocking, and OOM admission order.
* Suitable-order selection and a too-small free area.
* High-atomic and CMA reservoir visibility.
* Fast-path clamping.
* Watermark-boost retry.
* Invalid order and zone-index rejection.
* Four concurrent workers with repeated calls through all three entries.

Native runs also verify stage counters, failure injection, and recovery.
SMP1 skips only the concurrency case.

ABI behavior
------------

The three production entries remain unexported. The four helpers, the test
selector wrappers, and all Rust test controls also remain unexported.
The final Native and Production symbol-version files contain none of these
symbols. The shared Rust unexported list covers every configuration.

The ``ALLOC_*`` values use a dedicated ABI header. ``mm/page_alloc.c`` uses
file-scope ``static_assert()`` checks for every value used by Rust and for the
page-order and migration-type limits.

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
     - 7 pass, 1 skip
     - 8 pass
   * - C-only
     - 7 pass, 1 skip
     - 8 pass
   * - KASAN
     - 8 pass, 1 skip
     - 9 pass
   * - KCSAN
     - 8 pass, 1 skip
     - 9 pass
   * - PREEMPT_RT with lockdep
     - 8 pass, 1 skip
     - 9 pass

The 14 focused boots pass 115 cases with seven expected SMP1 concurrency
skips. No case fails. The diagnostic logs contain no KASAN or KCSAN report,
lock dependency complaint, suspicious RCU use, BUG, Oops, RCU stall, or
unexpected panic.

The Production image builds with ``W=1``, contains no test selectors, runs at
SMP4, and reaches the expected missing-root-filesystem panic. The Native,
CMA, KASAN, KCSAN, PREEMPT_RT, and Production symbol checks show one Rust
definition for each production entry. Fallback and C-only retain the original
C definitions.

The changed Rust file passes ``rustfmt --check``. Clippy, Rustdoc, the Kconfig
symbol scan, changed-line clang-format, new-file clang-format, and
``git diff --check`` pass. The focused Rust Sphinx build adds the new pages
without a local warning. The partial build still reports an existing
cross-directory reference outside the new pages.

Strict checkpatch reports no errors and no warnings after ignoring the generic
file-path warning. The warning is a false positive because
``get_maintainer.pl`` resolves every new file through the updated RUST and
DOCUMENTATION entries. The remaining 12 checks are the expected function-call
line layout selected by clang-format.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The zone, free-area, watermark, or low-memory-reserve layout changes.
* The free-page, high-atomic, or CMA statistic changes.
* The ``ALLOC_*`` encoding or reserve order changes.
* The normal, CMA, or high-atomic free-list policy changes.
* Suitable-order selection changes.
* The order-zero fast-path clamp changes.
* Watermark-boost eligibility changes.
* A production or test symbol becomes exported.
* A helper starts selecting a production result or forwarding an entry to C.
* A fallback or C-only caller starts to use a native state symbol.
