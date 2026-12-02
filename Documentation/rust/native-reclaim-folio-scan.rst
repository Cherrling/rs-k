.. SPDX-License-Identifier: GPL-2.0

Native reclaim LRU folio isolation
==================================

Introduction
------------

``CONFIG_RUST_RECLAIM_FOLIO_SCAN`` selects native Rust for the reclaim LRU
scan and isolation state machine. The implementation replaces the C body of
``isolate_lru_folios()`` and keeps the same callers and locking contract.

Rust directly defines the production ``isolate_lru_folios()`` entry.

Ownership boundary
------------------

Rust owns these decisions:

* The requested page-scan budget and the accumulated eligible scan count.
* Zone eligibility for every folio at the LRU tail.
* The bounded skip set for folios outside the reclaim zone.
* Repair order when skipped folios return to the source LRU.
* The ``PGSCAN_SKIP`` amount for every skipped zone.
* The LRU and mapping checks before a folio reference is acquired.
* The ``folio_try_get()`` and ``folio_test_clear_lru()`` transition.
* The isolation reference rollback when LRU removal fails.
* The taken-page and per-zone counters.
* The final scanned-page result, trace call, and LRU-size update.

C retains these primitives:

* LRU, folio, zone, scan-control, and list layouts.
* The LRU lock and interrupt state.
* Folio flag and reference operations.
* List initialization, move, and splice operations.
* Zone vmstat and trace points.
* LRU-size accounting helpers.
* The complete fallback implementation.

The helper ABI is in ``include/linux/reclaim-folio-scan-rust.h``.

Scan contract
-------------

The caller must hold the LRU lock when it enters
``isolate_lru_folios()``. The caller passes an initialized destination list.
Rust moves every inspected folio from the source LRU to one of these lists:

* The destination list for a folio that Rust isolated.
* The skip list for a folio outside ``sc->reclaim_idx``.
* The source list for any other folio that Rust cannot take.

The scan stops when the eligible scan count reaches ``nr_to_scan`` or when the
source LRU is empty.

Zone skip transition
--------------------

Rust checks the zone before it counts a folio as scanned. A folio above the
allowed reclaim index goes to the skip list. The skip count increments in
brute-page units. The skipped folio remains eligible for a later scan.

The skip set has ``SWAP_CLUSTER_MAX_SKIPPED`` as an upper bound. This bound
prevents a long run of ineligible folios from holding the LRU lock without
limit.

When skipped folios exist, Rust splices their list to the source list head.
This action preserves forward progress for the remaining scan. Rust then
adds the skip counts to the per-zone vmstat events.

Reference and LRU transition
----------------------------

After Rust accepts a folio into the scan, it performs this order:

1. Check the LRU flag.
2. Check the mapping policy when unmapping is disabled.
3. Acquire a temporary folio reference with ``folio_try_get()``.
4. Clear the LRU flag with ``folio_test_clear_lru()``.
5. Add the folio to the destination list.
6. Count its pages as taken.

If the reference acquisition fails, the folio returns to the source list and
Rust takes no reference. If the LRU flag clear fails, another thread owns the
isolation transition. Rust drops the temporary reference and returns the
folio to the source list.

Result and accounting
---------------------

Rust reports the number of pages moved to the destination, not the number of
folios. It also reports the total examined pages in ``*nr_scanned``.

The final order is:

1. Return skipped folios to the source LRU.
2. Add the skip events.
3. Publish ``*nr_scanned``.
4. Call the LRU-isolation trace point.
5. Decrease the per-zone LRU sizes.
6. Return the taken-page count.

Focused KUnit
-------------

``CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST`` enables
``lib/tests/test_reclaim_folio_scan.c``.

Native runs six cases:

* One clean order-zero folio.
* A scan budget that takes a complete order-one folio.
* A zone-ineligible folio and its skip-list reinsertion.
* A mapped folio when unmapping is disabled.
* Failure injection for zone skip, LRU flag, mapping policy, reference
  acquisition, and LRU removal.
* Four threads that isolate and return folios on a shared LRU.

Fallback and C-only builds run the five behavior cases. They do not run the
Native failure-injection case.

Validation
----------

Native passes six of six cases on SMP1 and SMP4. Rust fallback and C-only pass
five of five cases on SMP1 and SMP4. KASAN and PREEMPT_RT lockdep pass all
applicable cases without a report.

Native ``rust/kernel.o`` defines ``isolate_lru_folios()``. Native
``mm/vmscan.o`` leaves it undefined. Fallback and C-only ``mm/vmscan.o``
define it once. Native ``Module.symvers`` contains no reclaim-scan helper
symbol. The two focused-test counters are GPL-only and test-gated.

Risk and reopening conditions
-----------------------------

A wrong scan count or LRU flag decision can stall reclaim, scan a folio twice,
leak an isolation reference, or corrupt an LRU list. A wrong zone repair can
cause repeated scans of the same ineligible folios.

Reopen this boundary if LRU list order, zone layout, folio reference or flag
semantics, scan-control fields, skip limits, vmstat events, trace signatures,
LRU accounting, or the complete fallback changes.
