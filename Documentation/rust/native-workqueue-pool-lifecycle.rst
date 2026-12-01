.. SPDX-License-Identifier: GPL-2.0

Native unbound worker-pool lifecycle
====================================

Status and scope
----------------

``CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE`` selects native Rust for
``get_unbound_pool()`` and ``put_unbound_pool()``. The native build maps the
existing internal C call sites directly to the Rust entries. It excludes both
C definitions. The complete C implementation remains available when this
option is disabled.

Rust owns these production decisions:

* Attribute hashing and matching-pool reuse.
* NUMA-node selection from the requested CPU mask.
* New-pool allocation, initialization, and partial-create rollback.
* Worker-pool ID assignment and initial-worker creation.
* Hash publication and the final acquired result.
* Reference-count transition and final-release detection.
* Pool sanity validation and removal from the ID and hash indexes.
* Manager acquisition and idle-worker draining.
* Worker detachment, reaping, timer synchronization, and RCU handoff.

C retains the ``worker_pool`` and ``worker`` layouts, hash traversal,
allocators, raw locks, mutexes, timers, RCU, worker creation, worker
attachment, and the complete fallback implementation.

Acquisition state machine
-------------------------

Rust starts by validating that the caller holds ``wq_pool_mutex``. It then
hashes the attributes and searches the unbound-pool hash. A matching pool
returns immediately after Rust increments its reference count.

For a new pool, Rust selects the NUMA node and calls the C allocation helper.
The allocation helper returns zeroed storage. Initialization creates the pool
attributes, locks, lists, timers, ID allocator, and initial reference.

Rust copies the requested attributes, clears workqueue-only fields, allocates
the pool ID, and creates the initial worker while the pool is private. Only a
fully initialized pool is added to the hash.

Each failure after pool allocation enters the same native Rust release path.
Rust removes the pool ID and initialized state before it drains workers. This
keeps create rollback and normal last-reference teardown on one implementation.

Release state machine
---------------------

Rust decrements the reference count first. A nonzero result returns without
changing pool discovery state.

The last reference validates that the pool is unbound and has no queued work.
Rust removes the pool from the ID and hash indexes. It then coordinates with
any existing manager until Rust owns the manager role.

Under the manager locks, Rust moves every idle worker to a local cull list. It
validates the worker counts, detaches all dying workers, releases the attach
mutex, and reaps the workers. Rust then synchronizes the idle, cull, and mayday
timers before it submits the pool for RCU release.

The cull list uses pinned Rust storage. Its self-referential links must not be
moved after initialization.

Focused KUnit
-------------

``CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST`` registers these cases:

* Create an unbound workqueue, run work, destroy it, and exercise release.
* Create two workqueues with matching attributes and exercise pool reuse.
* Allocate and destroy four workqueues from concurrent threads.
* Repeat workqueue allocation and destruction.
* Create and release a new pool through the real lifecycle boundary.
* Inject failures at entry and hashing.
* Inject failures at node selection, allocation, initialization, attribute
  copy, ID assignment, worker creation, and hash publication.

Native KASAN and lockdep builds run all eight cases. Fallback and C-only builds
run the five real workqueue and pool-lifecycle cases.

Validation record
-----------------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust lifecycle
     - 8 of 8
     - 8 of 8
   * - C fallback
     - Rust enabled, C lifecycle
     - 5 of 5
     - 5 of 5
   * - C-only
     - ``CONFIG_RUST=n``
     - 5 of 5
     - 5 of 5
   * - KASAN
     - Rust lifecycle
     - 8 of 8
     - 8 of 8
   * - Lockdep
     - PROVE_LOCKING
     - 8 of 8
     - 8 of 8
   * - PREEMPT_RT
     - Rust lifecycle and lockdep
     - 8 of 8
     - 8 of 8

Every focused run reached the expected missing-root-filesystem panic. The
KASAN runs produced no KASAN report. The lockdep and PREEMPT_RT runs produced
no lock dependency warning.

The production non-RT image disables
``WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST``. SMP4 and SMP1 startup reached the
expected missing-root-filesystem panic with KUnit disabled and no warning. The
production PREEMPT_RT workqueue and Rust targets build with ``W=1`` and no
warning.

The first focused run found a moved self-referential list head. The Rust
release path now keeps the cull list pinned until worker reaping completes.
The direct lifecycle test exposed and verified this correction.

Symbol inspection shows both Rust entries in native ``rust/kernel.o``.
Native ``kernel/workqueue.o`` has references and helper definitions but no
duplicate lifecycle definitions. Fallback and C-only builds retain both C
definitions. The production linked image contains no worker-pool test symbol.
Automatic Rust export metadata excludes the production and test entries.

Targeted Rustfmt, Clippy in production and KUnit configurations, Rustdoc,
focused Sphinx, strict checkpatch, changed-hunk clang-format, and
``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong attribute match can alias unrelated pools. A wrong NUMA decision can
place workers on the wrong node. An incomplete rollback can leak an ID,
worker, timer, or allocation. A missed manager handshake can deadlock worker
detachment. A wrong RCU handoff can expose a freed pool to work inspection
readers.

Reopen this boundary if pool attributes, hash or equality rules, NUMA pod
mapping, pool or worker layout, reference accounting, manager flags, worker
attachment, timer state, RCU release, or workqueue startup order changes.
