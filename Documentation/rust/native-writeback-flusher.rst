.. SPDX-License-Identifier: GPL-2.0-only

Native writeback dirty-inode selection
======================================

Introduction
------------

``CONFIG_RUST_WRITEBACK_FLUSHER`` selects native Rust for writeback flusher
queue selection. Rust directly defines
``rust_wb_queue_io_core()``. The static C ``queue_io()`` entry remains a thin
wrapper that creates the temporary list and calls the Rust core.

Rust owns these decisions:

* Splice parked inodes from ``b_more_io`` ahead of the active I/O queue.
* Select expired inodes from the oldest end of ``b_dirty``.
* Compare inode dirty timestamps with the requested expiration boundary.
* Mark selected inodes as queued for synchronization.
* Select expired timestamp-only inodes from ``b_dirty_time``.
* Group selected inodes by superblock.
* Update the writeback object's dirty-I/O population state.
* Emit the writeback queue trace after queue construction.

Retained C boundary
-------------------

C retains these layouts and primitives:

* ``struct bdi_writeback`` and ``struct inode`` layouts.
* Intrusive list operations and the writeback list lock.
* Inode state bits, inode locks, and dirty timestamp comparisons.
* Superblock classification and dirty-I/O accounting.
* Work construction, work execution, page and inode writeback, completion,
  plugging, and scheduling.
* Tracepoint definitions and the complete C fallback.

The Rust core does not replace ``wb_writeback()``, ``writeback_sb_inodes()``,
or the filesystem writeback callbacks. It replaces the dirty-inode queue
selection state machine that feeds those C execution paths.

Expired inode selection
-----------------------

The temporary list starts empty. Rust examines the tail of each delaying
queue because that position contains the oldest inode. An inode with a
timestamp after the boundary stops the scan. This preserves the queue's
oldest-first ordering.

For each expired inode, Rust takes the inode lock, moves the intrusive I/O
node to the temporary list, sets ``I_SYNC_QUEUED``, and releases the inode
lock. Block-device superblocks do not affect superblock grouping.

If selected inodes do not span superblocks, Rust splices the temporary list
directly to the active I/O queue. If they span superblocks, Rust scans the
temporary list from newest to oldest. It moves each matching superblock group
to the dispatch queue as one contiguous run.

Timestamp-only inodes
---------------------

The periodic path uses ``jiffies`` minus the configured dirty-time expiration
interval. The explicit synchronization path uses the caller's dirty boundary.
Rust chooses the branch from the work's ``for_sync`` state. C supplies the
dirty-time cutoff because it owns jiffies and configuration arithmetic.

If Rust selects at least one inode from either queue, it invokes the C
dirty-I/O population helper. The helper sets ``WB_has_dirty_io`` and updates
the BDI write-bandwidth total.

Focused KUnit
-------------

``CONFIG_WRITEBACK_FLUSHER_KUNIT_TEST`` adds seven cases:

* Expiration-boundary selection, oldest-first order, and dirty state updates.
* ``b_more_io`` precedence over existing and newly selected I/O inodes.
* Multi-superblock grouping with no repeated group.
* Periodic dirty-time expiration.
* Explicit synchronization dirty-time boundaries.
* Future timestamps leave queues and inode state unchanged.
* Four concurrent writeback objects complete independent queue operations.

The tests use real shmem inodes, real inode state and spinlocks, and the
production queue wrapper. Temporary superblock objects exercise only the
superblock grouping decision.

Validation
----------

====================  ==========================  =============  =============
Configuration         Features                    SMP4           SMP1
====================  ==========================  =============  =============
Native                PREEMPT_RT, Rust selector    7 of 7         7 of 7
C fallback            Rust enabled, C selector     7 of 7         7 of 7
C-only                ``CONFIG_RUST=n``            7 of 7         7 of 7
Lockdep               PROVE_LOCKING                7 of 7         7 of 7
KASAN                 Generic inline KASAN         7 of 7         7 of 7
====================  ==========================  =============  =============

Adjacent ``filemap_page_cache``, ``folio_writeback``, and
``filemap_readahead`` suites cover the dirty folio and page-cache transitions
that produce writeback candidates. The full native KUnit run covers unrelated
kernel subsystems without regression.

Native ``fs/fs-writeback.o`` retains the static ``queue_io()`` wrapper and
imports the Rust core. Native ``rust/kernel.o`` defines the core. Fallback and
C-only objects retain the complete C selector and have no Rust core import.
The Rust core has no module export. Existing writeback public entries retain
their original export classes.

Rustfmt, production Clippy, Rustdoc, focused Sphinx generation, focused
``W=1``, clang-format, strict checkpatch, and ``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong timestamp boundary can starve old dirty data or write new data too
early. A wrong list direction can invert oldest-first ordering. A missed
``I_SYNC_QUEUED`` transition can let redirty paths race the flusher. Broken
superblock grouping can reduce writeback locality. A missed dirty-I/O update
can hide pending work from the BDI.

Reopen this boundary if the writeback object, inode list, inode state,
dirty timestamp, superblock classification, queue trace, dirty-I/O
accounting, or ``queue_io()`` caller contract changes.
