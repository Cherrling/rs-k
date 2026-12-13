.. SPDX-License-Identifier: GPL-2.0

Wave 6 stage O checkpoint
=========================

Scope
-----

Stage O moves central socket and transport state to native Rust.
It includes UDP send and receive, TCP send and write-queue state, TCP loss
recovery, and generic socket option state.

The stage contains six mandatory production packages.
Each package directly defines its selected production entries in Rust.
Each package retains a complete C fallback and a C-only configuration.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - O1
     - ``udp-send-state``
     - ``eabd8254d8e9``
   * - O2
     - ``udp-receive-state``
     - ``29012245455c``
   * - O3
     - ``tcp-send-state``
     - ``05c988a0dda2``
   * - O4
     - ``tcp-write-queue-state``
     - ``7d9c37dd4ff7``
   * - O5
     - ``tcp-loss-recovery-state``
     - ``423af4f4209d``
   * - O6
     - ``socket-option-state``
     - ``e640136dabd0``

Rust ownership
--------------

Rust owns these production decisions:

* UDP send validation, route and checksum selection, cork and pending flush,
  splice completion, error handling, and send completion.
* UDP receive checksum policy, queue admission, truncation, peek behavior,
  receive-memory accounting, datagram consumption, and error statistics.
* TCP send admission, socket waits, partial sends, Fast Open rejection,
  zerocopy and splice selection, write-sequence publication, and completion.
* TCP write-queue pressure, stream-memory admission, write-budget fallback,
  skb metadata, push marking, queue purge, and teardown ordering.
* TCP loss bits, RACK timeout and queue scanning, NewReno head selection,
  retransmission accounting, recovery entry, and timer decisions.
* Generic socket option dispatch, validation, permission and error ordering,
  locked and unlocked paths, state transitions, result publication, and lock
  release.

C retains socket, UDP, TCP, skb, flow, filter, credential, device, and
namespace layouts.
C also retains locks, queues, RCU, user copies, route lookup, IP output,
checksums, congestion callbacks, hardware timestamp operations, BPF operations,
security operations, accounting, and every fallback body.

The packages retain narrow helpers for layout access, scalar limits, callbacks,
hardware boundaries, and accounting primitives.
A helper does not select production policy, error ordering, lock sequence, or
result publication.

Integrated runtime gate
-----------------------

The integrated image enabled all six Stage O suites.
Diagnostic configurations retained the complete Native case set.

.. list-table::
   :header-rows: 1

   * - Package
     - Native
     - Fallback
     - C-only
     - Each diagnostic
   * - ``udp-send-state``
     - 8
     - 8
     - 7
     - 8
   * - ``udp-receive-state``
     - 9
     - 9
     - 7
     - 9
   * - ``tcp-send-state``
     - 10
     - 10
     - 9
     - 10
   * - ``tcp-write-queue-state``
     - 8
     - 8
     - 7
     - 8
   * - ``tcp-loss-recovery-state``
     - 10
     - 10
     - 9
     - 10
   * - ``socket-option-state``
     - 17
     - 16
     - 16
     - 17
   * - Total per boot
     - 62
     - 61
     - 55
     - 62

The configurations were Native, fallback, C-only, KASAN, KCSAN, and
PREEMPT_RT with lockdep.
Each configuration ran at SMP1 and SMP4.
The 12 configuration and CPU cells selected 728 Stage O cases and passed all
728.

The socket adjacent runs selected 254 cases.
They passed 242 and skipped 12 SMP1 concurrency cases by design.
The socket matrix included socket lifecycle, socket transport ownership, and TCP
option and congestion state at SMP1 and SMP4.

A separate networking adjacent matrix enabled UDP core, route and neighbour
lifecycle, network receive dispatch, and transmit qdisc.
The Native, fallback, C-only, KASAN, KCSAN, and PREEMPT_RT configurations
ran this matrix at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Configuration
     - ``udp_core``
     - Route and neighbour
     - Receive dispatch
     - Transmit qdisc
     - Each CPU count
   * - Native, fallback, KASAN, KCSAN, RT
     - 8
     - 8
     - 14
     - 10
     - 80
   * - C-only
     - 7
     - 7
     - 12
     - 8
     - 68

All 468 networking adjacent cases passed.
No run reported a failure or sanitizer, data-race, lock, RCU, atomic,
or interrupt-context diagnostic.

The socket option suite also passed nine one-shot failure stages.
KASAN, KCSAN, and PREEMPT_RT reported no sanitizer, data race, lock, RCU,
atomic-sleep, or interrupt-context diagnostic.

Production and ABI gate
-----------------------

Native, fallback, C-only, KASAN, KCSAN, PREEMPT_RT, and production
configurations passed W=1 builds.

The production image keeps ``CONFIG_KUNIT=n``.
It started at SMP1 and SMP4 and reached the expected missing-root-filesystem
panic.
The image contains no Stage O KUnit suite or test selector.

Rust defines ``sk_setsockopt()`` and ``sk_getsockopt()`` in the native Rust
object.
The native C socket object has no definitions for these entries.
Fallback and C-only builds retain both entries in the C socket object.

The socket option package adds 54 narrow helpers.
The two production entries, helpers, test controls, and KUnit suite remain
absent from ``Module.symvers``.
An external module probe is rejected at modpost for both production entries,
the helper boundary, and the test controls.

Disassembly shows the C ``sock_setsockopt()`` wrapper calling the Rust
``sk_setsockopt()`` entry.
The Rust entry owns option dispatch, lock acquisition, state transition, failure
release, and final return.

Quality gate
------------

The changed Rust sources pass Rustfmt.
The modified RST files pass the Rust Sphinx target with unrelated cross-tree
reference warnings suppressed.
The tree passes Clippy, Rustdoc, clang-format, strict checkpatch, and
``git diff --check``.
Clippy passes in Native and Production configurations with narrow allowances
for the checked C FFI boundary.

Gate decision
-------------

Stage O passes.
All six packages are complete.

Wave 6 progress is now 54 completed mandatory packages and nine completed
stage gates.
Stage P may start with ``driver-probe-state``.
