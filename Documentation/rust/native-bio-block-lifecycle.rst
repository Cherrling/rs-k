.. SPDX-License-Identifier: GPL-2.0-only

Native BIO block lifecycle
==========================

Introduction
------------

``CONFIG_RUST_BIO_BLOCK_LIFECYCLE`` selects native Rust for BIO allocation,
initialization, cloning, chaining, submission, synchronous waiting,
completion, splitting, and trimming. The option builds on the native Rust page
release, page allocation, page-cache, fault, fragment, and page-pool
boundaries.

Rust defines these fourteen production symbols with ordinary exports:

* ``bio_uninit()``
* ``bio_init()``
* ``bio_reset()``
* ``bio_chain()``
* ``bio_alloc_bioset()``
* ``bio_kmalloc()``
* ``bio_put()``
* ``bio_alloc_clone()``
* ``bio_init_clone()``
* ``submit_bio_wait()``
* ``bio_endio()``
* ``bio_split()``
* ``submit_bio_noacct()``
* ``submit_bio()``

Rust defines these four production symbols with GPL exports:

* ``bio_reuse()``
* ``blk_next_bio()``
* ``bio_await()``
* ``bio_trim()``

Rust also defines three internal entries:

* ``bio_free()``
* ``bio_chain_and_submit()``
* ``bio_submit_or_kill()``

These internal entries have no export metadata.

Ownership boundary
------------------

Rust owns these decisions:

* Per-CPU allocation-cache admission, pruning, and fallback selection.
* BIO and bvec allocation rollback across slab and mempool paths.
* Initialization, reset, reuse, clone, and protocol-context cleanup order.
* BIO reference and chained completion transitions.
* Allocation-cache and ordinary final-release selection.
* Return, chain, synchronous wait, and task-context completion callbacks.
* Operation, device, partition, crypto, integrity, flush, and zone validation.
* Read and write accounting, priority selection, throttling, and dispatch.
* Split arithmetic, trace inheritance, trimming, and integrity adjustment.

C retains these primitives:

* BIO, bvec, allocation-cache, BIO-set, request, and completion layouts.
* Slab, mempool, bvec, per-CPU storage, and kmemleak operations.
* Atomics, task state, interrupt state, preemption control, and completion.
* Block-device predicates and shared request-queue state primitives.
* Cgroup association, integrity, crypto, tracing, and accounting helpers.
* Driver dispatch, recursive submission collection, throttling, and request
  handling.
* The original ordinary and GPL export metadata.

The helper ABI is in ``include/linux/bio-block-lifecycle-rust.h``. The helpers
translate layouts, perform allocation and completion primitives, inspect
device or queue state, and dispatch validated BIOs. They do not define a
production BIO lifecycle entry.

Allocation and rollback
-----------------------

``bio_alloc_bioset()`` validates data BIO pool availability. It selects the
per-CPU cache only for inline-vector BIOs. An empty cache can splice completed
hardirq entries when its threshold is reached. Otherwise Rust tries the slab
with optimistic GFP flags.

Rust upgrades multi-vector requests to the slab's natural vector count. A bvec
failure frees the uninitialized BIO before fallback. When direct reclaim is
permitted, Rust punts blocked stacking I/O and tries the mempool. The mempool
bvec allocation follows the BIO allocation and rolls back the BIO on failure.

Initialization and cloning
--------------------------

Rust initializes operation, device, iterator, references, callback, vector,
pool, and protocol fields in ownership order. A reset preserves the allocated
bvec table and final count while rebuilding the reusable prefix. Reuse
preserves the callback, private state, vector count, and total payload size.

Clones share the source bvec table and iterator. Rust copies priorities,
stream, gap, bvec, and remapped state before cgroup, crypto, and integrity
cloning. A failed allocated clone releases the new BIO. A failed caller-owned
clone leaves the destination initialized and safe for ``bio_uninit()``.

References and completion
-------------------------

A chained BIO stores a Rust completion marker and raises the parent's remaining
count. ``bio_endio()`` drains remaining chain references before it invokes the
parent callback. The middle chain BIO is released before the parent is
examined.

``bio_put()`` decrements an elevated reference count first. The final release
either returns an eligible BIO to the current CPU cache or selects the bvec
and BIO final-free path. Task and hardirq contexts use separate cache lists.
Other contexts release directly.

Synchronous submission
----------------------

``bio_await()`` installs a stack completion and the Rust wait callback before
it invokes the supplied submit function. ``submit_bio_wait()`` returns the
final block status as an errno without consuming the caller's BIO reference.
A killable zeroing request completes through ``bio_endio()`` when a fatal
signal is pending.

Submission validation
---------------------

``submit_bio_noacct()`` owns every validation branch for NOWAIT, crypto
contexts, fault injection, read-only devices, end-of-device access, partition
remapping, flush operations, atomic writes, discard, secure erase, zone
append, write zeroes, zone management, and unsupported operations.

Valid BIOs enter throttling and recursive dispatch. ``submit_bio()`` performs
read and write accounting and task priority selection before it calls the
no-accounting entry.

Splitting, trimming, and reuse
------------------------------

``bio_split()`` rejects invalid sizes, zone append, and atomic writes. It
clones shared storage, trims integrity data, advances the remainder, clears
the old gap bit, and carries completion tracing to the new front BIO.

``bio_trim()`` validates atomic and sector bounds before it advances the
iterator, sets the new size, and trims integrity metadata. ``bio_reuse()``
preserves a completed payload for another operation while restoring its
original callback and private state.

Focused KUnit
-------------

``CONFIG_BIO_BLOCK_LIFECYCLE_KUNIT_TEST`` enables
``lib/tests/bio_block_lifecycle_kunit.c``. Native Rust runs ten cases.
Fallback and C-only configurations run eight cases. The cases cover:

* Inline, upgraded, maximum, and zero-vector allocation.
* Initialization, reset, reuse, and kmalloc rejection.
* Shared-bvec allocation and caller-owned cloning.
* Parent and child completion chaining.
* Stack-completion synchronous waiting.
* Split and trim arithmetic with shared storage.
* Four concurrent workers using the per-CPU cache.
* Read submission through the loop block driver.
* Injected submit, slab, bvec, and mempool failures.

The test-only failure state matches the task that armed it. Background
submission cannot consume an injected failure.

Validation
----------

Native, PREEMPT_RT with lockdep, and DEBUG_VFS with PREEMPT_RT passed SMP1 and
SMP4 with ten of ten cases. Fallback, C-only, and KASAN with lockdep passed
SMP1 and SMP4 with eight of eight cases.

Native ``rust/kernel.o`` defines all eighteen exported entries and all three
internal entries. Native ``block/bio.o`` and ``block/blk-core.o`` define none
of them. Fallback and C-only objects retain all eighteen production entries.
Native ``Module.symvers`` contains fourteen ordinary exports, four GPL
exports, and no private exports.

External GPL and non-GPL modules linked the expected public entries. Both
license classes rejected all three internal entries. Reverse disassembly shows
the Rust allocation, reference-release, completion, validation, and dispatch
paths.

Rustfmt, Clippy, Rustdoc, and focused Sphinx pass. Strict checkpatch and
``git diff --check`` are recorded in the coverage ledger.

Risk and reopening conditions
-----------------------------

A wrong allocation rollback can leak a slab or mempool object. A wrong cache
or reference transition can free a live BIO or return one while a device still
owns it. A wrong chain transition can complete a parent early. A wrong
submission predicate can dispatch an invalid operation or hide a supported
operation.

Reopen this boundary if BIO, bvec, BIO-set, completion, request, block-device,
or queue layouts change. Also reopen it for reference semantics, allocation
cache storage, task and interrupt context, cgroup or protocol contexts,
submission validation, or driver dispatch changes.
