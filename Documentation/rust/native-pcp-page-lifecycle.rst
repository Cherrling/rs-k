.. SPDX-License-Identifier: GPL-2.0-only

Native per-CPU page lifecycle
=============================

Status and scope
----------------

``CONFIG_RUST_PCP_PAGE_LIFECYCLE`` selects native Rust for per-CPU page-list
free commit, bulk drain, and allocation. The native build excludes the
corresponding C definitions. The complete C implementations remain available
when this option is disabled.

Rust directly defines these production entries:

* ``free_frozen_page_commit()``.
* ``free_pcppages_bulk()``.
* ``__rmqueue_pcplist()``.

The three entries remain unexported.

Ownership
---------

Rust owns these production decisions:

* Per-CPU high, reclaim, and allocation-factor transitions.
* Consecutive-free batch selection.
* High-order free and fragmentation-limited drain policy.
* Round-robin migration-type list selection.
* Page insertion, removal, and per-CPU count updates.
* Drain batching and lock-drop and reacquisition behavior.
* CPU-migration and failed-reacquisition outcomes.
* Empty-list refill, high-atomic rejection, and batch scaling.
* Page validation and retry selection.
* Below-high recovery and kswapd hopeless-node clearing.

C retains the page, zone, and per-CPU page layouts. C also retains zone and
per-CPU page locks and CPU pinning, list primitives, buddy allocation and
freeing, page preparation and checking, VM events, tracepoints, watermarks,
kswapd state, and complete fallback implementations.

The helper ABI is in ``include/linux/pcp-page-lifecycle-rust.h``. Helpers
expose layouts and synchronization primitives. They do not contain a second
per-CPU page state machine.

Free commit
-----------

The caller holds the per-CPU page lock and supplies one prepared page.
``free_frozen_page_commit()`` halves the allocation factor, records the page
free event, inserts the page on the selected migration-type list, and updates
the per-CPU count.

For cheap high-order frees, Rust tracks consecutive high-order activity and
decides when to limit fragmentation. Rust updates the consecutive-free counter
without exceeding the configured scale limit.

An ``FPI_NOLOCK`` free returns with the per-CPU page lock held and leaves a
possible over-high condition for the next maintenance drain. Other frees
select the current high watermark and drain only when the count reaches it.

Bulk drain
----------

``free_pcppages_bulk()`` expects the caller to hold the per-CPU page lock. It
drains the requested migration type first, then visits list types in
round-robin order.

For each selected order, Rust removes pages from the tail, updates the
per-CPU count, releases the page to the buddy allocator, and emits the drain
tracepoint. Rust holds and releases the zone lock inside this entry.

When a free commit must drain more than one batch, Rust drops the per-CPU page
lock between batches. It then retries the lock and accepts only the same CPU.
A failed lock attempt or CPU migration returns with the per-CPU page lock
released.

Allocation
----------

``__rmqueue_pcplist()`` expects the caller to hold the per-CPU page lock. An
empty list first computes an allocation batch from the current high,
allocation factor, order, and zone state.

A high-atomic request returns no page under pressure so the caller can use or
grow the high-atomic reserve. Other requests obtain a buddy batch and add the
allocated page count to the per-CPU state.

Rust removes the first page from the list, subtracts it from the count, and
validates it. A rejected page is discarded and Rust retries against the next
page or a refilled list.

Focused KUnit
-------------

``CONFIG_PCP_PAGE_LIFECYCLE_KUNIT_TEST`` enables
``lib/tests/pcp_page_lifecycle_kunit.c``. Native Rust runs five cases.
Fallback and C-only configurations run four behavior cases.

The tests cover:

* Order-zero allocation, free, empty-list refill, and final drain.
* High-order free policy and bulk drain.
* Reclaim-limited allocation and below-high recovery.
* Injected bad-page rejection and allocation retry.
* Four concurrent allocation and free workers.

Native runs verify all 22 stage counters used by the production state
machine. The test-only bad-page path returns the rejected page to the buddy
allocator, so failure injection does not leak a page.

Validation
----------

Native, KASAN, and PREEMPT_RT with lockdep pass five cases on SMP1 and SMP4.
Fallback and C-only pass four behavior cases on SMP1 and SMP4. All ten
production boots reach the expected missing-root-filesystem panic.

Native ``rust/kernel.o`` defines all three production entries. Native
``mm/page_alloc.o`` defines only the helper ABI. Fallback and C-only
``mm/page_alloc.o`` retain the complete C entries. The production linked
image contains no per-CPU page-lifecycle test symbol.

None of the three entries or test controls enter ``Module.symvers`` or
``__ksymtab``. The page allocator source retains its existing export metadata.
Reverse disassembly shows Rust free, drain, allocation, validation, lock-drop,
and CPU-check branches that call the retained C helpers.

Focused rustfmt, Clippy, Rustdoc, Rust Sphinx generation, ``W=1``, strict
checkpatch, and ``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong count transition can strand or duplicate a page. A wrong list rotation
can starve a migration type or drain from an empty list. A wrong lock-drop
outcome can leave the caller's lock state inconsistent.

A wrong high, reclaim, or consecutive-free decision can retain too many pages,
start reclaim prematurely, or fragment the buddy allocator. A wrong validation
retry can return a bad page or leak a rejected page.

Reopen this boundary if page or per-CPU page layouts, lock and CPU-pinning
rules, migration-type lists, high and batch policy, page validation, zone
watermarks, or kswapd recovery state change.
