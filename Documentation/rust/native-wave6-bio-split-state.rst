.. SPDX-License-Identifier: GPL-2.0

Native BIO split state
======================

Scope
-----

This package moves BIO split-boundary selection, segment accounting, discard
and write-zeroes limits, zone-append validation, split allocation, completion
chaining, tracing, throttling, and submission into native Rust. It is the
second production package in Stage L of Wave 6.

The package adds ``CONFIG_RUST_BIO_SPLIT_STATE`` as a Rust suboption. The
option depends on the native BIO block lifecycle and BIO vector packages. The
complete C implementation remains available when the option is disabled or
Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``bio_submit_split_bioset()``.
* ``bio_split_io_at()``.
* ``bio_split_to_limits()``.
* ``__bio_split_to_limits()``.
* ``bio_split_discard()``.
* ``bio_split_rw()``.
* ``bio_split_zone_append()``.
* ``bio_split_write_zeroes()``.

Rust owns queue chunk and atomic-write boundaries, logical and physical block
alignment, vector alignment, scatter-gather gaps, segment and byte limits,
discard alignment and secure erase, write-zeroes limits, zone-append rejection,
split allocation, chaining, trace selection, fault injection, throttling,
dispatch, and completion handoff.

The existing native ``bio_block_lifecycle`` package continues to own
``bio_split()``. This package uses five crate-internal bridges to that state:
split allocation, completion chaining, status completion, operation lookup,
and sector-count lookup.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The BIO, BIO vector, block-vector iterator, queue-limit, device, queue,
  BIO-set, crypto, integrity, trace, and throttle layouts.
* Block-vector cursor traversal, physical-address lookup, maximum segment-size
  selection, and scatter-gather gap testing.
* Split allocation, completion chaining, tracing, throttle admission, and
  no-account submission primitives.
* BIO error conversion and no-I/O allocation flags.
* The complete C fallback.

The package uses 21 narrow C helpers. Each helper exposes one layout access,
field operation, vector calculation, allocation mode, trace operation, or
dispatch primitive. A helper must not select a split boundary or forward a
production entry to C.

Boundary and segment calculation
--------------------------------

Read and write BIOs use the smaller of the queue maximum, the active atomic
boundary, and the remaining logical or physical boundary. Rust uses the
atomic-write maximum for atomic requests, write-zeroes maximum for write-zeroes
BIOs, and the ordinary maximum for other operations.

Rust traverses the vector-backed iterator and accumulates segment and byte
counts. It rejects vector offsets or lengths that violate DMA or crypto
alignment masks. It stops at unsupported scatter-gather gaps. It rounds a
split length down to the active write granularity or logical block size.

Atomic BIOs cannot be split. A split required by a no-wait BIO returns
``-EAGAIN``. A zero aligned split length returns ``-EINVAL``. These failures
retain the C error contracts and completion behavior.

Special operations
------------------

Discard and secure-erase BIOs use the operation-specific maximum, logical
block limit, and discard granularity. Rust rounds the maximum down to the
granted discard granularity and aligns the split position from the device
discard alignment.

Write-zeroes BIOs use the normal maximum I/O size and publish a zero segment
count when the BIO fits. Zone-append BIOs are checked against the zone-append
maximum and are never split. A positive zone-append split result is converted
to ``-EINVAL``.

Submission state
----------------

When a split is required, Rust allocates the leading BIO from the supplied
BIO set. An allocation error completes the parent BIO with the converted block
status and returns a null pointer.

On success, Rust chains the leading BIO to the parent, traces the split, and
checks the zone plugging state. A configured BIO fault completes the parent
with an I/O error. Otherwise, throttle admission selects whether the parent
goes directly to no-account submission. The caller submits the returned
leading BIO.

Failure behavior
----------------

The native test controls observe 23 state-machine stages. Each stage can
simulate an ``EAGAIN`` failure and record whether the production path reached
it. The stage counters cover iterator, alignment, gap, fit, segment, atomic,
no-wait, publish, allocation, chain, trace, fault, throttle, and operation
dispatch transitions.

Focused tests
-------------

``CONFIG_BIO_SPLIT_STATE_KUNIT_TEST`` adds the ``bio_split_state`` suite. The
behavior cases run with the native Rust and C implementations.

The suite covers:

* Queue-limit fitting and segment limits.
* Vector alignment, scatter-gather gaps, and atomic boundaries.
* Discard, secure erase, write-zeroes, and zone-append behavior.
* Operation dispatch and device-limit lookup.
* Split allocation, parent completion chaining, and leading BIO submission.
* Four concurrent workers with 64 boundary calculations each.
* Native failure injection and stage observation.

Native, KASAN, KCSAN, and PREEMPT_RT with lockdep configurations run 11 cases.
Fallback and C-only configurations run nine behavior cases.

SMP4 adjacent runs pass ``bio_block_lifecycle`` with ten cases,
``bio_request_state`` with five cases, ``bio_vector_state`` with eight cases,
and ``bio_split_state`` with 11 cases. SMP1 passes the same suites except that
the two-CPU request-state case skips by design.

ABI behavior
------------

The eight production entries keep these export classes:

* ``bio_split_to_limits()`` remains an ordinary export.
* ``bio_submit_split_bioset()`` and ``bio_split_io_at()`` remain GPL-only
  exports.
* The remaining five entries remain unexported.

The 21 helpers, five lifecycle bridges, five Rust test controls, C test
controls, and KUnit suite remain unexported. The automatic Rust GPL exporter
skips all exported production entries so the retained C export annotations
define the exact classes.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The BIO, vector, iterator, queue-limit, device, queue, BIO-set, crypto,
  integrity, trace, or throttle layout changes.
* Chunk, atomic, logical, physical, DMA, crypto, or discard alignment changes.
* Vector traversal, gap detection, segment accounting, or maximum-size
  selection changes.
* Discard, secure erase, write-zeroes, or zone-append behavior changes.
* Split allocation, chaining, tracing, throttling, dispatch, or completion
  order changes.
* A production entry changes export class or module restriction.
* An unexported helper or test symbol becomes exported.
* A helper starts forwarding a production entry to C.

Validation record
-----------------

The package passed the following validation on 2026-12-12.

* Native, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, and
  Production passed ``LLVM=1 W=1`` builds.
* Native, KASAN, KCSAN, and PREEMPT_RT passed 11 focused cases on SMP1 and
  SMP4. Fallback and C-only passed nine behavior cases on SMP1 and SMP4.
* Diagnostic runs reported no KASAN, KCSAN, lockdep, RCU, or atomic-sleep
  failure for the package.
* The adjacent BIO lifecycle, request-state, vector, and split suites passed
  the cases listed above.
* Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.
* Native ``rust/kernel.o`` defines all eight production entries.
  ``block/blk-merge.o`` has no package production body.
* Native and Production ``Module.symvers`` preserve the one ordinary, two GPL,
  and five unexported classifications.
* The Production image contains no package test object or test control.
* Proprietary and GPL modules load all exported entries. A negative module
  selects all five unexported entries and fails at modpost.
* Reverse disassembly shows that native entries call narrow helpers and do not
  forward to a same-name C body.
* Rustfmt, Clippy, Rustdoc, changed-line clang-format, Sphinx, and
  ``git diff --check`` pass. Strict checkpatch reports zero errors, warnings,
  and checks. ``MAINTAINERS`` covers the new files.
