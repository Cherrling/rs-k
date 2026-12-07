.. SPDX-License-Identifier: GPL-2.0

Native vmalloc address-space state
==================================

Scope
-----

This package moves the vmap free-space search, alignment admission, fit
classification, busy-area lookup, immediate release, and lazy release state
into native Rust. It is the fifth production package in Stage G of Wave 6.

The package adds ``CONFIG_RUST_VMALLOC_SPACE_STATE`` as a Rust suboption.
The option depends on the native vmalloc area lifecycle. It defaults to
enabled. The complete C implementation remains available when the option is
disabled or Rust is unavailable.

Direct entries
--------------

The package moves these production entries:

* ``is_within_this_va()``.
* ``find_vmap_lowest_match()``.
* ``classify_va_fit_type()``.
* ``__alloc_vmap_area()``.
* ``find_vmap_area()``.
* ``find_unlink_vmap_area()``.
* ``free_vmap_area()``.
* ``free_vmap_area_noflush()``.

C callers enter the Rust bodies directly when the option is enabled.
Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Lowest-address free-area search and augmented-tree rollback.
* Alignment adjustment, overflow rejection, and upper-bound admission.
* Full, left-edge, right-edge, no-edge, and no-fit classification.
* Allocation search-size adjustment and split dispatch.
* Error-value preservation for allocation failure.
* Busy-tree node traversal order and lookup or unlink selection.
* Busy-to-free transition order.
* Lazy free-list validation, accounting, node selection, tracing, and drain
  scheduling.
* Task-local observation and failure controls in test builds.

Every selected production entry has a Rust function body. C helpers do not
select a production result or forward a complete selected entry to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* ``vmap_area``, ``vmap_node``, ``rb_root``, ``rb_list``, and list layouts.
* Rb-tree and intrusive-list insertion, removal, and augmentation.
* Free-area augmentation checks.
* Free-area, busy-tree, and lazy-tree node locks.
* Vmap area cache and the per-CPU no-edge split preload.
* The lower ``va_alloc()`` and ``va_clip()`` split primitive.
* Immediate free-tree merge and insertion.
* Lazy threshold calculation, atomic page count, workqueue, and drain.
* Vmap initialization, node geometry, and encoded node identity.
* KASAN population and the reclaim notifier path.
* Trace sinks and CPU topology.
* The complete C fallback.

C exposes twenty-one narrow helpers to Rust. Each helper maps one tree or
list read, one lock operation, one lower allocation primitive, one accounting
operation, one trace, one workqueue operation, or one diagnostic. C also
exposes two test-only wrappers for merge and lazy-work observation.

State behavior
--------------

``is_within_this_va()`` aligns the greater of the free-area start and lower
bound. It rejects arithmetic overflow, a result below the lower bound, and a
request above the free-area end.

``find_vmap_lowest_match()`` searches the augmented free tree. It descends
left when the left subtree can hold the adjusted request. It accepts the
current area when the request fits. It searches right only when the right
subtree can hold the request. Its rollback updates the lower bound and resumes
in the first eligible right subtree.

``classify_va_fit_type()`` returns no fit, full fit, left-edge fit, right-edge
fit, or no-edge fit. ``__alloc_vmap_area()`` disables search-size adjustment
for page-sized or smaller alignment and for exact short ranges. It preserves
the original error-value encoding.

``find_vmap_area()`` and ``find_unlink_vmap_area()`` scan every node that can
contain an area spanning multiple vmap zones. The unlink entry removes the
matching busy area while its node lock is held.

``free_vmap_area()`` removes a busy area and merges it into the free tree.
``free_vmap_area_noflush()`` preserves the attached-list warning. It adds the
area size to the lazy page count, returns the area to its encoded node when
possible, traces the release, and schedules drain work above the threshold.

Failure behavior
----------------

A missing tree or list rejects allocation with the original no-entry error.
An unsuccessful free-space search preserves the original error value. A
failed lazy attached-list check warns once and returns without publishing the
area.

Focused tests
-------------

``CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST`` adds the
``vmalloc_space_state`` suite. The behavior cases run with the Rust and C
implementations.

The suite covers:

* Real vmap allocation, lookup, busy removal, and lazy release.
* Full, left-edge, right-edge, no-edge, and no-fit classification.
* Alignment boundaries, overflow rejection, and upper-bound rejection.
* Lookup and unlink misses.
* Adjacent-area immediate release and coalescing.
* Lazy release above a test-selected threshold.
* Native allocation-search failure and recovery.
* Four concurrent workers that allocate and release vmap areas.

Native configurations check the task-local stage counters and failure
controls. SMP1 skips only the concurrency case.

ABI behavior
------------

The eight production entries remain unexported. The twenty-one helpers, two C
test wrappers, and all Rust test controls also remain unexported. The shared
Rust unexported list covers every configuration.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The vmap area, vmap node, rb-tree, or intrusive-list layout changes.
* The free-space augmentation or node-spanning lookup contract changes.
* The alignment or overflow admission contract changes.
* The lower split or merge primitive changes.
* The lazy threshold, accounting, trace, or workqueue order changes.
* The native vmalloc area lifecycle boundary changes.
* A production or test symbol becomes exported.
* A helper starts selecting a production result or forwarding a complete
  entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-07.

* Native, Native CMA, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with
  lockdep, and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 81 cases, skipped seven expected SMP1
  concurrency cases, and reported no failures.
* Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed all eight cases on
  SMP4 and seven cases with the concurrency skip on SMP1.
* Fallback and C-only passed both behavior cases on SMP4 and one case with
  the concurrency skip on SMP1.
* KASAN, KCSAN, and lockdep reported no diagnostics.
* Native SMP4 passed 12 vmalloc area-lifecycle cases, 17 ``iov_iter`` cases,
  and 40 runnable string cases. Four disabled string benchmarks skipped.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with KUnit disabled.
* Native, Native CMA, KASAN, KCSAN, PREEMPT_RT, and Production define all
  eight entries in ``rust/kernel.o``.
* Fallback and C-only retain the C implementations in ``mm/vmalloc.o``. Five
  entries are inlined and three remain out of line in these configurations.
* No production, helper, test-control, or test-suite symbol entered the
  export tables.
* The Production image contains no Rust test-control symbol.
* Disassembly shows direct helper calls for allocation search, allocation
  clipping and error handling, busy lookup and removal, immediate merge, and
  lazy validation, accounting, insertion, trace, and scheduling.
* The changed Rust file passes rustfmt and Clippy. Rustdoc and the Rust
  Sphinx subset pass. The Sphinx subset retains one existing cross-reference
  warning in ``rust/index.rst``.
* clang-format passes the changed C hunks, ``git diff --check`` passes, and
  strict checkpatch reports no errors, warnings, or checks after the expected
  ordering-only new-file warning.
* ``get_maintainer.pl`` selects the Rust and vmalloc maintainers and lists.
