.. SPDX-License-Identifier: GPL-2.0

Native block-mq tag state
=========================

Scope
-----

This package moves block-mq tag allocation, reservation, shared-queue active
state, and driver-tag selection into native Rust. It is the fifth package in
Stage L of Wave 6.

The package adds ``CONFIG_RUST_BLOCK_MQ_TAG_STATE`` as a Rust suboption. The
option depends on the Rust and block layers. The complete C implementation
remains available when the option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``__blk_mq_tag_busy()``.
* ``blk_mq_tag_wakeup_all()``.
* ``__blk_mq_tag_idle()``.
* ``blk_mq_get_tags()``.
* ``blk_mq_get_tag()``.
* ``blk_mq_put_tag()``.
* ``blk_mq_put_tags()``.
* ``blk_mq_tag_resize_shared_tags()``.
* ``blk_mq_tag_update_sched_shared_tags()``.
* ``blk_mq_unique_tag()``.
* ``__blk_mq_alloc_driver_tag()``.

Rust owns active-user transitions, wake-batch recalculation selection, ordinary
and reserved tag selection, batch allocation, tag release, wait-loop ordering,
queue remapping, inactive-tag rollback, shared resize transitions, unique-tag
encoding, and driver-tag admission.

C retains tag-map and sbitmap storage, allocation and clear operations, tag-map
initialization and iteration, locks, waitqueue primitives, queue dispatch,
scheduler queue mapping, active-request accounting, tracing, and the complete
fallback.

The package uses 21 narrow C helpers. Each helper exposes one layout or static
inline access, bit operation, lock operation, wait primitive, queue dispatch
operation, trace event, or error conversion. A helper must not choose reserved
or ordinary tags, run the tag wait loop, or forward a production entry to C.

Reservation and allocation
--------------------------

Rust selects the reserved map when ``BLK_MQ_REQ_RESERVED`` is set and rejects a
reserved request when the map has no reserved tags.

Ordinary allocation adjusts the returned bit by ``nr_reserved_tags``. Rust
rejects ``BLK_MQ_REQ_NOWAIT`` after the first failed allocation. Batch
allocation is limited to ordinary tags and returns zero for shallow, reserved,
or queue-shared allocation data.

Rust selects driver tags from the driver map or the reserved map according to
the scheduler internal tag. Queue-sharing activity starts before the first
driver-tag attempt. A successful driver-tag allocation publishes the request
tag and increments the retained active-request count.

Tag wait loop
-------------

Rust runs the hardware queue before each queue run and allocation retry. It
logs starvation before preparing the sbitmap wait state.

Rust rechecks allocation after preparation. If allocation still fails, it
schedules and finishes the wait. A remapped hardware queue selects the new tag
map. A changed map wakes the previous map once. Allocation returns no tag and
releases the acquired bit when the hardware queue becomes inactive.

Shared activity
---------------

Rust uses the first active transition to increment the shared user count.
Repeated activity does not increment the count. The last active transition
decrements the count and wakes ordinary-map waiters.

C recalculates ordinary and reserved wake batches while it holds the tag-map
lock. Rust preserves the original active/idle ordering and wake-map selection.

Resize and encoding
-------------------

Rust subtracts the tag-set reserved count from both shared resize operations.
The operations retain the original unsigned arithmetic.

Unique-tag encoding combines the hardware-queue number in the upper bits and
the request tag in the lower 16 bits.

Failure behavior
----------------

The native test controls observe ten production stages. The stages cover
shared activity, idle transition, batch allocation, single allocation, single
and batch release, resize, driver-tag allocation, unique-tag encoding, and
wakeup.

The suite can simulate one failure at entry-safe stages. It checks the failure
result, failure count, and immediate recovery. A deterministic wait mode runs
the complete blocking allocation path without dispatching a test hardware
queue.

Focused tests
-------------

``CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST`` adds the ``blk_mq_tag_state`` suite.
The behavior cases run with either the C or Rust implementation.

The suite covers:

* Ordinary, reserved, exhausted, and no-wait single-tag allocation.
* Ordinary batch allocation and release.
* Shared active/idle transitions and wake-batch recalculation.
* Shared and scheduler-shared resize.
* Ordinary and reserved driver-tag allocation.
* Unique-tag encoding.
* Four workers with distinct shared hardware queues and 256 allocation cycles
  each.
* Native failure injection and deterministic wait wakeup.

Native configurations run nine cases. Fallback and C-only configurations run
seven behavior cases.

ABI behavior
------------

``blk_mq_unique_tag()`` remains an ordinary export. The other ten production
entries remain unexported.

The 21 helpers, six Rust test controls, and KUnit suite remain unexported. The
automatic Rust exporter skips the production entries so the retained C export
annotations define the exact classes.

Review conditions
-----------------

Reopen the package if any of these conditions changes:

* A tag-map, sbitmap, hardware-queue, software-queue, request, or tag-set
  layout changes.
* Reserved or ordinary tag offset arithmetic changes.
* Batch admission, shallow allocation, or queue-sharing rejection changes.
* Wait preparation, queue run, remap, starvation trace, or inactive rollback
  order changes.
* Active/idle state, user count, wake-batch, or wake-all order changes.
* Shared resize arithmetic or unique-tag bit assignment changes.
* A production entry changes export class or module restriction.
* A helper starts selecting tag state or forwarding a production entry to C.
