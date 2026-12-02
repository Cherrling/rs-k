.. SPDX-License-Identifier: GPL-2.0

Native folio migration
======================

Introduction
------------

``CONFIG_RUST_FOLIO_MIGRATION`` selects native Rust for folio migration.
Rust directly defines the production ``migrate_pages()`` entry and owns the
migration retry, batching, move, and rollback state machine.

The native build excludes the C implementation of ``migrate_pages()`` and the
C batch and move helpers. C retains the shared layouts and low-level
transactions that cannot be expressed without its page-table, reverse-map,
allocation, filesystem, and hugetlb contracts.

Ownership boundary
------------------

Rust owns these decisions:

* Hugetlb and ordinary-folio retry passes.
* Batch page limits and list partitioning.
* Synchronous retry after an asynchronous pass.
* Source and destination folio lock policy.
* Migration mode checks for asynchronous and synchronous-light operation.
* Writeback rejection and wait policy.
* ``PF_MEMALLOC`` blocking rejection.
* Reverse-map unmap selection for mapped folios.
* ``anon_vma`` reference lifetime.
* Destination ``migrate_info`` encoding and decoding.
* Deferred-split state recording and destination requeue.
* LRU publication order for migrated destinations.
* Migration PTE replacement and restore order.
* Source and destination unlock and release order.
* Source isolation, LRU, and node-state cleanup.
* Permanent failure, retry failure, and memory-shortage handling.
* Page, THP, split, success, and failure statistics.
* Migration trace arguments and vmstat event delivery order.
* Final return-list repair and success result.

C retains these primitives:

* Folio, page, list, ``anon_vma``, address-space, page-table, and callback
  layouts.
* Folio locks, flags, references, and writeback waits.
* List mutation.
* Reverse-map and migration-PTE transactions.
* Movable-operations callbacks.
* Allocation, release, filesystem move, and hugepage callbacks.
* Hugetlb mapping serialization and state transfer.
* VM statistics, trace-point delivery, and diagnostics.
* The complete fallback implementation.

The helper ABI is in ``include/linux/folio-migration-rust.h``.

Outer list state
----------------

``migrate_pages()`` first processes hugetlb folios with the native retry
state. It then partitions the remaining list so that one batch does not
exceed the architecture migration limit.

An asynchronous request uses the full retry budget for that batch. A
synchronous request first uses the shorter asynchronous retry budget. Folios
that remain are retried one at a time with the synchronous budget. Large
folios that need splitting move to a separate list and receive one
asynchronous migration attempt.

Every public return path restores permanent failures to the caller's list.
The result is zero when that list is empty, even if a large folio was split
before its pieces migrated.

Ordinary folio unmap state
--------------------------

For each ordinary folio, Rust allocates a destination and applies this order:

1. Try the source lock.
2. Select blocking lock behavior from migration mode, uptodate state, and
   ``PF_MEMALLOC``.
3. Reject writeback unless the mode permits waiting.
4. Take the ``anon_vma`` reference before reverse mappings can disappear.
5. Lock the destination.
6. Handle movable-operations folios.
7. Reject unmapped private-buffer folios after the original cleanup attempt.
8. Replace mapped PTEs with migration entries.
9. Record the mapped and mlocked state for the move phase.

A failed unmap restores migration PTEs and the ``anon_vma`` reference. It
restores the source lock, destination lock, and isolation reference. A
``-EAGAIN`` failure leaves the source on the retry list. A permanent failure
returns the source to the caller's failure list.

Ordinary folio move state
-------------------------

Rust decodes the destination state and preserves the destination's former
list position for a retry. A movable-operations failure uses the original
terminal cleanup path. Other move failures use this order:

1. Keep the source on the retry list for ``-EAGAIN``.
2. Restore the destination to its former list position.
3. Encode the state again for the next pass.
4. Restore migration PTEs and release both folios for permanent failure.

On success, Rust restores deferred-split state, publishes the destination to
the LRU, drains mlocked folios, replaces migration PTEs, unlocks and releases
the destination, then unlocks and releases the source. The source isolation
accounting runs before the source reference is dropped.

Hugetlb migration
-----------------

Rust also owns the hugetlb per-folio state. It handles the final-reference
case, force-lock policy, subpool and mapping checks, anonymous
``anon_vma`` lifetime, shared-mapping serialization, migration PTE removal,
state transfer, and destination release.

C supplies the hugetlb mapping lock, reverse-map transaction, PTEs,
allocation callbacks, and state-transfer primitive.

Statistics and diagnostics
--------------------------

Rust owns the six migration counters and all retry accounting. At completion,
Rust emits the five migration vmstat events and the final trace event in the
same order as the C implementation.

Rust calls the original batch-mode warning and anonymous mapping invariant
through narrow diagnostic helpers.

Focused KUnit
-------------

``CONFIG_FOLIO_MIGRATION_KUNIT_TEST`` enables
``lib/tests/test_folio_migration.c``.

Native runs seven cases:

* An empty migration list.
* Synchronous migration of a real anonymous mapping.
* Asynchronous migration of a real anonymous mapping.
* A source-lock failure injection that retries and succeeds.
* A destination-allocation failure with source restoration.
* A move failure with PTE, list, and destination rollback.
* Four workers that migrate distinct anonymous mappings concurrently.

Fallback and C-only builds run four behavior cases. They do not run the
native failure-injection cases.

Validation
----------

Native focused KUnit passed 7 of 7 cases at SMP1 and SMP4. Fallback and
C-only configurations passed 4 of 4 behavior cases at both CPU counts.
Native KASAN and PREEMPT_RT lockdep configurations passed all seven cases at
SMP1 and SMP4.

Native, fallback, and C-only production boots reached the expected
missing-root-filesystem panic. The focused boots reported no failed case,
BUG, warning, KASAN report, lockdep complaint, or Oops.

Native ``rust/kernel.o`` defines ``migrate_pages()``. Native
``mm/migrate.o`` leaves it undefined. Fallback and C-only ``mm/migrate.o``
define it. No ``rust_helper_folio_mig_*`` symbol appears in
``vmlinux.symvers``. The three focused-test entry points are GPL-only and
test-gated.

Risk and reopening conditions
-----------------------------

A wrong migration state can free a folio still referenced by a PTE, restore a
migration entry to the wrong folio, leak or double-drop an ``anon_vma``,
corrupt an LRU or failure list, lose deferred-split state, or report incorrect
migration statistics.

Reopen this boundary if folio migration modes, retry limits, batch limits,
``migrate_info`` encoding, list repair, migration PTE transitions, deferred
split state, hugetlb mapping rules, allocation callbacks, trace signatures,
or vmstat events change.
