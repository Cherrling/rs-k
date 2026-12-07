.. SPDX-License-Identifier: GPL-2.0

Native memory-hotplug section state
===================================

Scope
-----

This package moves sparse-section publication, present-page accounting,
ZONE_DEVICE taint, pageblock range isolation, range rollback, and isolation
verification into native Rust. It is the sixth production package in Stage G
of Wave 6.

The package adds ``CONFIG_RUST_MEMORY_HOTPLUG_SECTION_STATE`` as a Rust
suboption. The option depends on Rust and memory hotplug. It defaults to
enabled. The complete C implementation remains available when the option is
disabled or Rust is unavailable.

Direct entries
--------------

The package moves these production entries:

* ``online_mem_sections()``.
* ``offline_mem_sections()``.
* ``adjust_present_page_count()``.
* ``section_taint_zone_device()``.
* ``start_isolate_page_range()``.
* ``undo_isolate_page_range()``.
* ``test_pages_isolated()``.

C callers enter the Rust bodies directly when the option is enabled.
Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Section stride, section-map publication, and online or offline flag order.
* Present-page accounting selection for early, zone, node, and memory-group
  state.
* ZONE_DEVICE taint publication and the disabled-option no-op.
* Start and end pageblock alignment and the single-pageblock shortcut.
* First, middle, and last pageblock isolation order.
* Middle-range failure detection, range rollback, and last-pageblock release.
* Isolated-pageblock discovery and release order for range undo.
* Deferred-hugetlb wait entry and pageblock isolation prechecks.
* Page scanning for buddy, poisoned, offline, and referenced pages.
* Isolation trace timing and error-value preservation.
* Task-local observation and failure controls in test builds.

Every selected production entry has a Rust function body. C helpers do not
select a production result or forward a complete selected entry to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* ``mem_section``, ``page``, ``zone``, and ``memory_group`` layouts.
* Sparse-section geometry and section-map word storage.
* Section online, early, and ZONE_DEVICE flag values.
* Zone and node present-page fields and memory-group counters.
* Pageblock geometry and the first-valid-page predicate.
* Pageblock-local isolation and unisolation operations.
* Zone locks, page flags, page reference counts, and buddy order.
* Deferred hugetlb release and page-isolation tracing.
* Architecture memory ranges and the complete C fallback.

C exposes thirty-one narrow helpers to Rust. Each helper maps one layout
read, one flag read, one geometry operation, one pageblock-local operation,
one lock operation, one accounting update, one trace, or one lower-level
predicate.

State behavior
--------------

``online_mem_sections()`` and ``offline_mem_sections()`` visit every section
covered by a PFN range. They update only the section online flag and preserve
all other section-map bits.

``adjust_present_page_count()`` classifies the page zone and update kind. It
updates early pages when the section is early, then zone and node present
pages. A non-null memory group receives the matching movable or kernel
counter update.

``section_taint_zone_device()`` sets the ZONE_DEVICE bit when the feature is
enabled. It preserves every other section-map bit. Disabled configurations
retain the original no-op behavior.

``start_isolate_page_range()`` aligns the requested range to pageblocks,
isolates the first and last pageblocks, and then isolates the middle range.
The single-pageblock case skips the duplicate isolation operation. A failure
in the last pageblock releases the first. A middle failure rolls back the
completed prefix and releases the last pageblock.

``undo_isolate_page_range()`` visits every valid pageblock in the aligned
range. It releases only pageblocks that still have the isolated migration
type.

``test_pages_isolated()`` waits for deferred hugetlb release. It first checks
the migration type of every pageblock. It then holds the zone lock and scans
pages by buddy order. Offline mode also accepts poisoned and unreferenced
offline pages. Every failure and success emits the original trace event.

Failure behavior
----------------

Any range isolation failure returns ``-EBUSY``. Completed pageblocks are
released before the error returns. The middle-range path preserves the
original rollback boundary and last-pageblock release order.

Present-page accounting accepts a null group. This preserves a useful direct
entry for callers that do not attach a memory group.

The isolation scan uses wrapping arithmetic for the final PFN subtraction and
for buddy-order shifts. A corrupted buddy order cannot create a Rust panic.

Focused tests
-------------

``CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST`` adds the
``memory_hotplug_section_state`` suite. The behavior cases run with the Rust
and C implementations.

The suite covers:

* Section online and offline map updates and restoration.
* Early, zone, node, and memory-group present-page accounting.
* ZONE_DEVICE taint and restoration.
* A negative isolation check against an allocated page.
* Real pageblock isolation, PCP drain, successful verification, undo, and
  isolated-type restoration.
* Dry-run first, middle, and last pageblock orchestration.
* Failure injection at the last pageblock and at a middle pageblock.
* Four concurrent workers that update and restore present-page accounting.

Native configurations check the task-local stage counters and failure
controls. SMP1 skips only the concurrency case.

ABI behavior
------------

The seven production entries remain unexported. The thirty-one helpers, seven
test-only C and Rust controls, and the KUnit suite also remain unexported.
The shared Rust unexported list covers every configuration.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The sparse-section, page, zone, memory-group, or pageblock layout changes.
* A section-map bit, page flag, or present-page field changes.
* Zone lock, pageblock isolation, or hugetlb wait rules change.
* Pageblock alignment or first-valid-page behavior changes.
* The range rollback or trace order changes.
* The architecture memory-range or sparse-section boundary changes.
* A production or test symbol becomes exported.
* A helper starts selecting a production result or forwarding a complete
  entry to C.
* A fallback or C-only caller starts using a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-08.

* Native, Native CMA, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with
  lockdep, and Production passed ``LLVM=1 W=1`` builds.
* Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed all eight cases on
  SMP4 and seven cases with the expected concurrency skip on SMP1.
* Fallback and C-only passed all five behavior cases on SMP4 and four cases
  with the concurrency skip on SMP1.
* The 14 focused boots passed 93 cases, skipped seven expected SMP1 cases,
  and reported no failures.
* Native SMP4 passed the six Stage G suites with 45 cases and five adjacent
  allocator suites with 47 cases.
* KASAN, KCSAN, and lockdep reported no diagnostics.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with KUnit disabled.
* Native, Native CMA, KASAN, KCSAN, PREEMPT_RT, and Production define all
  seven entries in ``rust/kernel.o``.
* Fallback and C-only retain six out-of-line C entries. The compiler inlines
  the disabled ZONE_DEVICE test path in the fallback build.
* No production, helper, test-control, or test-suite symbol entered the
  export tables.
* The Production image contains no Rust test-control symbol.
* Disassembly shows direct helper calls for section publication, present-page
  accounting, taint, range isolation, rollback, undo, locks, page flags,
  scan order, hugetlb wait, and tracing.
* The changed Rust file passes rustfmt and Clippy. Rustdoc and the Rust
  Sphinx subset pass. The Sphinx subset retains two existing cross-reference
  warnings in ``rust/index.rst`` and ``rust/quick-start.rst``.
* clang-format passes the new files and changed C hunks, ``git diff --check``
  passes, and strict checkpatch reports no errors. It retains one generic
  new-file MAINTAINERS warning and three function-call checks selected by
  clang-format. ``get_maintainer.pl`` resolves all four new files through the
  MEMORY HOT(UN)PLUG and RUST entries.
