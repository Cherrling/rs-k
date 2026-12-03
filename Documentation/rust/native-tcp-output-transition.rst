.. SPDX-License-Identifier: GPL-2.0

Native TCP output transitions
=============================

Status and scope
----------------

The ``CONFIG_RUST_TCP_OUTPUT_TRANSITION`` option selects native Rust for
TCP MSS selection, size-goal selection, write-queue publication, empty-tail
removal, push and autocork decisions, pending-frame dispatch, single-head
dispatch, and the core transmission loop. The complete C implementation
remains available when this option is disabled or ``CONFIG_RUST`` is
disabled.

Entry points and ownership
--------------------------

Rust directly defines:

* ``tcp_send_mss()``

* ``tcp_queue_skb()``

* ``tcp_remove_empty_skb()``

* ``tcp_push()``

* ``__tcp_push_pending_frames()``

* ``tcp_push_one()``

* ``tcp_write_xmit()``

Rust owns MSS and transmit size-goal selection, write-sequence publication,
header release, queue insertion order, write-memory charging, empty-tail
removal, forced-push and urgent-data decisions, autocork wait and restart,
congestion-window admission, TSO segmentation selection, Nagle and defer
decisions, fragmentation requests, pacing stops, send accounting, congestion
validation, loss-probe scheduling, repair-mode progress, and the stalled-output
result.

C retains socket, TCP, skb, TSO, congestion-control, pacing, route, transport,
and network-device state. C also retains queue list primitives, allocation,
memory accounting, timers, statistics, and every hardware boundary.

Retained C boundaries
---------------------

``include/linux/tcp-output-transition-rust.h`` defines the narrow helper ABI.
Rust uses the helpers for:

* Live TCP socket, write-queue, skb, congestion-window, and receive-window
  state.

* Write-sequence, write-memory, header, and decrypted-packet publication.

* Empty-skb unlink, memory release, and TCP chronograph updates.

* TSO metadata, Nagle, urgent-data, defer, split, fragment, pacing, and
  small-queue decisions.

* Packet transmission, sent-data accounting, congestion validation, and loss
  probe scheduling.

The helper ABI returns decisions that need shared C layout or concurrency
semantics. Rust controls the order of those operations and every branch
between them.

Write-queue transitions
-----------------------

``tcp_queue_skb()`` publishes the skb sequence end before header release,
decrypted-copy state, queue membership, and write-memory accounting. The skb
must be live and exclusively owned by the caller until queue insertion.

``tcp_remove_empty_skb()`` examines only the write-queue tail. It preserves the
original condition that a missing tail or a tail with data returns without a
mutation. For an empty tail, unlink, chronograph stop, and skb release remain
one helper transaction.

``tcp_send_mss()`` keeps MSS calculation separate from size-goal selection.
Out-of-band data disables large size goals.

Push transitions
----------------

``tcp_push()`` reads the write-queue tail, applies forced push and urgent-data
state, checks autocork eligibility, orders the TSQ throttle barrier, and
rechecks write-memory completion before a deferred return. A ``MSG_MORE``
request changes the pending-frame mode to corked dispatch.

``__tcp_push_pending_frames()`` rejects a closed socket before it requests a
write-memory allocation mask or enters the transmission loop. A stalled result
requests the probe timer.

``tcp_push_one()`` preserves the original non-null and minimum-length
invariants. It sends exactly one write-queue head with forced push and
single-packet mode.

Transmission loop
-----------------

``tcp_write_xmit()`` refreshes the TCP clock before any MSS decision. An AccECN
beacon can recompute the MSS. Non-single-packet calls run the MTU probe before
the loop and treat a positive probe result as one sent packet.

Within each iteration, Rust selects repair, pacing, congestion-window, growth,
TSO, receive-window, Nagle, and TSO defer outcomes in that order. The loop then
computes the split limit, requests fragmentation when required, checks the
small queue and empty-skb invariants, and calls the packet transmitter.

A successful packet advances the send head before sending statistics and
congestion accounting. Repair mode moves directly to the same sent-data path.
The loop returns only after receive-window and congestion chronograph state,
congestion validation, recovery accounting, and loss-probe scheduling have
settled.

Failure injection
-----------------

``CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST`` enables 64 stage counters and one
one-shot failure checkpoint for each stage. The stages cover MSS selection,
queue publication, empty removal, push and autocork, pending and single-head
dispatch, every major transmission-loop decision, send accounting, loss-probe
scheduling, and both return results.

Behavior cases run with either the C implementation or the native Rust
implementation selected. Rust-only failure injection runs only with the
native implementation.

Validation gate
---------------

Native, KASAN, and PREEMPT_RT with lockdep tests passed SMP1 and SMP4 with
six of six cases. Fallback and C-only tests passed SMP1 and SMP4 with four of
four behavior cases. Native, fallback, C-only, KASAN, and PREEMPT_RT
production boots reached the expected missing-root-filesystem panic on SMP1
and SMP4.

Native ``rust/kernel.o`` defines all seven entries. Native TCP C objects
define none. Fallback and C-only C objects retain the production
implementations. The seven entries and all test controls are absent from
``Module.symvers``. The native implementation has substantial disassembly
bodies for every entry and uses helper calls only for retained C primitives.

Focused rustfmt, Clippy, Rustdoc, Rust Sphinx generation, strict checkpatch,
and ``git diff --check`` passed. Clippy required two safety-comment
corrections in the transmission loop.

The unit must pass:

* Native Rust, Rust fallback, and C-only builds.

* SMP1 and SMP4 boots.

* KASAN, lockdep, ``PROVE_LOCKING``, and PREEMPT_RT.

* MSS and out-of-band size-goal selection.

* Empty write-queue tail removal and write-sequence preservation.

* Corked push, pending-frame dispatch, and single-head dispatch.

* Stalled output and concurrent sends.

* All 64 stage counters and 64 injected checkpoints.

* Symbol placement, export class, module ABI, and disassembly.

* Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
  ``git diff --check``.

Risk
----

A wrong queue publication order can expose an skb before its sequence and
write-memory state are valid. A wrong autocork barrier can defer output after
the transmit-completion condition has cleared. A wrong congestion, window,
split, or defer decision can send outside the peer window, violate Nagle or
TSO policy, or stall a connection.

A wrong sent-data order can leave the write queue and retransmit tree
disagreeing, undercount packets in flight, or schedule a loss probe from stale
congestion state.

Review conditions
-----------------

Reopen this boundary decision if any of these conditions changes:

* TCP write queue, retransmit queue, congestion-window, receive-window, or skb
  ownership rules change.

* Autocork, pacing, Nagle, TSO, repair, or small-queue semantics change.

* MSS, size-goal, MTU probe, AccECN, or segmentation policy changes.

* Packet transmission or sent-data accounting ordering changes.

* Kernel Rust gains safe direct interfaces for a retained C primitive.
