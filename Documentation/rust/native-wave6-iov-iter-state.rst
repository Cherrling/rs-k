.. SPDX-License-Identifier: GPL-2.0

Native I/O iterator state
=========================

Scope
-----

This package moves I/O iterator initialization, user-buffer import, advance,
revert, single-segment completion, and state restore into native Rust. It is
the first production package in Stage K of Wave 6.

The package adds ``CONFIG_RUST_IOV_ITER_STATE`` as a Rust suboption. The
option depends on the native syscall audit package. It defaults to enabled.
The complete C implementation remains available when the option is disabled
or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``iov_iter_init()``.
* ``iov_iter_kvec()``.
* ``iov_iter_bvec()``.
* ``iov_iter_folio_queue()``.
* ``iov_iter_xarray()``.
* ``iov_iter_discard()``.
* ``import_ubuf()``.
* ``iov_iter_advance()``.
* ``iov_iter_revert()``.
* ``iov_iter_single_seg_count()``.
* ``iov_iter_restore()``.

Rust owns iterator type selection, direction and count publication, UBUF
range admission, vector and folio-queue traversal, exact-end completion,
offset and segment transitions, revert ordering, single-segment selection,
and saved-state restoration.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The iterator, I/O vector, kernel vector, block vector, folio queue, and
  xarray layouts.
* Iterator field initialization and shared count access.
* User-address checks and the maximum read and write count.
* Vector segment length, pointer, and segment-count operations.
* Folio-queue slot, folio size, and adjacent queue operations.
* Direction, range, and impossible-restore invariants.
* The complete C fallback.

The package uses 21 narrow C helpers. Each helper exposes one layout
operation, field publication operation, user-address check, segment access,
folio-queue operation, or invariant diagnostic. A helper must not select
the next production state-machine step.

Initialization and UBUF import
------------------------------

The initializer entries publish the same type, direction, count, offset, and
backing storage fields as C. The helper performs the struct assignment so
the package does not duplicate an architecture-sensitive layout.

``import_ubuf()`` first clamps the requested length to ``MAX_RW_COUNT``.
Rust then calls the retained user-address check. An invalid range returns
``-EFAULT``. A valid range initializes an ``ITER_UBUF`` iterator.

Advance state machine
---------------------

``iov_iter_advance()`` first clamps the requested size to the remaining
count. Rust then selects one of these paths:

1. Add to the offset and subtract from the count for UBUF and xarray.
2. Traverse vector segments for iovec, kvec, and bvec.
3. Traverse folio-queue slots and folio sizes.
4. Subtract from the count for discard.

Vector traversal compares the index with the remaining segment count before
reading a segment. This preserves the one-past-end pointer at exact
completion and prevents a read beyond the segment array.

Revert state machine
--------------------

``iov_iter_revert()`` preserves the C order. Rust applies the retained
``MAX_RW_COUNT`` warning, restores the count, handles discard completion, and
then restores the offset or preceding segments.

Vector and folio-queue operations use the same offset and pointer ordering as
C. UBUF and xarray use the retained impossible-range diagnostic.

Completion and restore
----------------------

``iov_iter_single_seg_count()`` returns the current vector segment remainder
when more than one segment remains. A folio-queue iterator returns the full
current folio size capped by the iterator count. Other cases return the
iterator count.

``iov_iter_restore()`` validates the iterator type, restores offset and
count, and moves a vector pointer back to the saved segment. UBUF restores
without pointer adjustment.

Failure behavior
----------------

The native test controls observe 36 state-machine stages. Each stage can
simulate an ``ENOMEM`` failure and record whether the production path reached
it.

Focused tests cover exact-end vector completion, cross-segment advance and
revert, bvec pointer movement, folio-queue slot movement, xarray offsets,
discard counts, UBUF import clamp and ``EFAULT``, saved-state restore, and
four concurrent workers.

Focused tests
-------------

``CONFIG_IOV_ITER_STATE_KUNIT_TEST`` adds the ``iov_iter_state`` suite. The
behavior cases run with the native Rust and C implementations.

The suite covers:

* IOVEC, KVEC, BVEC, FOLIOQ, XARRAY, DISCARD, and UBUF initialization.
* IOVEC and BVEC save and restore.
* Exact-end vector pointer and segment-count completion.
* Cross-segment advance and revert.
* Folio-queue advance and revert.
* Xarray and discard transitions.
* UBUF length clamp and invalid user range.
* Four concurrent independent iterators.
* All 36 native stages and injected failures.

Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT with lockdep configurations run
seven cases. Fallback and C-only configurations run six behavior cases.

ABI behavior
------------

The 11 production entries keep their original export classes:

* Nine entries remain ordinary exports.
* ``import_ubuf()`` remains GPL-only.
* ``iov_iter_restore()`` remains GPL-only and restricted to
  ``vmw_vsock_virtio_transport_common``.

The 21 helpers, five Rust test controls, C test controls, and KUnit suite
remain unexported. The automatic Rust GPL exporter skips all 11 production
entries so the retained C export annotations define the exact classes.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The iterator, I/O vector, kernel vector, block vector, folio-queue, or
  xarray layout changes.
* Iterator type values, direction values, or ``MAX_RW_COUNT`` semantics
  change.
* User-address admission, length clamping, or ``EFAULT`` behavior changes.
* Vector segment, folio-queue slot, or exact-end pointer semantics change.
* Advance, revert, completion, or restore ordering changes.
* A production entry changes export class or module restriction.
* An unexported helper or test symbol becomes exported.
* A helper starts forwarding a production entry to C.

Validation record
-----------------

The package passed the following validation on 2026-12-10.

* Native, Fallback, C-only, KASAN, KCSAN, MGLRU, PREEMPT_RT with lockdep,
  adjacent, and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 94 cases with no failures or skips.
* Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed seven cases on SMP1 and
  seven cases on SMP4.
* Fallback and C-only passed six behavior cases on SMP1 and six behavior
  cases on SMP4.
* The adjacent upstream ``iov_iter`` suite passed 17 cases on SMP1 and 17
  cases on SMP4.
* Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.
* Native ``rust/kernel.o`` defines all 11 production entries.
  ``lib/iov_iter.o`` defines the 21 helpers and has no package production
  body.
* Native and Production ``Module.symvers`` preserve the nine ordinary,
  one GPL, and one for-modules export records.
* The production image contains no package test object or test control.
* A proprietary module uses the ordinary entries, a GPL module uses
  ``import_ubuf()``, and a module named
  ``vmw_vsock_virtio_transport_common`` uses ``iov_iter_restore()``.
  All three load with test selectors disabled.
* Reverse disassembly shows that native entries call the narrow helpers and
  do not forward to a same-name C body.
* Rustfmt, Clippy, Rustdoc, changed-line clang-format, Sphinx, and
  ``git diff --check`` pass. Strict checkpatch reports zero errors and
  warnings with the retained ``BUG()`` invariants and file-path notices
  ignored. ``MAINTAINERS`` covers the new files.
