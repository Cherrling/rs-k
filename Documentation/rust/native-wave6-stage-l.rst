.. SPDX-License-Identifier: GPL-2.0

Wave 6 stage L checkpoint
=========================

Scope
-----

Stage L moves BIO vector, split, integrity, request merge, block-mq tag, and
writeback work state into native Rust.

The stage contains six mandatory production packages. Each package defines
its selected production entries directly in Rust and retains a complete C
fallback and a C-only configuration.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - L1
     - ``bio-vector-state``
     - ``9234224d2bd5``
   * - L2
     - ``bio-split-state``
     - ``3bc0b4469846``
   * - L3
     - ``bio-integrity-state``
     - ``8268afaeaa5b``
   * - L4
     - ``request-merge-state``
     - ``d1895bba008f``
   * - L5
     - ``blk-mq-tag-state``
     - ``e354a3be6ef1``
   * - L6
     - ``writeback-io-state``
     - ``cfd0fe13a302``

Rust ownership
--------------

Rust owns these production decisions:

* BIO page, folio, direct-mapping, and vmalloc vector publication, adjacent
  merge selection, iterator-backed extraction, copy, release, dirty checking,
  advancement, and rollback.
* BIO split boundaries for vectors, segments, discard, write zeroes, and zone
  append, plus split allocation, chaining, dispatch, and completion handoff.
* BIO integrity action selection, payload ownership, user and iterator
  mapping, page merging, trimming, cloning, generation, verification, and
  deferred completion.
* Request and BIO merge eligibility, merge-type selection, elevator ordering,
  plug and software-queue scans, scheduler dispatch, and failure recovery.
* Block-mq active-user transitions, ordinary and reserved tag allocation,
  batching, release, resize, driver tags, wait-loop ordering, and wakeup.
* Writeback FIFO selection, completion publication, auto-free order, running
  state, background starts, flusher traversal, rescue selection, delayed
  wakeups, and inode error propagation.

C retains BIO, request, queue, tag-map, sbitmap, inode, work, completion, and
backing-device layouts. C also retains physical page and block operations,
locks, waitqueues, intrusive lists, RCU, workqueues, callbacks, tracing,
accounting, hardware boundaries, and every fallback body.

Integrated runtime gate
-----------------------

The unified Native image enabled all six Stage L suites. Each diagnostic
configuration retained the full Native case set.

.. list-table::
   :header-rows: 1

   * - Package
     - Native
     - Fallback
     - C-only
     - Each diagnostic
   * - ``bio-vector-state``
     - 8
     - 6
     - 6
     - 8
   * - ``bio-split-state``
     - 11
     - 9
     - 9
     - 11
   * - ``bio-integrity-state``
     - 10
     - 8
     - 8
     - 10
   * - ``request-merge-state``
     - 10
     - 8
     - 8
     - 10
   * - ``blk-mq-tag-state``
     - 9
     - 7
     - 7
     - 9
   * - ``writeback-io-state``
     - 10
     - 6
     - 6
     - 10
   * - Total per boot
     - 58
     - 44
     - 44
     - 58

The diagnostic configurations were KASAN, KCSAN, MGLRU, and PREEMPT_RT
with lockdep. Each configuration ran at SMP1 and SMP4. The MGLRU
configuration also enabled ``CONFIG_LRU_GEN`` and
``CONFIG_LRU_GEN_WALKS_MMU``.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 58 pass
     - 58 pass
   * - Fallback
     - 44 pass
     - 44 pass
   * - C-only
     - 44 pass
     - 44 pass
   * - KASAN
     - 58 pass
     - 58 pass
   * - KCSAN
     - 58 pass
     - 58 pass
   * - MGLRU
     - 58 pass
     - 58 pass
   * - PREEMPT_RT with lockdep
     - 58 pass
     - 58 pass

The matrix used 14 KUnit boots. It selected 756 Stage L cases, passed all
756, and skipped none.

Fallback and C-only configurations expose fewer native failure-control and
state-observation cases. KASAN, KCSAN, MGLRU, and PREEMPT_RT preserve the
full Native case set. KCSAN used ``nohz=off`` and reported no data race.
PREEMPT_RT enabled RCU lockdep checking and the lock dependency validator.
It reported no lock, RCU, atomic-sleep, or interrupt-context diagnostic.

Adjacent block I/O gate
-----------------------

The final Native image enabled the eight adjacent BIO, request, tag, and
writeback suites. Each suite ran at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1
     - SMP4
   * - ``bio_block_lifecycle``
     - 10 pass
     - 10 pass
   * - ``bio_request_state``
     - 4 pass, 1 skip
     - 5 pass
   * - ``bio_vector_state``
     - 8 pass
     - 8 pass
   * - ``bio_split_state``
     - 11 pass
     - 11 pass
   * - ``bio_integrity_state``
     - 10 pass
     - 10 pass
   * - ``request_merge_state``
     - 10 pass
     - 10 pass
   * - ``blk_mq_tag_state``
     - 9 pass
     - 9 pass
   * - ``writeback_io_state``
     - 10 pass
     - 10 pass
   * - Total
     - 72 pass, 1 skip
     - 73 pass

The two-CPU ``bio_request_state`` concurrency case skips at SMP1 by design.
The adjacent runs reported no failure, KASAN report, KCSAN report, lock
diagnostic, Oops, or unexpected panic.

Focused package gate
--------------------

Each package also ran its own focused matrix before this integrated gate.
Native, KASAN, KCSAN, and PREEMPT_RT passed every native case at SMP1 and
SMP4. Fallback and C-only passed every behavior case at both CPU counts.

Production and ABI gate
-----------------------

Production SMP1 and SMP4 completed the vfork probe with
``VFORK_PROBE_EXIT=0``. Production has ``CONFIG_KUNIT=n`` and contains no
Stage L suite registration or test-control symbol.

.. list-table::
   :header-rows: 1

   * - Package
     - Production entries
     - C helpers
   * - ``bio-vector-state``
     - 15
     - 39
   * - ``bio-split-state``
     - 8
     - 21
   * - ``bio-integrity-state``
     - 21
     - 44
   * - ``request-merge-state``
     - 7
     - 27
   * - ``blk-mq-tag-state``
     - 11
     - 21
   * - ``writeback-io-state``
     - 11
     - 44
   * - Total
     - 73
     - 196

Native ``rust/kernel.o`` defines all 73 production entries. The C object that
owns each subsystem defines the declared helpers and no same-named production
entry. Fallback and C-only retain the original production control flow and
define no package helper.

The 73 entries retain 14 ordinary, 12 GPL-only, and 47 unexported classes.
There are no Stage L restricted exports. None of the 196 C helpers, the Rust
test controls, or the package KUnit suites is exported. No selected
production entry forwards to a same-named C body in a Native configuration.

Production SMP1 and SMP4 loaded 10 positive external modules. These modules
covered every ordinary and GPL-only entry. Nine negative modules referenced
the 47 unexported entries. Modpost rejected every negative module. The same
modules failed at runtime with exit status 2 and an unknown-symbol diagnostic.

The six Rust files pass rustfmt. The new C interfaces and tests pass
clang-format. Clippy and Rustdoc pass. The strict Rust Sphinx build passes
after suppressing two pre-existing unrelated reference warnings. Strict
checkpatch reports zero errors, warnings, and checks for the Stage L changes.
``git diff --check`` passes.

Gate decision
-------------

Stage L passes. All six packages are complete.

The six Stage L suites passed all 756 selected cases across the 14-boot
matrix. The adjacent block I/O matrix passed 72 SMP1 cases with one design
skip and 73 SMP4 cases. Production SMP1 and SMP4 loaded every accessible ABI
class and rejected every tested unexported entry.

Wave 6 progress is now 36 completed mandatory packages and six completed
stage gates. Stage M may start with ``futex-wait-wake-state``.
