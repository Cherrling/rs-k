.. SPDX-License-Identifier: GPL-2.0

Native per-CPU allocator state
==============================

Scope
-----

This package moves the per-CPU page allocator's refill, allocation, decay,
and drain state into native Rust. It is the fourth production package in
Stage G of Wave 6.

The package adds ``CONFIG_RUST_PERCPU_ALLOCATOR_STATE`` as a Rust suboption.
The option depends on ``CONFIG_RUST`` and defaults to enabled. The complete C
implementation remains available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

The package moves these production entries:

* ``rmqueue_bulk()``.
* ``rmqueue_pcplist()``.
* ``decay_pcp_high()``.
* ``drain_pages_zone()``.
* ``drain_zone_pages()`` when ``CONFIG_NUMA`` is enabled.

C callers enter the Rust bodies directly when the option is enabled.
Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Zone lock acquisition and the non-blocking bulk-refill attempt.
* Buddy removal and caller-list insertion order for bulk refill.
* Per-CPU page-list trylock behavior.
* Page-list selection and free-count halving on allocation.
* Refill and allocation accounting order.
* The high-watermark decay formula and bounded drain batches.
* The NUMA remote-zone drain batch.
* Repeated per-CPU and per-zone drain batches.
* Allocation and drain failure injection.
* Task-local observation and failure controls in test builds.

Every selected production entry has a Rust function body. C helpers do not
select a production result or forward a complete selected entry to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Page, zone, free-area, and ``per_cpu_pages`` layouts.
* Zone lock and per-CPU page lock operations.
* CPU pinning.
* ``__rmqueue()`` and its lower buddy mechanics.
* The previously migrated ``__rmqueue_pcplist()`` page-list primitive.
* The previously migrated ``free_pcppages_bulk()`` bulk-release primitive.
* VM events, zone statistics, and NUMA layout access.
* Per-CPU page-list indexing and list insertion.
* ``ALLOC_NOLOCK``, ``RMQUEUE_NORMAL``, migration types, and
  ``NR_PCP_LISTS``.
* The complete C fallback.

C exposes fifteen narrow helpers to Rust. Each helper maps one lock,
primitive, layout operation, accounting operation, or read. The C helper that
reaches ``__rmqueue_pcplist()`` and the helper that reaches
``free_pcppages_bulk()`` compose this package with the native state already
owned by Wave 5.

State behavior
--------------

``rmqueue_bulk()`` uses an interrupt-safe zone lock. An ``ALLOC_NOLOCK``
request selects a trylock and returns zero when the trylock fails. Otherwise
Rust removes pages with ``__rmqueue()``, adds each page to the caller list
tail, and returns the inserted count.

``rmqueue_pcplist()`` selects the current CPU's page list with a trylock.
Rust halves ``free_count``, maps the order and migration type to the selected
list, and calls the Wave 5 page-list primitive. Rust releases the page-list
lock before allocation accounting.

``decay_pcp_high()`` reduces an above-minimum high watermark by one eighth.
The result cannot fall below the configured floor or the count-derived
bound. Excess pages drain in batches no larger than ``batch``.

``drain_zone_pages()`` drains no more than one batch from an expired remote
zone. ``drain_pages_zone()`` repeats bounded drains until the selected CPU
and zone have no pages.

Failure behavior
----------------

A null layout pointer returns the immutable default. A failed bulk allocation
keeps the pages already inserted. A failed per-CPU trylock returns no page.
A failed page-list refill returns no page after releasing the lock. A failed
decay drain stops the current loop with pending work reported.

The Native failure-recovery case injects one page-list refill failure. It
verifies the null result, consumes the failure once, and proves that the next
allocation completes.

Focused tests
-------------

``CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST`` adds the
``percpu_allocator_state`` suite. The behavior cases run with the Rust and C
implementations.

The suite covers:

* Synthetic high-watermark decay and floor behavior.
* A failed non-blocking bulk refill while the zone lock is held.
* A successful non-blocking bulk refill and list order.
* A real per-CPU page-list refill and allocation.
* One real NUMA remote-zone drain batch.
* A repeated per-CPU drain after releasing order-zero pages.
* Native refill failure and recovery.
* Four concurrent workers that allocate and release order-zero pages.

Native configurations check the task-local stage counters and failure
controls. SMP1 skips only the concurrency case.

ABI behavior
------------

The five production entries remain unexported. The fifteen helpers, two test
wrappers, and all Rust test controls also remain unexported. The shared Rust
unexported list covers every configuration.

The ``ALLOC_NOLOCK`` value, ``RMQUEUE_NORMAL`` value, and ``NR_PCP_LISTS``
come from shared C headers. File-scope checks keep the Rust and C constants
identical.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The page, zone, free-area, or ``per_cpu_pages`` layout changes.
* The zone-lock or per-CPU page-lock contract changes.
* The CPU-pinning or CPU identity contract changes.
* The page-list index formula or list count changes.
* The Wave 5 page-list refill or bulk-release boundary changes.
* The high-watermark decay formula or drain batch order changes.
* The VM event or zone statistics order changes.
* A production or test symbol becomes exported.
* A helper starts selecting a production result or forwarding a complete
  entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-07.

* Native, Native CMA, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with
  lockdep, and Production passed ``LLVM=1 W=1`` builds.
* Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT with lockdep passed four
  cases and skipped SMP1 concurrency.
* The same Native classes passed all five cases on SMP4.
* Fallback and C-only passed three cases and skipped SMP1 concurrency.
* Fallback and C-only passed all four cases on SMP4.
* The 14 focused boots reached 59 passes, seven expected skips, and no
  failures.
* KASAN, KCSAN, and lockdep reported no diagnostics.
* Native SMP4 passed 25 adjacent cases: five PCP page lifecycle, six
  pageblock migration-type, and fourteen page allocation cases.
* Production SMP4 reached the expected missing-root-filesystem panic with
  KUnit disabled.
* Native, Native CMA, KASAN, KCSAN, PREEMPT_RT, and Production define all
  five entries in ``rust/kernel.o``.
* Fallback and C-only retain the complete C bodies in ``mm/page_alloc.o``.
  The compiler inlines ``drain_pages_zone()`` in these configurations.
* No production, helper, test-control, or test-suite symbol entered the
  export tables.
* The Production image contains no Rust test-control symbol.
* Disassembly shows the direct helper calls for both zone-lock choices,
  page-list locking and refill, accounting, high-watermark decay, and bounded
  drain. It also shows that the valid subtraction paths contain no panic
  branch.
* rustfmt, Clippy, Rustdoc, Sphinx, clang-format, and ``git diff --check``
  pass.
* Strict checkpatch reports no errors, warnings, or checks after ignoring its
  ordering-only ``FILE_PATH_CHANGES`` warning. Every new path has a
  ``MAINTAINERS`` entry.
* The Rust Sphinx subset completes. Only the existing cross-reference warning
  in ``rust/index.rst`` remains.
* ``get_maintainer.pl`` selects the Rust and per-CPU memory maintainers and
  lists.
