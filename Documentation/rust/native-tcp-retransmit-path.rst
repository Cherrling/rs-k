.. SPDX-License-Identifier: GPL-2.0

Native TCP retransmission transitions
=====================================

Status and scope
----------------

The ``CONFIG_RUST_TCP_RETRANSMIT_PATH`` option selects native Rust for
single-skb TCP retransmission, public retransmit accounting, and
retransmit-queue selection. The complete C implementation remains available
when this option is disabled or ``CONFIG_RUST`` is disabled.

Entry points and ownership
--------------------------

Rust directly defines:

* ``__tcp_retransmit_skb()``

* ``tcp_retransmit_skb()``

* ``tcp_xmit_retransmit_queue()``

Rust owns inconclusive MTU probe handling, host-queue rejection, partial ACK
trimming and SYN rollback, header rebuild results, MSS and receive-window
admission, segment sizing, zero-window probes, fragmentation and unclone
decisions, TSO resegmentation, retransmit collapse, ECN fallback ordering,
per-attempt statistics, private-head copy selection, transmit ordering, BPF
callback selection, retransmit stamps, undo-retransmit accounting, queue
traversal, loss and SACK filters, congestion filters, recovery statistics,
PRR accounting, and timer rearm.

C retains TCP, socket, skb, route, and congestion-control layouts. C also
retains retransmit-tree primitives, fragmentation mechanics, private-head
copy allocation, route rebuild, packet transmission, statistics, BPF ABI,
timers, and every hardware boundary.

Retained C boundaries
---------------------

``include/linux/tcp-retransmit-path-rust.h`` defines the helper ABI. Rust uses
the helpers for:

* Live socket, skb control block, receive-window, congestion, ECN, and pacing
  state.

* Partial-ACK trimming, header rebuild, fragmentation, unclone,
  resegmentation, and collapse mechanics.

* Private-head copy and direct packet transmission.

* Packet, byte, retransmit, failure, and MIB accounting.

* BPF callback state and invocation.

* Retransmit-tree head, hint, successor, queue limits, and timer rearm.

Rust controls every validation branch, policy decision, mutation order, and
error result between those boundary operations.

Single-skb retransmission
-------------------------

``__tcp_retransmit_skb()`` clears an inconclusive MTU probe, rejects an skb
that remains in the host queue, and advances a partially acknowledged skb to
the current unacknowledged sequence. A partially acknowledged SYN loses its
SYN flag and sequence byte before the validation loop repeats.

The path rebuilds the route before it computes the current MSS and receive
window. A shrunk window stops a non-head skb, while a zero window at the
queue head becomes a probe. The selected packet length is capped and rounded
to MSS units before fragmentation. A packet that fits uses unclone and TSO
resegmentation, followed by optional collapse.

Rust selects ECN fallback, retransmission statistics, the private-head copy
path, direct transmission, the BPF callback, failure accounting, and trace
completion in the original order.

Public accounting
-----------------

``tcp_retransmit_skb()`` commits retransmit flags and inflight counts only
after a successful transmission. It records the first retransmit timestamp,
repairs negative undo-retransmit state, and adds the current packet count to
undo accounting for every attempt.

Retransmit-queue traversal
--------------------------

``tcp_xmit_retransmit_queue()`` starts at the saved hint when possible and
otherwise starts at the queue head. Each iteration checks pacing and
congestion quota before it advances through holes, lost packets, SACKed
packets, and already retransmitted packets.

Rust stops on the congestion-window, lost-out, small-queue, transmission, or
end-of-queue condition. A retransmitted head rearms the retransmit timer when
no reordering timeout is pending. Rust updates the queue hint, recovery MIB,
PRR output, and RB-tree successor in traversal order.

Failure injection
-----------------

``CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST`` enables 71 stage counters and one
one-shot checkpoint for each stage. The test controls also select deterministic
host-queue, private-head copy, and terminal-transmit results. These controls
isolate the Rust state machine from qdisc and peer timing while the production
build keeps the real retained C boundaries.

Behavior cases run with either the C implementation or the native Rust
implementation selected. Failure injection and state selection run only with
the native implementation.

Validation gate
---------------

The unit must pass:

* Native Rust, Rust fallback, and C-only builds.

* SMP1 and SMP4 boots.

* KASAN, lockdep, ``PROVE_LOCKING``, and PREEMPT_RT.

* Single-skb success, probe, window limit, fragmentation, and queue paths.

* Four concurrent retransmission workers.

* All 71 stage counters and 71 injected checkpoints.

* Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass six cases on
  SMP1 and SMP4.

* Fallback and C-only KUnit runs pass four cases on SMP1 and SMP4.

* Native, fallback, C-only, KASAN, and PREEMPT_RT builds pass production
  boots on SMP1 and SMP4.

* Symbol placement, export class, module ABI, and disassembly.

* Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
  ``git diff --check``.

Risk
----

A wrong receive-window decision can retransmit outside the peer window or
suppress a required zero-window probe. A wrong fragmentation or resegmentation
decision can corrupt retransmit-tree sequence coverage. A wrong ECN fallback
order can continue an invalid SYN ECN negotiation.

A wrong queue filter can retransmit acknowledged data, exceed the congestion
window, or skip a lost head. A wrong timer or PRR update can stall recovery or
advance recovery accounting twice.

Review conditions
-----------------

Reopen this boundary decision if any of these conditions changes:

* TCP retransmit-tree, skb ownership, receive-window, or sequence rules
  change.

* Fragmentation, collapse, TSO, ECN, SACK, PRR, or timer recovery semantics
  change.

* Packet transmission, BPF, statistics, or retransmit stamp ordering changes.

* Kernel Rust gains safe direct interfaces for a retained C primitive.
