.. SPDX-License-Identifier: GPL-2.0

Native pageblock migratetype state
==================================

Scope
-----

This package moves the pageblock migration-type and standalone-bit state into
native Rust. It is the third production package in Stage G of Wave 6.

The package adds ``CONFIG_RUST_PAGEBLOCK_MIGRATETYPE_STATE`` as a Rust
suboption. The option depends on ``CONFIG_RUST`` and ``CONFIG_MMU`` and
defaults to enabled. The complete C implementation remains available when the
option is disabled or Rust is unavailable.

Direct entries
--------------

The package moves these production entries:

* ``get_pfnblock_migratetype()``.
* ``get_pfnblock_bit()``.
* ``set_pfnblock_bit()``.
* ``clear_pfnblock_bit()``.
* ``set_pageblock_migratetype()``.
* ``init_pageblock_migratetype()``.

C callers enter the Rust bodies directly when the option is enabled. The
callers include memory setup, allocation, freeing, compaction, page
isolation, page reporting, and huge-page accounting. Fallback and C-only
configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Validation of standalone pageblock bits.
* Conversion of migration-type flags and the isolation bit.
* Mobility normalization for unmovable, movable, and reclaimable types.
* Rejection of an explicit ``MIGRATE_ISOLATE`` request.
* The warning-and-continue path for an active isolation bit.
* Masked migration-type replacement and isolation clearing.
* Initialization of an optional isolation bit.
* Init-text placement of the one-time pageblock initializer.
* Standalone bit tests, sets, and clears.
* Invalid page rejection.
* Failure injection and recovery.

Every selected production entry has a Rust function body. C helpers do not
select a production result or forward an entry to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Sparse-section and zone pageblock bitmap geometry.
* The shared page and pageblock layouts.
* Consistent bitmap reads.
* The atomic masked update primitive.
* Architecture bit test, set, and clear operations.
* Pageblock and isolation warnings.
* The mobility policy read.
* ``page_to_pfn()``.
* Pageblock bit counts, masks, and migration-type constants.
* The complete C fallback.

C exposes nine unconditional narrow helpers to Rust:

* ``rust_helper_pageblock_pfn()``.
* ``rust_helper_pageblock_word_and_bitidx()``.
* ``rust_helper_pageblock_read_word()``.
* ``rust_helper_pageblock_update_word()``.
* ``rust_helper_pageblock_test_bit()``.
* ``rust_helper_pageblock_set_bit()``.
* ``rust_helper_pageblock_clear_bit()``.
* ``rust_helper_pageblock_mobility_disabled()``.
* ``rust_helper_pageblock_warn_invalid_bit()``.

Memory-isolation builds add two warning helpers. The update helper shifts the
flags and mask by the in-word bit index, then uses the existing
``try_cmpxchg()`` loop. The helpers only map one pageblock, perform one
primitive, or emit one warning.

State behavior
--------------

``get_pfnblock_migratetype()`` maps the pageblock, performs a consistent read,
crops to the migration-type and isolation bits, and returns
``MIGRATE_ISOLATE`` when the isolation bit is set.

``get_pfnblock_bit()``, ``set_pfnblock_bit()``, and
``clear_pfnblock_bit()`` first validate that the bit is in the standalone
range. Rust then maps the pageblock and calls the corresponding C bit
primitive.

``set_pageblock_migratetype()`` first applies mobility normalization. An
explicit ``MIGRATE_ISOLATE`` request emits the original warning and returns.
An active isolation bit emits the original warning, then the masked update
continues and clears that bit.

``init_pageblock_migratetype()`` applies the same mobility normalization and
explicit-isolation rejection. With memory isolation enabled, Rust sets the
isolation bit when the caller requests it. The masked update then publishes
the initial state.

Failure behavior
----------------

A null page or injected mapping failure returns the immutable default. A
read failure leaves the bitmap unchanged. A write failure leaves the bitmap
unchanged, and the next call can complete normally.

The Native tests inject failures into mapping, standalone-bit access, reads,
and writes. The observation counters confirm that each injected failure is
consumed once and does not remain pending.

Focused tests
-------------

``CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST`` adds the
``pageblock_migratetype_state`` suite. The access and concurrency cases run
with the Rust and C implementations.

The suite covers:

* Migration-type and standalone-bit access.
* Standalone-bit classification.
* Isolation decoding.
* Mobility normalization.
* Migration-type decode and masked-update formulas.
* A non-zero in-word bit index at the C helper boundary.
* End-to-end migration-type replacement on an allocated pageblock.
* Mapping, bit, read, and write failure recovery.
* Four concurrent workers with repeated migration-type and bit reads.

Native runs also verify the stage counters and failure recovery. SMP1 skips
only the concurrency case.

ABI behavior
------------

The six production entries remain unexported. The helpers, test helpers, and
all Rust test controls also remain unexported. The shared Rust unexported list
covers every configuration.

The ``MIGRATE_*`` values, pageblock masks, bit counts, and standalone-bit
start value come from shared C headers. File-scope checks keep the Rust and C
constants identical.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The sparse-section or zone pageblock bitmap layout changes.
* The pageblock bit order, count, or word-alignment assumption changes.
* The migration-type or isolation encoding changes.
* Mobility normalization changes.
* The active-isolation warning or masked-update order changes.
* The consistent-read or compare-exchange primitive changes.
* A production or test symbol becomes exported.
* A helper starts selecting a production result or forwarding an entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-07.

* Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT with lockdep passed
  ``LLVM=1 W=1`` builds.
* Fallback, C-only, and Production passed ``LLVM=1 W=1`` builds.
* The five Native classes passed five cases and skipped SMP1 concurrency.
* The five Native classes passed all six cases on SMP4.
* Fallback and C-only passed one case and skipped SMP1 concurrency.
* Fallback and C-only passed both cases on SMP4.
* The 14 focused boots reached 61 passes, five expected skips, and no failures.
* Native SMP4 passed 32 adjacent zone watermark, buddy selection, and page
  allocation cases.
* Production SMP4 reached the expected missing-root-filesystem panic.
* Native, Native CMA, KASAN, KCSAN, PREEMPT_RT, and Production define all six
  entries in ``rust/kernel.o``.
* Fallback and C-only retain the complete C definitions in
  ``mm/page_alloc.o``.
* ``init_pageblock_migratetype()`` follows the C ``__meminit`` placement.
  It is in the always-resident ``.text`` section when memory hotplug is
  enabled and in ``.init.text`` otherwise. The hotplug-enabled Production
  image contains no section-mismatch reference to the function.
* No production, helper, or test-control symbol entered the export tables.
* The Production image contains no Rust pageblock test-control symbol.
* Reverse disassembly shows the shifted mask, shifted flags, and compare-
  exchange loop in the retained update helper.
* rustfmt, Clippy, Rustdoc, clang-format, strict checkpatch, and
  ``git diff --check`` pass.
* The Rust Sphinx subset completes. Only existing cross-reference warnings in
  ``rust/index.rst`` and ``rust/quick-start.rst`` remain.
* ``get_maintainer.pl`` selects the Rust, page allocator, and documentation
  maintainers and lists.
