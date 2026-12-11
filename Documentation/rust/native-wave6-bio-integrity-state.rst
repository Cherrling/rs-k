.. SPDX-License-Identifier: GPL-2.0

Native BIO integrity state
==========================

Scope
-----

This package moves BIO integrity action selection, payload allocation and
attachment, metadata mapping, iterator progression, cloning, deferred
completion, and filesystem payloads into native Rust. It is the third
production package in Stage L of Wave 6.

The package adds ``CONFIG_RUST_BIO_INTEGRITY_STATE`` as a Rust suboption. The
option depends on block integrity support and the native BIO block lifecycle
and BIO vector packages. The complete C implementation remains available when
the option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``__bio_integrity_action()``.
* ``bio_integrity_alloc_buf()`` and ``bio_integrity_free_buf()``.
* ``bio_integrity_setup_default()``.
* ``bio_integrity_free()`` and ``bio_integrity_init()``.
* ``bio_integrity_alloc()`` and ``bio_integrity_add_page()``.
* ``bio_integrity_map_user()`` and ``bio_integrity_map_iter()``.
* ``bio_integrity_unmap_user()``.
* ``bio_integrity_advance()`` and ``bio_integrity_trim()``.
* ``bio_integrity_clone()``.
* ``bio_integrity_prep()`` and ``__bio_integrity_endio()``.
* ``blk_flush_integrity()``.
* ``fs_bio_integrity_alloc()`` and ``fs_bio_integrity_free()``.
* ``fs_bio_integrity_generate()`` and ``fs_bio_integrity_verify()``.

Rust owns operation action masks, crypto rejection, payload buffer selection
and zeroing, payload and vector attachment, metadata page merge and capacity
selection, scatter-gather gap rejection, user iterator truncation, bounce
buffer ownership, seed and check flags, advancement and trimming, clone flags,
write generation selection, read verification scheduling, completion, and
filesystem payload lifetime.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The BIO, BIO vector, block-vector iterator, page, device, queue,
  queue-limit, integrity profile, payload, user iterator, and metadata
  layouts.
* T10 checksum generation and verification.
* User page extraction, physical-page coalescing, pin release, and bounce
  buffer copying.
* Flexible payload allocation, metadata buffer pools, filesystem payload
  pools, and deferred verification workqueue delivery.
* The complete C fallback.

The package uses 44 narrow C helpers. Each helper exposes one layout access,
field operation, page or vector operation, extraction operation, memory-pool
operation, workqueue operation, or error conversion. A helper must not select
an integrity action, map or clone a payload, advance or trim a payload, choose
verification order, or forward a production entry to C.

Action selection
----------------

Rust rejects integrity preparation when a BIO already has a crypto context.
Read actions select buffer allocation and checks unless verification is
disabled. Complete tuple offload can avoid a block-layer buffer when
verification or generation is disabled.

Write and zone-append actions ignore empty flush-like BIOs. When generation is
disabled, Rust allocates and optionally zeroes metadata unless complete tuple
offload is available. When metadata exceeds the tuple size, Rust requests a
zeroed buffer and checks. Other writes select a buffer and checks.

Payload and mapping state
-------------------------

Rust initializes payload size, vector count, flags, and seed. It attaches a
payload to a BIO only after initialization succeeds. The flexible payload
allocation retains the existing error-pointer contract, and buffer allocation
uses the existing metadata memory pool when normal allocation fails.

Metadata pages merge only when their zone-device mapping is compatible. A page
is appended only when the payload and queue segment limits permit it and no
scatter-gather gap exists. The payload vector count and metadata size are
published together after admission.

User metadata mapping validates the BIO state, hardware sector limit, page
count, vector alignment, and iterator flags. C extracts and pins or adopts the
iterator pages. Rust selects direct vectors or a kernel bounce buffer, copies
the extracted vector, releases original pins when ownership moves to the
bounce buffer, records P2P no-merge state, and restores ownership on every
error path.

Advancing and cloning
---------------------

Advancement converts completed data sectors into integrity intervals and
metadata bytes. Rust updates the payload seed and advances the payload vector
iterator. Trimming derives the metadata size from the remaining BIO sectors.

Cloning allocates an empty payload in the destination BIO and shares the source
vector, iterator, clone-safe flags, and application tag. It does not duplicate
the source vector storage.

Completion state
----------------

Block-owned writes generate metadata before submission when check flags are
active. Reads without metadata store the original data iterator for deferred
verification. A successful read with check flags queues verification on the
retained integrity workqueue. Other completions release the block-owned
payload before the normal BIO completion continues.

Filesystem payloads use a retained slab pool. Rust selects the action,
initializes the embedded payload, allocates and zeroes metadata, records check
flags, generates metadata when needed, resets the payload iterator for
verification, and releases the filesystem payload state.

Failure behavior
----------------

The native test controls observe 20 state-machine stages. Each stage can
simulate an allocation failure and record whether the production path reached
it. The stage counters cover action, allocation, buffer, default flags, free,
init, page addition, user mapping, metadata mapping, unmap, advance, trim,
clone, auto preparation, completion, flush, filesystem allocation and free,
generation, and verification transitions.

Focused tests
-------------

``CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST`` adds the ``bio_integrity_state``
suite. The behavior cases run with the native Rust and C implementations.

The suite covers:

* Integrity action selection for reads, writes, flush-like BIOs, disabled
  checks, disabled generation, and tuple offload.
* Payload allocation, metadata page addition, trimming, advancement, and free.
* Default seed and check flags.
* User metadata descriptor mapping and seed progression.
* Payload cloning and shared vector state.
* Automatic payload preparation and completion cleanup.
* Filesystem payload allocation, generation selection, free, and verification.
* Four concurrent workers with 64 payload-state iterations each.
* Native failure injection and stage observation.

Native, KASAN, KCSAN, and PREEMPT_RT with lockdep configurations run 10 cases.
Fallback and C-only configurations run eight behavior cases.

SMP4 adjacent runs pass ``bio_block_lifecycle`` with ten cases,
``bio_request_state`` with five cases, ``bio_vector_state`` with eight cases,
``bio_split_state`` with 11 cases, and ``bio_integrity_state`` with ten cases.
SMP1 passes the same suites except that the two-CPU request-state case skips by
design.

ABI behavior
------------

The 21 production entries keep these export classes:

* ``bio_integrity_alloc()``, ``bio_integrity_add_page()``,
  ``bio_integrity_trim()``, and ``bio_integrity_prep()`` remain ordinary
  exports.
* ``__bio_integrity_action()`` and ``fs_bio_integrity_generate()`` remain
  GPL-only exports.
* The remaining 15 entries remain unexported.

The 44 helpers, five Rust test controls, C test controls, and KUnit suite
remain unexported. The automatic Rust exporter skips all exported production
entries so the retained C export annotations define the exact classes.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The BIO, vector, iterator, page, device, queue, integrity profile, payload,
  user metadata, or memory-pool layout changes.
* Action selection, tuple offload, metadata sizing, seed, or check flags
  change.
* Vector merge, gap, capacity, alignment, P2P, or bounce-buffer behavior
  changes.
* T10 generation, verification, workqueue, or completion order changes.
* Clone, advance, trim, unmap, or payload release ownership changes.
* A production entry changes export class or module restriction.
* An unexported helper or test symbol becomes exported.
* A helper starts selecting integrity state or forwarding a production entry to
  C.

Validation record
-----------------

The package passed the following validation on 2026-12-12.

* Native, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, and
  Production passed ``LLVM=1 W=1`` builds.
* Native, KASAN, KCSAN, and PREEMPT_RT passed ten focused cases on SMP1 and
  SMP4. Fallback and C-only passed eight behavior cases on SMP1 and SMP4.
* Diagnostic runs reported no KASAN, KCSAN, lockdep, RCU, or atomic-sleep
  failure for the package.
* The adjacent BIO lifecycle, request-state, vector, split, and integrity
  suites passed the cases listed above.
* Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.
* Production ``rust/kernel.o`` defines all 21 production entries.
* Production ``Module.symvers`` preserves the four ordinary, two GPL-only, and
  15 unexported classifications.
* The Production image contains no package test object or test control.
* Ordinary and GPL modules load all exported entries. A negative module
  selects all 15 unexported entries and fails at modpost.
* Rustfmt, Clippy, Rustdoc, changed-line clang-format, and
  ``git diff --check`` pass. Strict checkpatch reports zero errors, warnings,
  and checks. ``MAINTAINERS`` covers the new files.
