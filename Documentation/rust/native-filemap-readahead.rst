.. SPDX-License-Identifier: GPL-2.0-only

Native filemap readahead policy
===============================

Introduction
------------

``CONFIG_RUST_FILEMAP_READAHEAD`` selects native Rust for filemap readahead
policy. Rust directly defines these production cores:

* ``rust_force_page_cache_ra_core()``
* ``rust_page_cache_sync_ra_core()``
* ``rust_page_cache_async_ra_core()``

Rust owns initial and growing window sizing, sequential-access detection,
forced-read chunking, congestion and random-access decisions, asynchronous
window advancement, folio-order alignment, end-of-file behavior, and retry
selection after failed folio reads.

The C entry points ``force_page_cache_ra()``, ``page_cache_sync_ra()``, and
``page_cache_async_ra()`` remain thin wrappers. The two public readahead
entry points retain their existing ``EXPORT_SYMBOL_GPL()`` classes.
``force_page_cache_ra()`` remains an internal entry.

Retained C boundary
-------------------

C retains these primitives and layouts:

* ``struct readahead_control``, ``struct file_ra_state``,
  ``struct address_space``, ``struct file``, and ``struct folio`` layouts.
* Page-cache allocation, insertion, invalidate locks, and readahead
  accounting.
* Folio order selection in ``page_cache_ra_order()``.
* Filesystem ``read_folio`` and ``readahead`` callbacks.
* Block plugs, tracepoints, memory-allocation scopes, and page reads.
* BDI I/O size, block-cgroup congestion, file-mode, page-cache miss, folio
  flag, and folio-size helpers.
* The three C entry-point wrappers and the complete C fallback.

Synchronous policy
------------------

``rust_page_cache_sync_ra_core()`` emits the synchronous readahead trace when
tracing is enabled. A disabled readahead window or block-cgroup congestion
changes the request into a one-page forced read. A file without a stream
identity takes the same forced path.

For a start-of-file read, an oversized request, or a request adjacent to the
previous position, Rust selects the initial window. The initial size rounds
the request up to a power of two. Small requests use the aggressive fourfold
growth branch, medium requests use the twofold branch, and large requests use
the maximum window.

Other requests query the previous page-cache miss. A small standalone random
request is read without changing the window state. A cached sequential region
produces a window proportional to the contiguous cached history. A file
cached from its beginning doubles the contiguous count before Rust clamps the
window to the maximum.

Forced reads
------------

``rust_force_page_cache_ra_core()`` rejects mappings without a read callback.
It clamps the request to the larger of the BDI I/O size and the configured
readahead window. Rust then submits the request in chunks of 2 MiB or less.

Asynchronous policy
-------------------

``rust_page_cache_async_ra_core()`` emits the asynchronous readahead trace.
It leaves the readahead marker in place for writeback folios. Other folios
have the marker cleared before Rust checks congestion.

Rust computes the expected marked-folio index from the current readahead
window and the folio size. An expected index advances the window by its
current size and ramps the next window. A marked folio with stale state
queries the next page-cache miss. Rust uses that gap as the old asynchronous
window, ramps the next size, and rejects an empty or oversized forward jump.

The asynchronous path increases the preferred folio order by two and clamps
the order to the maximum window alignment. Rust rounds the window end down to
that alignment and shortens the window when the rounded end remains after the
new start.

Focused KUnit
-------------

``CONFIG_FILEMAP_READAHEAD_KUNIT_TEST`` adds eight cases:

* Initial window sizing, readahead state, and marker placement.
* Expected asynchronous window advancement and ramping.
* Failure injection followed by a successful retry from a reset state.
* End-of-file clamping and omission of the readahead marker.
* Writeback-folio suppression of asynchronous readahead.
* Stale-state recovery from interleaved reads and cached history.
* Forced random-access mode and the request-size clamp.
* Four concurrent workers, each completing eight readahead lifecycles.

The tests use a shmem file and a local address-space readahead callback. They
exercise the real page-cache insertion, folio-order, marker, trace, and
callback boundaries.

Validation
----------

====================  ==========================  =============  =============
Configuration         Features                    SMP4           SMP1
====================  ==========================  =============  =============
Native                PREEMPT_RT, Rust policy      8 of 8         8 of 8
C fallback            Rust enabled, C policy       8 of 8         8 of 8
C-only                ``CONFIG_RUST=n``            8 of 8         8 of 8
Lockdep               PROVE_LOCKING                8 of 8         8 of 8
KASAN                 Generic inline KASAN         8 of 8         8 of 8
====================  ==========================  =============  =============

The full native KUnit run passed 155 cases and skipped one case. Adjacent
``filemap_page_cache`` passed 14 of 14 cases and ``folio_writeback`` passed
9 of 9 cases on SMP1 and SMP4.

Symbol ownership checks show that the native object defines the three C
wrappers and imports the three Rust cores. Fallback and C-only objects omit
the Rust core imports and retain the complete C policy. External-module ABI
probes can use the two GPL readahead entries. The probes reject the internal
forced-read entry and every Rust core.

Rustfmt, production Clippy, Rustdoc, focused Sphinx generation, focused
``W=1``, clang-format, and ``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong initial window can amplify small random reads. A missed sequential
history can disable useful prefetch. A wrong asynchronous alignment can skip
or duplicate a window. A missed writeback check can reuse the shared
readahead and reclaim folio bit. A wrong congestion decision can submit I/O
during pressure.

Reopen this boundary if readahead state layout, page-cache miss lookup,
``page_cache_ra_order()``, folio order, readahead markers, file-mode policy,
BDI I/O sizing, block-cgroup congestion, tracepoints, callbacks, or the
2 MiB forced-read boundary changes.
