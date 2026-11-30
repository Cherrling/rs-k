.. SPDX-License-Identifier: GPL-2.0-only

Native TCP established receive input
====================================

Introduction
------------

``CONFIG_RUST_TCP_ESTABLISHED_INPUT`` selects native Rust for the TCP
established-state receive entry. Rust directly defines the production
``tcp_rcv_established()`` symbol. The complete C implementation remains
available when the option is disabled.

The entry receives segments after the IPv4 receive path has selected an
established socket. It owns header prediction, the pure-ACK and data fast
paths, slow-path admission, timestamp recovery, checksum recovery, and the
transition into ACK, urgent-data, and receive-queue processing.

Rust-owned policy
-----------------

Rust owns these receive decisions:

* Refresh the cached route when the socket has no receive destination.
* Compare the predicted flag word, sequence number, and ACK window.
* Parse the aligned timestamp option and reject a negative timestamp delta.
* Validate a fast-path pure ACK, account for input errors, update the recent
  timestamp, run ACK processing, and select a send check.
* Validate a fast-path data segment against checksum, receive window, and
  socket memory before packet cleanup and payload admission.
* Queue payload data, run ACK processing, update the write sequence, select
  ACK transmission, release a coalesced skb, and signal data readiness.
* Enter the slow path for a failed prediction, checksum recovery, or an
  oversized or memory-limited fast-path packet.
* Validate shortened headers and acceptable control flags before checksum and
  state processing.
* Run PAWS and sequence validation, encode the ACK drop reason, run RTT and
  urgent-data processing, and enter the receive queue in the original order.
* Account for checksum errors and drop every malformed or rejected segment
  through one ownership path.

Retained C boundary
-------------------

C retains these layouts and primitives:

* ``struct sk_buff``, ``struct sock``, ``struct tcp_sock``, TCP options,
  request state, and protocol control-block layouts.
* Packet snapshots, route assignment, timestamp parsing, checksum validation,
  ECN counters, RTT measurement, and recent-timestamp update primitives.
* ACK processing, PAWS and sequence validation, receive queue insertion, and
  payload cleanup algorithms.
* Socket and bottom-half locks, timers, traces, statistics, packet
  transmission, and protocol callbacks.
* The complete C established receive entry and all original export metadata.

The helper ABI is in ``include/linux/tcp-established-input-rust.h``. Each
helper performs one layout-sensitive primitive or protocol operation. Rust
owns the ordering and branch policy that connects those operations.

Fast paths
----------

The pure-ACK fast path runs only when the header prediction, receive sequence,
and ACK window checks pass. A valid timestamp option can update the recent
timestamp. Rust then performs ECN accounting, ACK processing, receive-data
transmission checks, RTT timestamp preservation, and skb release.

The data fast path accepts a possibly coalesced skb after checksum, receive
window, and memory checks. Rust records the fast-path statistics, removes the
TCP header, updates ECN and RTT state, and queues the payload. A non-duplicate
ACK runs ACK processing and can suppress the response when an ACK is already
scheduled. A duplicate ACK updates the write sequence. The path signals data
readiness after any partial skb release.

Slow path
---------

Slow-path admission rejects a segment shorter than its data offset. It then
validates the checksum and requires ACK, RST, or SYN. A prediction failure can
enter validation directly, while an oversized or memory-limited fast-path
segment enters after checksum processing.

Rust calls the retained validation operation for PAWS and sequence checks.
Validation failure consumes the skb and returns no drop reason to Rust.
After validation succeeds, Rust owns the ACK, RTT, urgent-data, receive-queue,
send-check, and data-ready order. An ACK failure remaps the negative C return
value into a drop reason.

Focused KUnit
-------------

``CONFIG_TCP_ESTABLISHED_INPUT_KUNIT_TEST`` adds eight cases:

* Complete the header-predicted pure-ACK path.
* Complete the header-predicted data path and advance the receive sequence.
* Recover from a real TCP checksum failure.
* Reject a segment without ACK, RST, or SYN.
* Reject a shortened TCP header.
* Complete the slow-path ACK and receive-queue transition.
* Inject a failure into the predicted fast path.
* Complete four concurrent predicted pure-ACK receives.

The tests use real TCP sockets, routes, and skbs. Native runs inspect branch
events, drop reasons, checksum recovery, and concurrent event counts.
Fallback and C-only runs verify the retained C entry without reading Rust-only
event state.

Validation
----------

====================  ==========================  =============  =============
Configuration         Features                    SMP4           SMP1
====================  ==========================  =============  =============
Native                PREEMPT_RT, Rust entry       8 of 8         8 of 8
C fallback            Rust enabled, C entry        7 of 7         7 of 7
C-only                ``CONFIG_RUST=n``            7 of 7         7 of 7
Lockdep               PROVE_LOCKING                8 of 8         8 of 8
KASAN                 Generic inline KASAN         8 of 8         8 of 8
====================  ==========================  =============  =============

The full native KUnit run covers the focused case and adjacent TCP, receive,
routing, and networking suites. Native ``rust/kernel.o`` defines
``tcp_rcv_established()``. Native ``net/ipv4/tcp_input.o`` does not define the
entry. Fallback and C-only ``net/ipv4/tcp_input.o`` objects retain the complete
C entry. ``Module.symvers`` contains no export for the internal migrated
symbol.

Rustfmt, Clippy, Rustdoc, focused Sphinx generation, focused ``W=1``,
clang-format, strict checkpatch, and ``git diff --check`` cover the final
source state.

Risk and reopening conditions
-----------------------------

A wrong header prediction can bypass state validation. A wrong receive-window
or memory decision can admit an out-of-window or resource-exhausted segment.
A wrong timestamp update can corrupt PAWS state. A wrong queue transition can
double-free a coalesced skb or lose payload. A wrong checksum recovery path
can process corrupt data.

Reopen this boundary if TCP header prediction, timestamp recovery, checksum
state, ACK processing, urgent-data handling, receive-queue insertion, skb
coalescing, socket memory accounting, or the return contract of
``tcp_validate_incoming()`` changes.
